use crate::cas::StoreError;
use lt_ast::{detect_language, AstEngine, ExtractedSymbolInfo};
use lt_core::{Language, ObjectHash, Symbol};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use tempfile::NamedTempFile;

const INDEX_FILE_NAME: &str = "symbol_index.json";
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

/// Persistent symbol, call-edge, and BM25 lexical index stored under `.lt/symbol_index.json`.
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
        let path = lt_root.join(INDEX_FILE_NAME);
        let mut idx: Self = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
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
        lt_root.join(INDEX_FILE_NAME).exists()
    }

    pub fn save(&self, lt_root: &Path) -> Result<(), StoreError> {
        let mut temp = NamedTempFile::new_in(lt_root)?;
        {
            let mut writer = std::io::BufWriter::new(temp.as_file_mut());
            serde_json::to_writer(&mut writer, self)?;
            writer.flush()?;
        }
        temp.persist(lt_root.join(INDEX_FILE_NAME))
            .map_err(|e| StoreError::Io(e.error))?;
        Ok(())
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
