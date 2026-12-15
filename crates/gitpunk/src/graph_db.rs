use crate::ServerError;
use lt_core::Symbol;
use lt_store::CallEdge;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoSummary {
    pub repo_id: String,
    pub repo_path: String,
    pub updated_at: i64,
    pub symbols_count: usize,
    pub edges_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossRepoSymbol {
    pub repo_id: String,
    pub symbol_id: String,
    pub name: String,
    pub kind: String,
    pub file_path: String,
    pub signature: String,
    pub logic_hash: String,
    pub sig_hash: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossRepoEdge {
    pub repo_id: String,
    pub caller_id: String,
    pub caller_name: String,
    pub caller_file: String,
    pub callee_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlastRadiusReport {
    pub target_symbol: String,
    pub definitions: Vec<CrossRepoSymbol>,
    pub impacted_edges: Vec<CrossRepoEdge>,
    pub impacted_repos: Vec<String>,
}

/// Persistent SQLite WAL store for `gitpunk`'s Company-Wide Context Graph.
pub struct ContextGraphDb {
    conn: Connection,
}

impl ContextGraphDb {
    pub fn open(data_dir: &Path) -> Result<Self, ServerError> {
        std::fs::create_dir_all(data_dir)?;
        let conn = Connection::open(data_dir.join("gitpunk.db"))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS repos (
                repo_id TEXT PRIMARY KEY,
                repo_path TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS repo_symbols (
                repo_id TEXT NOT NULL,
                symbol_id TEXT NOT NULL,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                file_path TEXT NOT NULL,
                signature TEXT NOT NULL,
                logic_hash TEXT NOT NULL,
                sig_hash TEXT NOT NULL,
                start_byte INTEGER NOT NULL,
                end_byte INTEGER NOT NULL,
                PRIMARY KEY (repo_id, symbol_id)
            );

            CREATE INDEX IF NOT EXISTS idx_repo_symbols_name ON repo_symbols(name);

            CREATE TABLE IF NOT EXISTS repo_edges (
                repo_id TEXT NOT NULL,
                caller_id TEXT NOT NULL,
                caller_name TEXT NOT NULL,
                caller_file TEXT NOT NULL,
                callee_name TEXT NOT NULL,
                PRIMARY KEY (repo_id, caller_id, callee_name)
            );

            CREATE INDEX IF NOT EXISTS idx_repo_edges_callee ON repo_edges(callee_name);
            ",
        )?;
        Ok(Self { conn })
    }

    pub fn upsert_repo_summary(
        &mut self,
        repo_id: &str,
        repo_path: &str,
        symbols: &[Symbol],
        edges: &[CallEdge],
    ) -> Result<(), ServerError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO repos (repo_id, repo_path, updated_at) VALUES (?1, ?2, ?3)",
            params![repo_id, repo_path, now],
        )?;
        tx.execute(
            "DELETE FROM repo_symbols WHERE repo_id = ?1",
            params![repo_id],
        )?;
        tx.execute(
            "DELETE FROM repo_edges WHERE repo_id = ?1",
            params![repo_id],
        )?;

        {
            let mut sym_stmt = tx.prepare(
                "INSERT OR REPLACE INTO repo_symbols
                 (repo_id, symbol_id, name, kind, file_path, signature, logic_hash, sig_hash, start_byte, end_byte)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            for s in symbols {
                let kind_str = format!("{:?}", s.kind);
                sym_stmt.execute(params![
                    repo_id,
                    s.id,
                    s.name,
                    kind_str,
                    s.file_path,
                    s.signature,
                    s.logic_hash.0,
                    s.sig_hash.0,
                    s.start_byte as i64,
                    s.end_byte as i64,
                ])?;
            }
        }

        {
            let mut edge_stmt = tx.prepare(
                "INSERT OR REPLACE INTO repo_edges
                 (repo_id, caller_id, caller_name, caller_file, callee_name)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for e in edges {
                edge_stmt.execute(params![
                    repo_id,
                    e.caller_id,
                    e.caller_name,
                    e.caller_file,
                    e.callee_name,
                ])?;
            }
        }

        tx.commit()?;
        Ok(())
    }

    pub fn list_repos(&self) -> Result<Vec<RepoSummary>, ServerError> {
        let mut stmt = self.conn.prepare(
            "SELECT r.repo_id, r.repo_path, r.updated_at,
                    (SELECT COUNT(*) FROM repo_symbols s WHERE s.repo_id = r.repo_id) AS symbols_count,
                    (SELECT COUNT(*) FROM repo_edges e WHERE e.repo_id = r.repo_id) AS edges_count
             FROM repos r
             ORDER BY r.updated_at DESC, r.repo_id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let sym_cnt: i64 = row.get(3)?;
            let edge_cnt: i64 = row.get(4)?;
            Ok(RepoSummary {
                repo_id: row.get(0)?,
                repo_path: row.get(1)?,
                updated_at: row.get(2)?,
                symbols_count: sym_cnt.max(0) as usize,
                edges_count: edge_cnt.max(0) as usize,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(ServerError::from)
    }

    pub fn repo_path(&self, repo_id: &str) -> Result<Option<String>, ServerError> {
        let mut stmt = self
            .conn
            .prepare("SELECT repo_path FROM repos WHERE repo_id = ?1")?;
        let mut rows = stmt.query(params![repo_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    pub fn find_symbols(
        &self,
        query: &str,
        repo_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CrossRepoSymbol>, ServerError> {
        let pattern = format!("%{query}%");
        let sql = if repo_filter.is_some() {
            "SELECT repo_id, symbol_id, name, kind, file_path, signature, logic_hash, sig_hash, start_byte, end_byte
             FROM repo_symbols
             WHERE repo_id = ?1 AND (name LIKE ?2 OR signature LIKE ?2 OR file_path LIKE ?2)
             ORDER BY (name = ?3) DESC, repo_id ASC, name ASC
             LIMIT ?4"
        } else {
            "SELECT repo_id, symbol_id, name, kind, file_path, signature, logic_hash, sig_hash, start_byte, end_byte
             FROM repo_symbols
             WHERE name LIKE ?1 OR signature LIKE ?1 OR file_path LIKE ?1
             ORDER BY (name = ?2) DESC, repo_id ASC, name ASC
             LIMIT ?3"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let rows = if let Some(repo) = repo_filter {
            stmt.query_map(params![repo, pattern, query, limit as i64], Self::row_to_symbol)?
        } else {
            stmt.query_map(params![pattern, query, limit as i64], Self::row_to_symbol)?
        };
        rows.collect::<Result<Vec<_>, _>>().map_err(ServerError::from)
    }

    /// Computes transitive cross-repo caller blast radius (up to `max_depth` hops).
    pub fn blast_radius(
        &self,
        symbol_name: &str,
        max_depth: usize,
    ) -> Result<BlastRadiusReport, ServerError> {
        let definitions = self.find_symbols(symbol_name, None, 25)?;
        let mut impacted_edges = Vec::new();
        let mut impacted_repos = BTreeSet::new();
        for def in &definitions {
            impacted_repos.insert(def.repo_id.clone());
        }

        let mut visited_names = BTreeSet::new();
        let mut queue = VecDeque::new();
        visited_names.insert(symbol_name.to_string());
        queue.push_back((symbol_name.to_string(), 0usize));

        let mut stmt = self.conn.prepare(
            "SELECT repo_id, caller_id, caller_name, caller_file, callee_name
             FROM repo_edges WHERE callee_name = ?1
             ORDER BY repo_id ASC, caller_id ASC",
        )?;

        while let Some((target, depth)) = queue.pop_front() {
            if depth >= max_depth {
                continue;
            }
            let rows = stmt.query_map(params![target], |row| {
                Ok(CrossRepoEdge {
                    repo_id: row.get(0)?,
                    caller_id: row.get(1)?,
                    caller_name: row.get(2)?,
                    caller_file: row.get(3)?,
                    callee_name: row.get(4)?,
                })
            })?;
            for row in rows {
                let edge = row?;
                impacted_repos.insert(edge.repo_id.clone());
                if visited_names.insert(edge.caller_name.clone()) {
                    queue.push_back((edge.caller_name.clone(), depth + 1));
                }
                impacted_edges.push(edge);
            }
        }

        Ok(BlastRadiusReport {
            target_symbol: symbol_name.to_string(),
            definitions,
            impacted_edges,
            impacted_repos: impacted_repos.into_iter().collect(),
        })
    }

    fn row_to_symbol(row: &rusqlite::Row<'_>) -> rusqlite::Result<CrossRepoSymbol> {
        let start_byte: i64 = row.get(8)?;
        let end_byte: i64 = row.get(9)?;
        Ok(CrossRepoSymbol {
            repo_id: row.get(0)?,
            symbol_id: row.get(1)?,
            name: row.get(2)?,
            kind: row.get(3)?,
            file_path: row.get(4)?,
            signature: row.get(5)?,
            logic_hash: row.get(6)?,
            sig_hash: row.get(7)?,
            start_byte: start_byte.max(0) as usize,
            end_byte: end_byte.max(0) as usize,
        })
    }
}
