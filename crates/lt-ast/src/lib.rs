pub mod diff;
pub mod merge;
pub mod slice;

pub use diff::{find_callers, semantic_diff_file};
pub use merge::semantic_merge_file;
pub use slice::{
    count_o200k_tokens, extract_ranked_token_slice, extract_token_slice, RankedSliceOptions,
    SliceGraphEdge,
};

use lt_core::{AstLogicHash, Language, Symbol, SymbolKind, SymbolSkeleton};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::sync::OnceLock;
use streaming_iterator::StreamingIterator;
use thiserror::Error;
use tree_sitter::{Language as TsLanguage, Node, Parser, Query, QueryCursor, Tree};

const RUST_SYMBOLS_QUERY: &str = include_str!("../../../queries/rust/symbols.scm");
const TS_SYMBOLS_QUERY: &str = include_str!("../../../queries/typescript/symbols.scm");
const JS_SYMBOLS_QUERY: &str = include_str!("../../../queries/javascript/symbols.scm");
const PY_SYMBOLS_QUERY: &str = include_str!("../../../queries/python/symbols.scm");
const GO_SYMBOLS_QUERY: &str = include_str!("../../../queries/go/symbols.scm");
const JAVA_SYMBOLS_QUERY: &str = include_str!("../../../queries/java/symbols.scm");
const C_SYMBOLS_QUERY: &str = include_str!("../../../queries/c/symbols.scm");
const CPP_SYMBOLS_QUERY: &str = include_str!("../../../queries/cpp/symbols.scm");
const CSHARP_SYMBOLS_QUERY: &str = include_str!("../../../queries/csharp/symbols.scm");
const RUBY_SYMBOLS_QUERY: &str = include_str!("../../../queries/ruby/symbols.scm");

#[derive(Debug, Error)]
pub enum AstError {
    #[error("unsupported language: {0:?}")]
    UnsupportedLanguage(Language),

    #[error("failed to parse source file")]
    ParseFailed,

