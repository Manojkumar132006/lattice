use crate::cas::StoreError;
use crate::codec::{
    read_header, read_len, read_str, read_u32, read_u64, read_u8, write_len, write_str, write_u32,
    write_u64, write_u8,
};
use lt_ast::{detect_language, AstEngine, ExtractedSymbolInfo};
use lt_core::{AstLogicHash, Language, ObjectHash, Symbol, SymbolKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const INDEX_BIN_FILE_NAME: &str = "symbol_index.bin";
const INDEX_JSON_FILE_NAME: &str = "symbol_index.json";
const INDEX_MAGIC: &[u8; 4] = b"LTSI";
const INDEX_VERSION: u32 = 1;
const BM25_K1: f64 = 1.5;
const BM25_B: f64 = 0.75;

/// A persisted symbol record with its language and 1-based line span.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedSymbol {
    pub symbol: Symbol,
    pub language: Language,
    pub start_line: usize,
    pub end_line: usize,
}

/// A persisted call/reference edge from a caller symbol to a referenced identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallEdge {
    pub caller_id: String,
    pub caller_name: String,
    pub caller_file: String,
    pub callee_name: String,
}

/// A BM25-ranked symbol search hit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolSearchHit {
    pub entry: IndexedSymbol,
    pub score: f64,
}

/// Summary of the most recent incremental index update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexUpdateStats {
    pub reindexed_files: usize,
    pub skipped_files: usize,
    pub removed_files: usize,
}

/// Summary statistics for the persisted symbol, edge, and lexical index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexStats {
    pub files_count: usize,
    pub symbols_count: usize,
    pub edges_count: usize,
    pub last_update: IndexUpdateStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IndexedFileRecord {
    content_hash: ObjectHash,
    language: Language,
    symbol_ids: Vec<String>,
}

/// Persistent symbol, call-edge, and BM25 lexical index stored under `.lt/symbol_index.bin`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SymbolIndex {
    files: BTreeMap<String, IndexedFileRecord>,
    symbols: BTreeMap<String, IndexedSymbol>,
    #[serde(skip)]
    name_to_ids: BTreeMap<String, Vec<String>>,
    edges_by_caller: BTreeMap<String, Vec<CallEdge>>,
    #[serde(skip)]
    edges_by_callee: BTreeMap<String, Vec<CallEdge>>,
    doc_terms: BTreeMap<String, BTreeMap<String, u32>>,
    #[serde(skip)]
    doc_lens: BTreeMap<String, u32>,
    #[serde(skip)]
    total_doc_len: u64,
    #[serde(skip)]
    postings: BTreeMap<String, BTreeMap<String, u32>>,
    last_update: IndexUpdateStats,
}

impl SymbolIndex {
    pub fn load(lt_root: &Path) -> Self {
        let bin_path = lt_root.join(INDEX_BIN_FILE_NAME);
        let json_path = lt_root.join(INDEX_JSON_FILE_NAME);
        let mut idx: Self = Self::read_bin(&bin_path)
            .ok()
            .or_else(|| {
                fs::read(&json_path)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            })
            .unwrap_or_default();
        idx.rebuild_derived_indices();
        idx
    }

    fn rebuild_derived_indices(&mut self) {
        self.name_to_ids.clear();
        for (id, entry) in &self.symbols {
            self.name_to_ids
                .entry(entry.symbol.name.clone())
                .or_default()
                .push(id.clone());
        }

        self.edges_by_callee.clear();
        for edges in self.edges_by_caller.values() {
            for edge in edges {
                self.edges_by_callee
                    .entry(edge.callee_name.clone())
                    .or_default()
                    .push(edge.clone());
            }
        }

        self.doc_lens.clear();
        self.postings.clear();
        self.total_doc_len = 0;
        for (sym_id, tf_map) in &self.doc_terms {
            let doc_len: u32 = tf_map.values().copied().sum();
            self.doc_lens.insert(sym_id.clone(), doc_len);
            self.total_doc_len += u64::from(doc_len);
            for (term, &tf) in tf_map {
                self.postings
                    .entry(term.clone())
                    .or_default()
                    .insert(sym_id.clone(), tf);
            }
        }
    }

