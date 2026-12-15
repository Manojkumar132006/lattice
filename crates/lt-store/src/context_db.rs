use crate::cas::StoreError;
use crate::index::{
    CallEdge, IndexStats, IndexUpdateStats, IndexedSymbol, SymbolIndex, SymbolSearchHit,
};
use lt_ast::ExtractedSymbolInfo;
use lt_core::{AstLogicHash, Language, ObjectHash, Symbol, SymbolKind};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const CONTEXT_DB_FILE: &str = "context.db";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatEntry {
    pub size: u64,
    pub mtime_ns: i128,
    pub inode: u64,
    pub hash: ObjectHash,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StatCache {
    pub entries: BTreeMap<String, StatEntry>,
}

pub struct FreshFileUpdate<'a> {
    pub rel_path: &'a str,
    pub content_hash: &'a ObjectHash,
    pub language: Language,
    pub extracted: Option<Vec<ExtractedSymbolInfo>>,
    pub source: &'a str,
}

/// SQLite-backed `.lt/context.db` store using WAL mode, mmap, and FTS5 for BM25 symbol search.
pub struct ContextDb {
    conn: Connection,
}

impl std::fmt::Debug for ContextDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextDb").finish_non_exhaustive()
    }
}

impl ContextDb {
    /// Opens or initializes `<lt_root>/context.db` with WAL, mmap, and FTS5 schema.
    pub fn open(lt_root: &Path) -> Result<Self, StoreError> {
        let db_path = lt_root.join(CONTEXT_DB_FILE);
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA mmap_size = 268435456;
            PRAGMA busy_timeout = 5000;
            PRAGMA temp_store = MEMORY;

            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS stat_cache (
                path TEXT PRIMARY KEY,
                size INTEGER NOT NULL,
                mtime_ns TEXT NOT NULL,
                inode INTEGER NOT NULL,
                hash TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS files (
                path TEXT PRIMARY KEY,
                content_hash TEXT NOT NULL,
                language TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS symbols (
                id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                signature TEXT NOT NULL,
                logic_hash TEXT NOT NULL,
                sig_hash TEXT NOT NULL DEFAULT '',
                body_hash TEXT NOT NULL DEFAULT '',
                is_exported INTEGER NOT NULL DEFAULT 0,
                start_byte INTEGER NOT NULL,
                end_byte INTEGER NOT NULL,
                start_line INTEGER NOT NULL,
                end_line INTEGER NOT NULL,
                language TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_symbols_file ON symbols(file_path);
            CREATE INDEX IF NOT EXISTS idx_symbols_name ON symbols(name);

            CREATE TABLE IF NOT EXISTS call_edges (
                caller_id TEXT NOT NULL,
                caller_name TEXT NOT NULL,
                caller_file TEXT NOT NULL,
                callee_name TEXT NOT NULL,
                PRIMARY KEY (caller_id, callee_name)
            );

            CREATE INDEX IF NOT EXISTS idx_edges_callee ON call_edges(callee_name);

            CREATE VIRTUAL TABLE IF NOT EXISTS symbols_fts USING fts5(
                symbol_id UNINDEXED,
                name,
                file_path,
                signature,
                body,
                tokenize='unicode61'
            );
            ",
        )?;
        Ok(Self { conn })
    }

    pub fn is_stat_cache_empty(&self) -> Result<bool, StoreError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM stat_cache", [], |row| row.get(0))?;
        Ok(count == 0)
    }

    pub fn is_files_empty(&self) -> Result<bool, StoreError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))?;
        Ok(count == 0)
    }

    pub fn load_stat_cache(&self) -> Result<StatCache, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, size, mtime_ns, inode, hash FROM stat_cache")?;
        let rows = stmt.query_map([], |row| {
            let path: String = row.get(0)?;
            let size: i64 = row.get(1)?;
            let mtime_str: String = row.get(2)?;
            let inode: i64 = row.get(3)?;
            let hash: String = row.get(4)?;
            Ok((path, size, mtime_str, inode, hash))
        })?;

        let mut entries = BTreeMap::new();
        for row in rows {
            let (path, size, mtime_str, inode, hash) = row?;
            let mtime_ns = mtime_str.parse::<i128>().unwrap_or(0);
            entries.insert(
                path,
                StatEntry {
                    size: size.max(0) as u64,
                    mtime_ns,
                    inode: inode.max(0) as u64,
                    hash: ObjectHash(hash),
                },
            );
        }
        Ok(StatCache { entries })
    }

    pub fn save_stat_cache_entries(&mut self, cache: &StatCache) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        Self::write_stat_cache_tx(&tx, cache)?;
        tx.commit()?;
        Ok(())
    }

    fn write_stat_cache_tx(tx: &rusqlite::Transaction<'_>, cache: &StatCache) -> Result<(), StoreError> {
        tx.execute("DELETE FROM stat_cache", [])?;
        let mut stmt = tx.prepare(
            "INSERT INTO stat_cache (path, size, mtime_ns, inode, hash) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (path, entry) in &cache.entries {
            stmt.execute(params![
                path,
                entry.size as i64,
                entry.mtime_ns.to_string(),
                entry.inode as i64,
                entry.hash.0,
            ])?;
        }
        Ok(())
    }

    /// Migrates an existing `SymbolIndex` (e.g. from legacy `symbol_index.bin`) into SQLite.
    pub fn migrate_legacy_symbol_index(&mut self, index: &SymbolIndex) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        for (rel_path, content_hash, lang) in index.legacy_file_records() {
            let lang_json = serde_json::to_string(&lang)?;
            tx.execute(
                "INSERT OR REPLACE INTO files (path, content_hash, language) VALUES (?1, ?2, ?3)",
                params![rel_path, content_hash.0, lang_json],
            )?;
            for entry in index.get_file_symbols(&rel_path) {
                let kind_json = serde_json::to_string(&entry.symbol.kind)?;
                let sym_lang_json = serde_json::to_string(&entry.language)?;
                tx.execute(
                    "INSERT OR REPLACE INTO symbols
                     (id, file_path, name, kind, signature, logic_hash, sig_hash, body_hash, is_exported, start_byte, end_byte, start_line, end_line, language)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                    params![
                        entry.symbol.id,
                        entry.symbol.file_path,
                        entry.symbol.name,
                        kind_json,
                        entry.symbol.signature,
                        entry.symbol.logic_hash.0,
                        entry.symbol.sig_hash.0,
                        entry.symbol.body_hash.0,
                        i64::from(entry.symbol.is_exported),
                        entry.symbol.start_byte as i64,
                        entry.symbol.end_byte as i64,
                        entry.start_line as i64,
                        entry.end_line as i64,
                        sym_lang_json,
                    ],
                )?;
                tx.execute(
                    "INSERT INTO symbols_fts (symbol_id, name, file_path, signature, body)
                     VALUES (?1, ?2, ?3, ?4, '')",
                    params![
                        entry.symbol.id,
                        expand_search_tokens(&entry.symbol.name),
                        expand_search_tokens(&entry.symbol.file_path),
                        expand_search_tokens(&entry.symbol.signature),
                    ],
                )?;
            }
        }
        for edge in index.all_edges() {
            tx.execute(
                "INSERT OR REPLACE INTO call_edges (caller_id, caller_name, caller_file, callee_name)
                 VALUES (?1, ?2, ?3, ?4)",
                params![edge.caller_id, edge.caller_name, edge.caller_file, edge.callee_name],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn indexed_file_hashes(&self) -> Result<BTreeMap<String, ObjectHash>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT path, content_hash FROM files")?;
        let rows = stmt.query_map([], |row| {
            let path: String = row.get(0)?;
            let hash: String = row.get(1)?;
            Ok((path, ObjectHash(hash)))
        })?;
        let mut out = BTreeMap::new();
        for row in rows {
            let (path, hash) = row?;
            out.insert(path, hash);
        }
        Ok(out)
    }

    /// Atomically applies stat-cache updates, removed files, re-indexed files, and `last_update` metadata.
    pub fn apply_incremental_update(
        &mut self,
        next_cache: Option<&StatCache>,
        removed_paths: &[String],
        updates: &[FreshFileUpdate<'_>],
        stats: &IndexUpdateStats,
    ) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;

        if let Some(cache) = next_cache {
            Self::write_stat_cache_tx(&tx, cache)?;
        }

        for path in removed_paths {
            Self::delete_file_tx(&tx, path)?;
        }

        for upd in updates {
            Self::delete_file_tx(&tx, upd.rel_path)?;
            let lang_json = serde_json::to_string(&upd.language)?;
            tx.execute(
                "INSERT INTO files (path, content_hash, language) VALUES (?1, ?2, ?3)",
                params![upd.rel_path, upd.content_hash.0, lang_json],
            )?;

            if let Some(extracted) = &upd.extracted {
                let mut sym_stmt = tx.prepare(
                    "INSERT OR REPLACE INTO symbols
                     (id, file_path, name, kind, signature, logic_hash, sig_hash, body_hash, is_exported, start_byte, end_byte, start_line, end_line, language)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                )?;
                let mut fts_stmt = tx.prepare(
                    "INSERT INTO symbols_fts (symbol_id, name, file_path, signature, body)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )?;
                let mut edge_stmt = tx.prepare(
                    "INSERT OR REPLACE INTO call_edges (caller_id, caller_name, caller_file, callee_name)
                     VALUES (?1, ?2, ?3, ?4)",
                )?;

                for info in extracted {
                    let kind_json = serde_json::to_string(&info.symbol.kind)?;
                    sym_stmt.execute(params![
                        info.symbol.id,
                        info.symbol.file_path,
                        info.symbol.name,
                        kind_json,
                        info.symbol.signature,
                        info.symbol.logic_hash.0,
                        info.symbol.sig_hash.0,
                        info.symbol.body_hash.0,
                        i64::from(info.symbol.is_exported),
                        info.symbol.start_byte as i64,
                        info.symbol.end_byte as i64,
                        info.start_line as i64,
                        info.end_line as i64,
                        lang_json,
                    ])?;

                    let body = upd
                        .source
                        .get(info.symbol.start_byte..info.symbol.end_byte)
                        .unwrap_or("");
                    fts_stmt.execute(params![
                        info.symbol.id,
                        expand_search_tokens(&info.symbol.name),
                        expand_search_tokens(&info.symbol.file_path),
                        expand_search_tokens(&info.symbol.signature),
                        expand_search_tokens(body),
                    ])?;

                    for callee in &info.references {
                        edge_stmt.execute(params![
                            info.symbol.id,
                            info.symbol.name,
                            info.symbol.file_path,
                            callee,
                        ])?;
                    }
                }
            }
        }

        let stats_json = serde_json::to_string(stats)?;
        tx.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('last_update', ?1)",
            params![stats_json],
        )?;

        tx.commit()?;
        Ok(())
    }

    fn delete_file_tx(tx: &rusqlite::Transaction<'_>, rel_path: &str) -> Result<(), StoreError> {
        tx.execute(
            "DELETE FROM symbols_fts WHERE symbol_id IN (SELECT id FROM symbols WHERE file_path = ?1)",
            params![rel_path],
        )?;
        tx.execute(
            "DELETE FROM call_edges WHERE caller_file = ?1",
            params![rel_path],
        )?;
        tx.execute("DELETE FROM symbols WHERE file_path = ?1", params![rel_path])?;
        tx.execute("DELETE FROM files WHERE path = ?1", params![rel_path])?;
        Ok(())
    }

    pub fn index_stats(&self) -> Result<IndexStats, StoreError> {
        let files_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))?;
        let symbols_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM symbols", [], |r| r.get(0))?;
        let edges_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM call_edges", [], |r| r.get(0))?;
        let last_update_json: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'last_update'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let last_update = last_update_json
            .and_then(|s| serde_json::from_str::<IndexUpdateStats>(&s).ok())
            .unwrap_or_default();

        Ok(IndexStats {
            files_count: files_count.max(0) as usize,
            symbols_count: symbols_count.max(0) as usize,
            edges_count: edges_count.max(0) as usize,
            last_update,
        })
    }

    pub fn get_file_symbols(&self, file_path: &str) -> Result<Vec<IndexedSymbol>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, file_path, name, kind, signature, logic_hash, sig_hash, body_hash, is_exported, start_byte, end_byte, start_line, end_line, language
             FROM symbols WHERE file_path = ?1 ORDER BY start_byte ASC",
        )?;
        let rows = stmt.query_map(params![file_path], Self::row_to_indexed_symbol)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(StoreError::from)
    }

    pub fn find_symbols_by_name(&self, name: &str) -> Result<Vec<IndexedSymbol>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, file_path, name, kind, signature, logic_hash, sig_hash, body_hash, is_exported, start_byte, end_byte, start_line, end_line, language
             FROM symbols WHERE name = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![name], Self::row_to_indexed_symbol)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(StoreError::from)
    }

    pub fn find_callers(&self, symbol_name: &str) -> Result<Vec<CallEdge>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT caller_id, caller_name, caller_file, callee_name
             FROM call_edges WHERE callee_name = ?1 ORDER BY caller_id ASC",
        )?;
        let rows = stmt.query_map(params![symbol_name], Self::row_to_call_edge)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(StoreError::from)
    }

    pub fn find_callees(&self, symbol_id: &str) -> Result<Vec<CallEdge>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT caller_id, caller_name, caller_file, callee_name
             FROM call_edges WHERE caller_id = ?1 ORDER BY callee_name ASC",
        )?;
        let rows = stmt.query_map(params![symbol_id], Self::row_to_call_edge)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(StoreError::from)
    }

    pub fn all_symbols(&self) -> Result<Vec<Symbol>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, file_path, name, kind, signature, logic_hash, sig_hash, body_hash, is_exported, start_byte, end_byte, start_line, end_line, language
             FROM symbols ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], Self::row_to_indexed_symbol)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?.symbol);
        }
        Ok(out)
    }

    pub fn all_edges(&self) -> Result<Vec<CallEdge>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT caller_id, caller_name, caller_file, callee_name
             FROM call_edges ORDER BY caller_id ASC, callee_name ASC",
        )?;
        let rows = stmt.query_map([], Self::row_to_call_edge)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(StoreError::from)
    }

    fn row_to_call_edge(row: &rusqlite::Row<'_>) -> rusqlite::Result<CallEdge> {
        Ok(CallEdge {
            caller_id: row.get(0)?,
            caller_name: row.get(1)?,
            caller_file: row.get(2)?,
            callee_name: row.get(3)?,
        })
    }

    pub fn search_symbols(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SymbolSearchHit>, StoreError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let fts_query = build_fts_query(query);
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.file_path, s.name, s.kind, s.signature, s.logic_hash,
                    s.sig_hash, s.body_hash, s.is_exported,
                    s.start_byte, s.end_byte, s.start_line, s.end_line, s.language,
                    -bm25(symbols_fts, 0.0, 4.0, 2.0, 2.0, 1.0) AS score
             FROM symbols_fts
             JOIN symbols s ON s.id = symbols_fts.symbol_id
             WHERE symbols_fts MATCH ?1
             ORDER BY score DESC, s.id ASC
             LIMIT ?2",
        )?;

        let rows = stmt.query_map(params![fts_query, limit as i64], |row| {
            let entry = Self::row_to_indexed_symbol(row)?;
            let score: f64 = row.get(14)?;
            Ok(SymbolSearchHit { entry, score })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(StoreError::from)
    }

    fn row_to_indexed_symbol(row: &rusqlite::Row<'_>) -> rusqlite::Result<IndexedSymbol> {
        let id: String = row.get(0)?;
        let file_path: String = row.get(1)?;
        let name: String = row.get(2)?;
        let kind_json: String = row.get(3)?;
        let signature: String = row.get(4)?;
        let logic_hash: String = row.get(5)?;
        let sig_hash: String = row.get(6)?;
        let body_hash: String = row.get(7)?;
        let is_exported: i64 = row.get(8)?;
        let start_byte: i64 = row.get(9)?;
        let end_byte: i64 = row.get(10)?;
        let start_line: i64 = row.get(11)?;
        let end_line: i64 = row.get(12)?;
        let lang_json: String = row.get(13)?;

        let kind: SymbolKind = serde_json::from_str(&kind_json).unwrap_or(SymbolKind::Function);
        let language: Language = serde_json::from_str(&lang_json).unwrap_or(Language::Rust);

        Ok(IndexedSymbol {
            symbol: Symbol {
                id,
                name,
                kind,
                file_path,
                start_byte: start_byte.max(0) as usize,
                end_byte: end_byte.max(0) as usize,
                signature,
                logic_hash: AstLogicHash(logic_hash),
                sig_hash: AstLogicHash(sig_hash),
                body_hash: AstLogicHash(body_hash),
                is_exported: is_exported != 0,
            },
            language,
            start_line: start_line.max(0) as usize,
            end_line: end_line.max(0) as usize,
        })
    }
}

fn split_identifier_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in input.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
        for lc in ch.to_lowercase() {
            cur.push(lc);
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn expand_search_tokens(input: &str) -> String {
    split_identifier_tokens(input).join(" ")
}

fn build_fts_query(query: &str) -> String {
    let terms: BTreeSet<String> = split_identifier_tokens(query).into_iter().collect();
    terms
        .into_iter()
        .map(|t| format!("\"{}\"", t))
        .collect::<Vec<_>>()
        .join(" OR ")
}
