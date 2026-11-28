use serde::{Deserialize, Serialize};

/// Supported programming languages in Lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
}

/// The kind of semantic symbol extracted from an AST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SymbolKind {
    Function,
    Method,
    Class,
    Struct,
    Trait,
    Interface,
    Enum,
    Module,
    Constant,
}

/// Cryptographic hash representing the executable logic of an AST node,
/// independent of whitespace, comments, and formatting.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AstLogicHash(pub String);

impl AstLogicHash {
    pub fn new(hash: impl Into<String>) -> Self {
        Self(hash.into())
    }
}

/// A discrete named symbol within a source file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Symbol {
    pub id: String,
    pub name: String,
    pub kind: SymbolKind,
    pub file_path: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub signature: String,
    pub logic_hash: AstLogicHash,
    pub is_exported: bool,
}

/// A high-density skeleton of a source file containing signatures without bodies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolSkeleton {
    pub file_path: String,
    pub language: Language,
    pub skeleton_code: String,
    pub symbols: Vec<Symbol>,
}

/// A targeted semantic slice containing a target symbol, its signature, and dependencies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticSlice {
    pub target_symbol: Symbol,
    pub body: String,
    pub caller_signatures: Vec<String>,
    pub dependency_signatures: Vec<String>,
}

/// Status of the co-located repository.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoStatus {
    pub branch: String,
    pub modified_symbols: Vec<Symbol>,
    pub unchanged_symbols_count: usize,
    pub is_colocated: bool,
}