    pub fn exists_on_disk(lt_root: &Path) -> bool {
        Self::bin_exists_on_disk(lt_root) || lt_root.join(INDEX_JSON_FILE_NAME).exists()
    }

    pub fn bin_exists_on_disk(lt_root: &Path) -> bool {
        lt_root.join(INDEX_BIN_FILE_NAME).exists()
    }

    pub fn save(&self, lt_root: &Path) -> Result<(), StoreError> {
        let mut temp = NamedTempFile::new_in(lt_root)?;
        {
            let mut writer = BufWriter::new(temp.as_file_mut());
            self.write_bin(&mut writer)?;
            writer.flush()?;
        }
        temp.persist(lt_root.join(INDEX_BIN_FILE_NAME))
            .map_err(|e| StoreError::Io(e.error))?;
        Ok(())
    }

    fn write_bin(&self, w: &mut impl Write) -> io::Result<()> {
        w.write_all(INDEX_MAGIC)?;
        write_u32(w, INDEX_VERSION)?;

        // 1. files
        write_len(w, self.files.len())?;
        for (path, rec) in &self.files {
            write_str(w, path)?;
            write_str(w, rec.content_hash.as_str())?;
            write_u8(w, language_to_u8(rec.language))?;
            write_len(w, rec.symbol_ids.len())?;
            for id in &rec.symbol_ids {
                write_str(w, id)?;
            }
        }

        // 2. symbols
        write_len(w, self.symbols.len())?;
        for (id, entry) in &self.symbols {
            write_str(w, id)?;
            write_symbol(w, &entry.symbol)?;
            write_u8(w, language_to_u8(entry.language))?;
            write_u64(w, entry.start_line as u64)?;
            write_u64(w, entry.end_line as u64)?;
        }

        // 3. edges_by_caller
        write_len(w, self.edges_by_caller.len())?;
        for (caller_id, edges) in &self.edges_by_caller {
            write_str(w, caller_id)?;
            write_len(w, edges.len())?;
            for edge in edges {
                write_str(w, &edge.caller_id)?;
                write_str(w, &edge.caller_name)?;
                write_str(w, &edge.caller_file)?;
                write_str(w, &edge.callee_name)?;
            }
        }

        // 4. doc_terms
        write_len(w, self.doc_terms.len())?;
        for (sym_id, tf_map) in &self.doc_terms {
            write_str(w, sym_id)?;
            write_len(w, tf_map.len())?;
            for (term, &tf) in tf_map {
                write_str(w, term)?;
                write_u32(w, tf)?;
            }
        }

        // 5. last_update
        write_u64(w, self.last_update.reindexed_files as u64)?;
        write_u64(w, self.last_update.skipped_files as u64)?;
        write_u64(w, self.last_update.removed_files as u64)?;

        Ok(())
    }