    #[error("tree-sitter query error: {0}")]
    Query(#[from] tree_sitter::QueryError),
}

struct LanguageSpec {
    ts_language: TsLanguage,
    query_src: &'static str,
    body_placeholder: &'static str,
}

impl LanguageSpec {
    fn for_language(lang: Language) -> Self {
        match lang {
            Language::Rust => Self {
                ts_language: tree_sitter_rust::LANGUAGE.into(),
                query_src: RUST_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::TypeScript => Self {
                ts_language: tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
                query_src: TS_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::JavaScript => Self {
                ts_language: tree_sitter_javascript::LANGUAGE.into(),
                query_src: JS_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::Python => Self {
                ts_language: tree_sitter_python::LANGUAGE.into(),
                query_src: PY_SYMBOLS_QUERY,
                body_placeholder: "...",
            },
            Language::Go => Self {
                ts_language: tree_sitter_go::LANGUAGE.into(),
                query_src: GO_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::Java => Self {
                ts_language: tree_sitter_java::LANGUAGE.into(),
                query_src: JAVA_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::C => Self {
                ts_language: tree_sitter_c::LANGUAGE.into(),
                query_src: C_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::Cpp => Self {
                ts_language: tree_sitter_cpp::LANGUAGE.into(),
                query_src: CPP_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::CSharp => Self {
                ts_language: tree_sitter_c_sharp::LANGUAGE.into(),
                query_src: CSHARP_SYMBOLS_QUERY,
                body_placeholder: "{ /* ... */ }",
            },
            Language::Ruby => Self {
                ts_language: tree_sitter_ruby::LANGUAGE.into(),
                query_src: RUBY_SYMBOLS_QUERY,
                body_placeholder: "# ...",
            },
        }
    }
}

/// Detects `Language` from a file path extension.
pub fn detect_language(path: &str) -> Option<Language> {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())?;
    match ext {
        "rs" => Some(Language::Rust),
        "ts" | "tsx" => Some(Language::TypeScript),
        "js" | "jsx" | "mjs" | "cjs" => Some(Language::JavaScript),
        "py" => Some(Language::Python),
        "go" => Some(Language::Go),
        "java" => Some(Language::Java),
        "c" | "h" => Some(Language::C),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => Some(Language::Cpp),
        "cs" => Some(Language::CSharp),
        "rb" => Some(Language::Ruby),
        _ => None,
    }
}

/// Symbol plus 1-based line span and extracted identifier references for indexing.
#[derive(Debug, Clone)]
pub struct ExtractedSymbolInfo {
    pub symbol: Symbol,
    pub start_line: usize,
    pub end_line: usize,
    pub references: Vec<String>,
}

pub struct AstEngine;

impl Default for AstEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AstEngine {
    pub fn new() -> Self {
        Self
    }

    /// Parses source code into a Tree-sitter Concrete Syntax Tree (CST) for `lang`.
    pub fn parse(&self, source: &str, lang: Language) -> Result<Tree, AstError> {
        let spec = LanguageSpec::for_language(lang);
        let mut parser = Parser::new();
        parser
            .set_language(&spec.ts_language)
            .map_err(|_| AstError::ParseFailed)?;
        parser.parse(source, None).ok_or(AstError::ParseFailed)
    }

    /// Parses Rust source code into a Tree-sitter CST.
    pub fn parse_rust(&self, source: &str) -> Result<Tree, AstError> {
        self.parse(source, Language::Rust)
    }

    /// Computes a deterministic SHA-256 hash over semantic CST leaf tokens
    /// within `[start_byte, end_byte)`, ignoring comments, whitespace, and
    /// trailing commas before closing delimiters (e.g. from `rustfmt` wrapping).
    pub fn hash_cst_range(
        node: Node<'_>,
        source: &str,
        start_byte: usize,
        end_byte: usize,
    ) -> AstLogicHash {
        let mut raw_tokens = Vec::new();
        Self::collect_semantic_tokens(node, source, start_byte, end_byte, &mut raw_tokens);

        let mut hasher = Sha256::new();
        for i in 0..raw_tokens.len() {
            let (kind, text) = raw_tokens[i];
            let is_trailing_comma = text == ","
                && raw_tokens
                    .get(i + 1)
                    .is_some_and(|(_, next)| matches!(*next, ")" | "]" | "}"));
            if is_trailing_comma {
                continue;
            }
            hasher.update(kind.as_bytes());
            hasher.update(b":");
            hasher.update(text.as_bytes());
            hasher.update(b"\n");
        }
        AstLogicHash::new(hex::encode(hasher.finalize()))
    }

    fn collect_semantic_tokens<'a>(
        node: Node<'a>,
        source: &'a str,
        start_byte: usize,
        end_byte: usize,
        out: &mut Vec<(&'static str, &'a str)>,
    ) {
        if node.end_byte() <= start_byte || node.start_byte() >= end_byte {
            return;
        }

        let kind = node.kind();
        if matches!(kind, "line_comment" | "block_comment" | "comment") {
            return;
        }

        if node.child_count() == 0 {
            let text = &source[node.start_byte()..node.end_byte()];
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                out.push((kind, trimmed));
            }
            return;
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            Self::collect_semantic_tokens(child, source, start_byte, end_byte, out);
        }
    }

    fn combine_hashes(sig_hash: &AstLogicHash, body_hash: &AstLogicHash) -> AstLogicHash {
        let mut hasher = Sha256::new();
        hasher.update(sig_hash.0.as_bytes());
        hasher.update(b":");
        hasher.update(body_hash.0.as_bytes());
        AstLogicHash::new(hex::encode(hasher.finalize()))
    }

    fn is_symbol_exported(
        lang: Language,
        item: Node<'_>,
        vis_node: Option<Node<'_>>,
        name: &str,
        source: &str,
    ) -> bool {
        match lang {
            Language::Rust => vis_node.is_some(),
            Language::TypeScript | Language::JavaScript => item
                .parent()
                .is_some_and(|p| p.kind() == "export_statement"),
            Language::Python => !name.starts_with('_'),
            Language::Go => name.chars().next().is_some_and(|c| c.is_uppercase()),
            Language::Java | Language::CSharp => vis_node
                .is_some_and(|v| source[v.start_byte()..v.end_byte()].contains("public")),
            Language::C | Language::Cpp => !source[item.start_byte()..item.end_byte()]
                .trim_start()
                .starts_with("static "),
            Language::Ruby => !name.starts_with('_'),
        }
    }

    fn is_inside_container(node: Node<'_>) -> bool {
        let mut cur = node.parent();
        while let Some(p) = cur {
            if matches!(
                p.kind(),
                "impl_item" | "trait_item" | "class_declaration" | "class_definition" | "method_declaration"
            ) {
                return true;
            }
            cur = p.parent();
        }
        false
    }

    /// Extracts all symbols from `source` using the language's declarative `.scm` query.
    pub fn extract_symbols(
        &self,
        file_path: &str,
        source: &str,
        lang: Language,
    ) -> Result<Vec<Symbol>, AstError> {
        let tree = self.parse(source, lang)?;
        let infos = self.extract_from_tree(file_path, source, lang, &tree, false)?;
        Ok(infos.into_iter().map(|info| info.symbol).collect())
    }

    /// Extracts symbols, 1-based line spans, and call/reference identifiers in a single parse.
    pub fn extract_index_data(
        &self,
        file_path: &str,
        source: &str,
        lang: Language,
    ) -> Result<Vec<ExtractedSymbolInfo>, AstError> {
        let tree = self.parse(source, lang)?;
        self.extract_from_tree(file_path, source, lang, &tree, true)
    }

    fn cached_query(lang: Language) -> &'static Query {
        static RUST: OnceLock<Query> = OnceLock::new();
        static TYPESCRIPT: OnceLock<Query> = OnceLock::new();
        static JAVASCRIPT: OnceLock<Query> = OnceLock::new();
        static PYTHON: OnceLock<Query> = OnceLock::new();
        static GO: OnceLock<Query> = OnceLock::new();
        static JAVA: OnceLock<Query> = OnceLock::new();
        static C: OnceLock<Query> = OnceLock::new();
        static CPP: OnceLock<Query> = OnceLock::new();
        static CSHARP: OnceLock<Query> = OnceLock::new();
        static RUBY: OnceLock<Query> = OnceLock::new();

        let lock = match lang {
            Language::Rust => &RUST,
            Language::TypeScript => &TYPESCRIPT,
            Language::JavaScript => &JAVASCRIPT,
            Language::Python => &PYTHON,
            Language::Go => &GO,
            Language::Java => &JAVA,
            Language::C => &C,
            Language::Cpp => &CPP,
            Language::CSharp => &CSHARP,
            Language::Ruby => &RUBY,
        };

        lock.get_or_init(|| {
            let spec = LanguageSpec::for_language(lang);
            Query::new(&spec.ts_language, spec.query_src)
                .expect("built-in tree-sitter query should be valid")
        })
    }

    fn extract_from_tree(
        &self,
        file_path: &str,
        source: &str,
        lang: Language,
        tree: &Tree,
        collect_refs: bool,
    ) -> Result<Vec<ExtractedSymbolInfo>, AstError> {
        let query = Self::cached_query(lang);
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(query, tree.root_node(), source.as_bytes());

        let idx_fn_item = query.capture_index_for_name("fn.item");
        let idx_fn_vis = query.capture_index_for_name("fn.vis");
        let idx_fn_name = query.capture_index_for_name("fn.name");
        let idx_fn_body = query.capture_index_for_name("fn.body");

        let idx_struct_item = query.capture_index_for_name("struct.item");
        let idx_struct_vis = query.capture_index_for_name("struct.vis");
        let idx_struct_name = query.capture_index_for_name("struct.name");

        let idx_enum_item = query.capture_index_for_name("enum.item");
        let idx_enum_vis = query.capture_index_for_name("enum.vis");
        let idx_enum_name = query.capture_index_for_name("enum.name");

        let idx_trait_item = query.capture_index_for_name("trait.item");
        let idx_trait_vis = query.capture_index_for_name("trait.vis");
        let idx_trait_name = query.capture_index_for_name("trait.name");

        let idx_class_item = query.capture_index_for_name("class.item");
        let idx_class_vis = query.capture_index_for_name("class.vis");
        let idx_class_name = query.capture_index_for_name("class.name");

        let idx_iface_item = query.capture_index_for_name("interface.item");
        let idx_iface_vis = query.capture_index_for_name("interface.vis");
        let idx_iface_name = query.capture_index_for_name("interface.name");

        let mut results = Vec::new();

        while let Some(m) = matches.next() {
            let cap_node = |idx: Option<u32>| -> Option<Node<'_>> {
                let target = idx?;
                m.captures.iter().find(|c| c.index == target).map(|c| c.node)
            };

            if let Some(item) = cap_node(idx_fn_item) {
                let name_node = cap_node(idx_fn_name).unwrap();
                let body_node = cap_node(idx_fn_body).unwrap();
                let name = source[name_node.start_byte()..name_node.end_byte()].to_string();
                let is_exported = Self::is_symbol_exported(
                    lang,
                    item,
                    cap_node(idx_fn_vis),
                    &name,
                    source,
                );

                let kind = if item.kind() == "method_declaration"
                    || item.kind() == "method_definition"
                    || Self::is_inside_container(item)
                {
                    SymbolKind::Method
                } else {
                    SymbolKind::Function
                };

                let signature = source[item.start_byte()..body_node.start_byte()]
                    .trim()
                    .to_string();
                let sig_hash =
                    Self::hash_cst_range(item, source, item.start_byte(), body_node.start_byte());
                let body_hash = Self::hash_cst_range(
                    body_node,
                    source,
                    body_node.start_byte(),
                    body_node.end_byte(),
                );
                let logic_hash = Self::combine_hashes(&sig_hash, &body_hash);

                let (start_line, end_line) = Self::node_line_span(item);
                let references = if collect_refs {
                    Self::collect_node_references(item, source, &name)
                } else {
                    Vec::new()
                };

                results.push(ExtractedSymbolInfo {
                    symbol: Symbol {
                        id: format!("{file_path}::{name}@{}", item.start_byte()),
                        name,
                        kind,
                        file_path: file_path.to_string(),
                        start_byte: item.start_byte(),
                        end_byte: item.end_byte(),
                        signature,
                        sig_hash,
                        body_hash,
                        logic_hash,
                        is_exported,
                    },
                    start_line,
                    end_line,
                    references,
                });
            } else if let Some((item, name_node, vis, kind)) = cap_node(idx_struct_item)
                .map(|item| {
                    (
                        item,
                        cap_node(idx_struct_name),
                        cap_node(idx_struct_vis),
                        SymbolKind::Struct,
                    )
                })
                .or_else(|| {
                    cap_node(idx_enum_item).map(|item| {
                        (
                            item,
                            cap_node(idx_enum_name),
                            cap_node(idx_enum_vis),
                            SymbolKind::Enum,
                        )
                    })
                })
                .or_else(|| {
                    cap_node(idx_trait_item).map(|item| {
                        (
                            item,
                            cap_node(idx_trait_name),
                            cap_node(idx_trait_vis),
                            SymbolKind::Trait,
                        )
                    })
                })
                .or_else(|| {
                    cap_node(idx_class_item).map(|item| {
                        (
                            item,
                            cap_node(idx_class_name),
                            cap_node(idx_class_vis),
                            SymbolKind::Class,
                        )
                    })
                })
                .or_else(|| {
                    cap_node(idx_iface_item).map(|item| {
                        (
                            item,
                            cap_node(idx_iface_name),
                            cap_node(idx_iface_vis),
                            SymbolKind::Interface,
                        )
                    })
                })
            {
                let name_node = name_node.unwrap();
                let name = source[name_node.start_byte()..name_node.end_byte()].to_string();
                let is_exported = Self::is_symbol_exported(lang, item, vis, &name, source);
                let sig_hash =
                    Self::hash_cst_range(item, source, item.start_byte(), item.end_byte());
                let body_hash = AstLogicHash::new("");
                let logic_hash = Self::combine_hashes(&sig_hash, &body_hash);

                let (start_line, end_line) = Self::node_line_span(item);
                let references = if collect_refs {
                    Self::collect_node_references(item, source, &name)
                } else {
                    Vec::new()
                };

                results.push(ExtractedSymbolInfo {
                    symbol: Symbol {
                        id: format!("{file_path}::{name}@{}", item.start_byte()),
                        name,
                        kind,
                        file_path: file_path.to_string(),
                        start_byte: item.start_byte(),
                        end_byte: item.end_byte(),
                        signature: source[item.start_byte()..item.end_byte()].to_string(),
                        sig_hash,
                        body_hash,
                        logic_hash,
                        is_exported,
                    },
                    start_line,
                    end_line,
                    references,
                });
            }
        }

        results.sort_by_key(|info| info.symbol.start_byte);
        Ok(results)
    }

    fn node_line_span(node: Node<'_>) -> (usize, usize) {
        let start_line = node.start_position().row + 1;
        let end_pos = node.end_position();
        let end_line = if end_pos.column == 0 && end_pos.row > node.start_position().row {
            end_pos.row
        } else {
            end_pos.row + 1
        };
        (start_line, end_line)
    }

    fn collect_node_references(node: Node<'_>, source: &str, self_name: &str) -> Vec<String> {
        let mut refs = BTreeSet::new();
        Self::walk_identifiers(node, source, self_name, &mut refs);
        refs.into_iter().collect()
    }

    fn walk_identifiers(
        node: Node<'_>,
        source: &str,
        self_name: &str,
        out: &mut BTreeSet<String>,
    ) {
        let kind = node.kind();
        if matches!(
            kind,
            "line_comment"
                | "block_comment"
                | "comment"
                | "string_literal"
                | "raw_string_literal"
                | "string"
                | "template_string"
                | "interpreted_string_literal"
        ) {
            return;
        }

        if node.child_count() == 0 {
            if matches!(
                kind,
                "identifier"
                    | "type_identifier"
                    | "field_identifier"
                    | "property_identifier"
                    | "shorthand_field_identifier"
                    | "constant"
            ) {
                let text = source[node.start_byte()..node.end_byte()].trim();
                if !text.is_empty() && text != self_name {
                    out.insert(text.to_string());
                }
            }
            return;
        }

        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            Self::walk_identifiers(child, source, self_name, out);
        }
    }

    /// Generates a high-density skeleton, replacing function/method bodies with placeholders.
    pub fn extract_skeleton(&self, file_path: &str, content: &str, lang: Language) -> SymbolSkeleton {
        self.extract_skeleton_with_options(file_path, content, lang, false)
            .unwrap_or(SymbolSkeleton {
                file_path: file_path.to_string(),
                language: lang,
                skeleton_code: String::new(),
                symbols: Vec::new(),
            })
    }

    /// Generates a high-density skeleton with optional filtering to exported symbols only.
    pub fn extract_skeleton_with_options(
        &self,
        file_path: &str,
        source: &str,
        lang: Language,
        exported_only: bool,
    ) -> Result<SymbolSkeleton, AstError> {
        let spec = LanguageSpec::for_language(lang);
        let tree = self.parse(source, lang)?;
        let symbols: Vec<Symbol> = self
            .extract_from_tree(file_path, source, lang, &tree, false)?
            .into_iter()
            .map(|info| info.symbol)
            .collect();

        let query = Self::cached_query(lang);
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(query, tree.root_node(), source.as_bytes());

        let idx_fn_item = query.capture_index_for_name("fn.item");
        let idx_fn_vis = query.capture_index_for_name("fn.vis");
        let idx_fn_name = query.capture_index_for_name("fn.name");
        let idx_fn_body = query.capture_index_for_name("fn.body");

        let mut edits: Vec<(usize, usize, &'static str)> = Vec::new();
        while let Some(m) = matches.next() {
            let fn_item = idx_fn_item
                .and_then(|i| m.captures.iter().find(|c| c.index == i))
                .map(|c| c.node);
            let fn_body = idx_fn_body
                .and_then(|i| m.captures.iter().find(|c| c.index == i))
                .map(|c| c.node);
            let fn_vis = idx_fn_vis
                .and_then(|i| m.captures.iter().find(|c| c.index == i))
                .map(|c| c.node);
            let fn_name = idx_fn_name
                .and_then(|i| m.captures.iter().find(|c| c.index == i))
                .map(|c| &source[c.node.start_byte()..c.node.end_byte()])
                .unwrap_or("");

            if let (Some(item), Some(body)) = (fn_item, fn_body) {
                let is_exp = Self::is_symbol_exported(lang, item, fn_vis, fn_name, source);
                if exported_only && !is_exp && !Self::is_inside_container(item) {
                    let strip_start = item
                        .parent()
                        .filter(|p| p.kind() == "export_statement")
                        .map(|p| p.start_byte())
                        .unwrap_or(item.start_byte());
                    edits.push((strip_start, item.end_byte(), ""));
                } else {
                    edits.push((body.start_byte(), body.end_byte(), spec.body_placeholder));
                }
            }
        }

        edits.sort_by_key(|(start, _, _)| *start);
        let mut non_overlapping: Vec<(usize, usize, &'static str)> = Vec::new();
        let mut last_end = 0usize;
        for (start, end, repl) in edits {
            if start >= last_end {
                non_overlapping.push((start, end, repl));
                last_end = end;
            }
        }

        let mut out = String::with_capacity(source.len() / 2);
        let mut pos = 0usize;
        for (start, end, repl) in non_overlapping {
            out.push_str(&source[pos..start]);
            out.push_str(repl);
            pos = end;
        }
        out.push_str(&source[pos..]);

        let filtered_symbols = if exported_only {
            symbols.into_iter().filter(|s| s.is_exported).collect()
        } else {
            symbols
        };

        Ok(SymbolSkeleton {
            file_path: file_path.to_string(),
            language: lang,
            skeleton_code: out.trim().to_string(),
            symbols: filtered_symbols,
        })
    }
}