    fn read_bin(path: &Path) -> io::Result<Self> {
        let file = fs::File::open(path)?;
        let mut r = BufReader::new(file);
        read_header(&mut r, INDEX_MAGIC, INDEX_VERSION)?;

        // 1. files
        let files_len = read_len(&mut r)?;
        let mut files = BTreeMap::new();
        for _ in 0..files_len {
            let file_path = read_str(&mut r)?;
            let content_hash = ObjectHash(read_str(&mut r)?);
            let language = u8_to_language(read_u8(&mut r)?)?;
            let ids_len = read_len(&mut r)?;
            let mut symbol_ids = Vec::with_capacity(ids_len);
            for _ in 0..ids_len {
                symbol_ids.push(read_str(&mut r)?);
            }
            files.insert(
                file_path,
                IndexedFileRecord {
                    content_hash,
                    language,
                    symbol_ids,
                },
            );
        }

        // 2. symbols
        let syms_len = read_len(&mut r)?;
        let mut symbols = BTreeMap::new();
        for _ in 0..syms_len {
            let id = read_str(&mut r)?;
            let symbol = read_symbol(&mut r)?;
            let language = u8_to_language(read_u8(&mut r)?)?;
            let start_line = read_u64(&mut r)? as usize;
            let end_line = read_u64(&mut r)? as usize;
            symbols.insert(
                id,
                IndexedSymbol {
                    symbol,
                    language,
                    start_line,
                    end_line,
                },
            );
        }

        // 3. edges_by_caller
        let callers_len = read_len(&mut r)?;
        let mut edges_by_caller = BTreeMap::new();
        for _ in 0..callers_len {
            let caller_id = read_str(&mut r)?;
            let edges_len = read_len(&mut r)?;
            let mut edges = Vec::with_capacity(edges_len);
            for _ in 0..edges_len {
                edges.push(CallEdge {
                    caller_id: read_str(&mut r)?,
                    caller_name: read_str(&mut r)?,
                    caller_file: read_str(&mut r)?,
                    callee_name: read_str(&mut r)?,
                });
            }
            edges_by_caller.insert(caller_id, edges);
        }

        // 4. doc_terms
        let docs_len = read_len(&mut r)?;
        let mut doc_terms = BTreeMap::new();
        for _ in 0..docs_len {
            let sym_id = read_str(&mut r)?;
            let tf_len = read_len(&mut r)?;
            let mut tf_map = BTreeMap::new();
            for _ in 0..tf_len {
                let term = read_str(&mut r)?;
                let tf = read_u32(&mut r)?;
                tf_map.insert(term, tf);
            }
            doc_terms.insert(sym_id, tf_map);
        }

        // 5. last_update
        let last_update = IndexUpdateStats {
            reindexed_files: read_u64(&mut r)? as usize,
            skipped_files: read_u64(&mut r)? as usize,
            removed_files: read_u64(&mut r)? as usize,
        };

        Ok(Self {
            files,
            symbols,
            edges_by_caller,
            doc_terms,
            last_update,
            ..Self::default()
        })
    }

    /// Returns `true` if `file_path` is already indexed with `content_hash`.
    pub fn is_file_current(&self, file_path: &str, content_hash: &ObjectHash) -> bool {
        self.files
            .get(file_path)
            .is_some_and(|rec| &rec.content_hash == content_hash)
    }

    pub fn indexed_file_paths(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    pub fn set_last_update(&mut self, stats: IndexUpdateStats) {
        self.last_update = stats;
    }

    pub fn stats(&self) -> IndexStats {
        let edges_count: usize = self.edges_by_caller.values().map(Vec::len).sum();
        IndexStats {
            files_count: self.files.len(),
            symbols_count: self.symbols.len(),
            edges_count,
            last_update: self.last_update.clone(),
        }
    }

    /// Removes a file and all of its symbols, edges, and BM25 postings from the index.
    pub fn remove_file(&mut self, file_path: &str) -> bool {
        let Some(record) = self.files.remove(file_path) else {
            return false;
        };

        for sym_id in record.symbol_ids {
            self.remove_symbol(&sym_id);
        }
        true
    }

    fn remove_symbol(&mut self, sym_id: &str) {
        if let Some(entry) = self.symbols.remove(sym_id) {
            if let Some(ids) = self.name_to_ids.get_mut(&entry.symbol.name) {
                ids.retain(|id| id != sym_id);
                if ids.is_empty() {
                    self.name_to_ids.remove(&entry.symbol.name);
                }
            }
        }

        if let Some(edges) = self.edges_by_caller.remove(sym_id) {
            for edge in edges {
                if let Some(callers) = self.edges_by_callee.get_mut(&edge.callee_name) {
                    callers.retain(|e| e.caller_id != sym_id);
                    if callers.is_empty() {
                        self.edges_by_callee.remove(&edge.callee_name);
                    }
                }
            }
        }

        if let Some(terms) = self.doc_terms.remove(sym_id) {
            for term in terms.keys() {
                if let Some(doc_map) = self.postings.get_mut(term) {
                    doc_map.remove(sym_id);
                    if doc_map.is_empty() {
                        self.postings.remove(term);
                    }
                }
            }
        }

        if let Some(len) = self.doc_lens.remove(sym_id) {
            self.total_doc_len = self.total_doc_len.saturating_sub(u64::from(len));
        }
    }

    /// Parses and indexes a single source file, replacing any prior entries for `file_path`.
    pub fn upsert_file(
        &mut self,
        engine: &AstEngine,
        file_path: &str,
        content_hash: ObjectHash,
        source: &str,
    ) -> Result<bool, StoreError> {
        let Some(lang) = detect_language(file_path) else {
            self.remove_file(file_path);
            return Ok(false);
        };

        let extracted = engine.extract_index_data(file_path, source, lang).ok();
        Ok(self.upsert_extracted_file(file_path, content_hash, lang, extracted, source))
    }

    /// Indexes pre-extracted symbol/edge data for `file_path`, replacing any prior entries.
    pub fn upsert_extracted_file(
        &mut self,
        file_path: &str,
        content_hash: ObjectHash,
        lang: Language,
        extracted: Option<Vec<ExtractedSymbolInfo>>,
        source: &str,
    ) -> bool {
        self.remove_file(file_path);

        let Some(extracted) = extracted else {
            // Keep file hash recorded with empty symbols so unparseable files aren't retried endlessly.
            self.files.insert(
                file_path.to_string(),
                IndexedFileRecord {
                    content_hash,
                    language: lang,
                    symbol_ids: Vec::new(),
                },
            );
            return true;
        };

        let mut symbol_ids = Vec::with_capacity(extracted.len());
        for info in extracted {
            let sym_id = info.symbol.id.clone();
            symbol_ids.push(sym_id.clone());
            self.insert_symbol(info, lang, source);
        }

        self.files.insert(
            file_path.to_string(),
            IndexedFileRecord {
                content_hash,
                language: lang,
                symbol_ids,
            },
        );
        true
    }

    fn insert_symbol(&mut self, info: ExtractedSymbolInfo, lang: Language, source: &str) {
        let sym_id = info.symbol.id.clone();
        let sym_name = info.symbol.name.clone();
        let file_path = info.symbol.file_path.clone();

        // 1. Insert symbol & exact name map.
        self.name_to_ids
            .entry(sym_name.clone())
            .or_default()
            .push(sym_id.clone());

        // 2. Insert call/reference edges.
        if !info.references.is_empty() {
            let mut caller_edges = Vec::with_capacity(info.references.len());
            for callee in info.references {
                let edge = CallEdge {
                    caller_id: sym_id.clone(),
                    caller_name: sym_name.clone(),
                    caller_file: file_path.clone(),
                    callee_name: callee.clone(),
                };
                self.edges_by_callee
                    .entry(callee)
                    .or_default()
                    .push(edge.clone());
                caller_edges.push(edge);
            }
            self.edges_by_caller.insert(sym_id.clone(), caller_edges);
        }

        // 3. Build weighted BM25 term frequencies.
        let mut tf_map: BTreeMap<String, u32> = BTreeMap::new();
        add_weighted_tokens(&mut tf_map, &info.symbol.name, 4);
        add_weighted_tokens(&mut tf_map, &info.symbol.file_path, 2);
        add_weighted_tokens(&mut tf_map, &info.symbol.signature, 2);
        if let Some(body) = source.get(info.symbol.start_byte..info.symbol.end_byte) {
            add_weighted_tokens(&mut tf_map, body, 1);
        }

        let doc_len: u32 = tf_map.values().copied().sum();
        for (term, &tf) in &tf_map {
            self.postings
                .entry(term.clone())
                .or_default()
                .insert(sym_id.clone(), tf);
        }
        self.doc_terms.insert(sym_id.clone(), tf_map);
        self.doc_lens.insert(sym_id.clone(), doc_len);
        self.total_doc_len += u64::from(doc_len);

        self.symbols.insert(
            sym_id,
            IndexedSymbol {
                symbol: info.symbol,
                language: lang,
                start_line: info.start_line,
                end_line: info.end_line,
            },
        );
    }

    pub fn get_file_symbols(&self, file_path: &str) -> Vec<IndexedSymbol> {
        let Some(rec) = self.files.get(file_path) else {
            return Vec::new();
        };
        rec.symbol_ids
            .iter()
            .filter_map(|id| self.symbols.get(id).cloned())
            .collect()
    }

    pub fn find_symbols_by_name(&self, name: &str) -> Vec<IndexedSymbol> {
        let Some(ids) = self.name_to_ids.get(name) else {
            return Vec::new();
        };
        let mut hits: Vec<IndexedSymbol> = ids
            .iter()
            .filter_map(|id| self.symbols.get(id).cloned())
            .collect();
        hits.sort_by(|a, b| a.symbol.id.cmp(&b.symbol.id));
        hits
    }

    pub fn find_callers(&self, symbol_name: &str) -> Vec<CallEdge> {
        let mut edges = self
            .edges_by_callee
            .get(symbol_name)
            .cloned()
            .unwrap_or_default();
        edges.sort_by(|a, b| a.caller_id.cmp(&b.caller_id));
        edges
    }

    pub fn find_callees(&self, symbol_id: &str) -> Vec<CallEdge> {
        let mut edges = self
            .edges_by_caller
            .get(symbol_id)
            .cloned()
            .unwrap_or_default();
        edges.sort_by(|a, b| a.callee_name.cmp(&b.callee_name));
        edges
    }

    pub fn all_symbols(&self) -> Vec<Symbol> {
        self.symbols.values().map(|s| s.symbol.clone()).collect()
    }

    pub fn all_edges(&self) -> Vec<CallEdge> {
        self.edges_by_caller
            .values()
            .flat_map(|v| v.iter().cloned())
            .collect()
    }

    pub(crate) fn legacy_file_records(&self) -> Vec<(String, ObjectHash, Language)> {
        self.files
            .iter()
            .map(|(path, rec)| (path.clone(), rec.content_hash.clone(), rec.language))
            .collect()
    }

    /// Runs BM25 lexical search across all indexed symbols, returning deterministic ranked hits.
    pub fn search_symbols(&self, query: &str, limit: usize) -> Vec<SymbolSearchHit> {
        if limit == 0 || self.symbols.is_empty() {
            return Vec::new();
        }

        let query_terms: BTreeSet<String> = tokenize(query).into_iter().collect();
        if query_terms.is_empty() {
            return Vec::new();
        }

        let n = self.symbols.len() as f64;
        let avgdl = (self.total_doc_len as f64 / n).max(1.0);
        let mut scores: BTreeMap<&str, f64> = BTreeMap::new();

        for term in &query_terms {
            let Some(doc_map) = self.postings.get(term) else {
                continue;
            };
            let df = doc_map.len() as f64;
            let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();

            for (doc_id, &tf) in doc_map {
                let tf_f = f64::from(tf);
                let dl = f64::from(*self.doc_lens.get(doc_id).unwrap_or(&1));
                let term_score =
                    idf * (tf_f * (BM25_K1 + 1.0)) / (tf_f + BM25_K1 * (1.0 - BM25_B + BM25_B * dl / avgdl));
                *scores.entry(doc_id.as_str()).or_insert(0.0) += term_score;
            }
        }

        let mut ranked: Vec<(&str, f64)> = scores.into_iter().collect();
        ranked.sort_by(|(id_a, score_a), (id_b, score_b)| {
            score_b
                .total_cmp(score_a)
                .then_with(|| id_a.cmp(id_b))
        });

        ranked
            .into_iter()
            .take(limit)
            .filter_map(|(id, score)| {
                self.symbols
                    .get(id)
                    .cloned()
                    .map(|entry| SymbolSearchHit { entry, score })
            })
            .collect()
    }
}

fn add_weighted_tokens(tf_map: &mut BTreeMap<String, u32>, text: &str, weight: u32) {
    for token in tokenize(text) {
        *tf_map.entry(token).or_insert(0) += weight;
    }
}

/// Tokenizes identifiers and prose into lowercase terms, preserving compound tokens
/// and splitting camelCase / PascalCase / snake_case boundaries.
fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if raw.is_empty() {
            continue;
        }
        let lower = raw.to_ascii_lowercase();
        out.push(lower.clone());

        // Split camelCase / PascalCase sub-tokens when present.
        let sub_tokens = split_camel_case(raw);
        if sub_tokens.len() > 1 {
            for sub in sub_tokens {
                let sub_lower = sub.to_ascii_lowercase();
                if sub_lower != lower {
                    out.push(sub_lower);
                }
            }
        }
    }
    out
}

fn split_camel_case(word: &str) -> Vec<&str> {
    let bytes = word.as_bytes();
    if bytes.len() <= 1 {
        return vec![word];
    }
    let mut parts = Vec::new();
    let mut start = 0usize;
    for i in 1..bytes.len() {
        let prev = bytes[i - 1];
        let curr = bytes[i];
        let next = bytes.get(i + 1).copied();

        let boundary = (prev.is_ascii_lowercase() && curr.is_ascii_uppercase())
            || (prev.is_ascii_uppercase()
                && curr.is_ascii_uppercase()
                && next.is_some_and(|n| n.is_ascii_lowercase()))
            || (prev.is_ascii_alphabetic() && curr.is_ascii_digit())
            || (prev.is_ascii_digit() && curr.is_ascii_alphabetic());

        if boundary {
            parts.push(&word[start..i]);
            start = i;
        }
    }
    parts.push(&word[start..]);
    parts
}

fn language_to_u8(lang: Language) -> u8 {
    match lang {
        Language::Rust => 0,
        Language::TypeScript => 1,
        Language::JavaScript => 2,
        Language::Python => 3,
        Language::Go => 4,
        Language::Java => 5,
        Language::C => 6,
        Language::Cpp => 7,
        Language::CSharp => 8,
        Language::Ruby => 9,
    }
}

fn u8_to_language(v: u8) -> io::Result<Language> {
    match v {
        0 => Ok(Language::Rust),
        1 => Ok(Language::TypeScript),
        2 => Ok(Language::JavaScript),
        3 => Ok(Language::Python),
        4 => Ok(Language::Go),
        5 => Ok(Language::Java),
        6 => Ok(Language::C),
        7 => Ok(Language::Cpp),
        8 => Ok(Language::CSharp),
        9 => Ok(Language::Ruby),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid language tag",
        )),
    }
}

fn symbol_kind_to_u8(kind: SymbolKind) -> u8 {
    match kind {
        SymbolKind::Function => 0,
        SymbolKind::Method => 1,
        SymbolKind::Class => 2,
        SymbolKind::Struct => 3,
        SymbolKind::Trait => 4,
        SymbolKind::Interface => 5,
        SymbolKind::Enum => 6,
        SymbolKind::Module => 7,
        SymbolKind::Constant => 8,
    }
}

fn u8_to_symbol_kind(v: u8) -> io::Result<SymbolKind> {
    match v {
        0 => Ok(SymbolKind::Function),
        1 => Ok(SymbolKind::Method),
        2 => Ok(SymbolKind::Class),
        3 => Ok(SymbolKind::Struct),
        4 => Ok(SymbolKind::Trait),
        5 => Ok(SymbolKind::Interface),
        6 => Ok(SymbolKind::Enum),
        7 => Ok(SymbolKind::Module),
        8 => Ok(SymbolKind::Constant),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid symbol kind tag",
        )),
    }
}

fn write_symbol(w: &mut impl Write, sym: &Symbol) -> io::Result<()> {
    write_str(w, &sym.id)?;
    write_str(w, &sym.name)?;
    write_u8(w, symbol_kind_to_u8(sym.kind))?;
    write_str(w, &sym.file_path)?;
    write_u64(w, sym.start_byte as u64)?;
    write_u64(w, sym.end_byte as u64)?;
    write_str(w, &sym.signature)?;
    write_str(w, &sym.sig_hash.0)?;
    write_str(w, &sym.body_hash.0)?;
    write_str(w, &sym.logic_hash.0)?;
    write_u8(w, u8::from(sym.is_exported))?;
    Ok(())
}

fn read_symbol(r: &mut impl Read) -> io::Result<Symbol> {
    Ok(Symbol {
        id: read_str(r)?,
        name: read_str(r)?,
        kind: u8_to_symbol_kind(read_u8(r)?)?,
        file_path: read_str(r)?,
        start_byte: read_u64(r)? as usize,
        end_byte: read_u64(r)? as usize,
        signature: read_str(r)?,
        sig_hash: AstLogicHash(read_str(r)?),
        body_hash: AstLogicHash(read_str(r)?),
        logic_hash: AstLogicHash(read_str(r)?),
        is_exported: read_u8(r)? != 0,
    })
}
