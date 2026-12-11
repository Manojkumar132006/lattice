use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Supported programming languages in Lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
    Java,
    C,
    Cpp,
    CSharp,
    Ruby,
}

/// The kind of semantic symbol extracted from an AST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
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

/// Content-addressed SHA-256 object identifier (64 lowercase hex characters).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ObjectHash(pub String);

impl ObjectHash {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Validates that the hash is a 64-character lowercase hexadecimal string.
    pub fn is_valid(&self) -> bool {
        self.0.len() == 64
            && self
                .0
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }
}

impl fmt::Display for ObjectHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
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

/// A content-addressed Merkle node in Lattice's Token Tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenNode {
    /// Raw file or symbol byte payload stored in the CAS.
    Blob { content_hash: ObjectHash },
    /// Directory / module tree mapping sorted names to child `TokenNode` hashes.
    Tree {
        entries: BTreeMap<String, ObjectHash>,
    },
    /// Semantic symbol map for a single file, keyed by symbol ID.
    SymbolTree {
        file_path: String,
        symbols: BTreeMap<String, AstLogicHash>,
    },
}

/// A point-in-time snapshot pairing a TokenTree root with its Operation Log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub tree_hash: ObjectHash,
    pub op_hash: ObjectHash,
}

/// The specific state transition recorded in an `Operation`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationKind {
    WorkspaceCreated {
        workspace_id: String,
        agent_id: String,
        base_tree: ObjectHash,
    },
    SnapshotRecorded {
        workspace_id: String,
        tree_hash: ObjectHash,
        message: String,
    },
    WorkspaceRebased {
        workspace_id: String,
        onto_workspace: String,
        new_base_tree: ObjectHash,
        new_head_tree: ObjectHash,
        conflicts_count: usize,
    },
    OperationRestored {
        workspace_id: String,
        restored_op: ObjectHash,
        restored_base_tree: ObjectHash,
        restored_head_tree: ObjectHash,
    },
    WorkspacesMerged {
        workspace_id: String,
        source_workspace: String,
        common_base_tree: ObjectHash,
        new_head_tree: ObjectHash,
        conflicts_count: usize,
    },
    VerificationRecorded {
        workspace_id: String,
        gate: PromotionGate,
    },
}

/// An immutable, content-addressed entry in the append-only Operation Log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub prev_op: Option<ObjectHash>,
    pub timestamp_secs: u64,
    pub actor: String,
    pub kind: OperationKind,
}

/// Cryptographic attestation produced by `lt verify` for an `AgentWorkspace` snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromotionGate {
    pub workspace_id: String,
    pub tree_hash: ObjectHash,
    pub command: String,
    pub passed: bool,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub timestamp_secs: u64,
    /// SHA-256 attestation over the gate payload.
    pub attestation_hash: ObjectHash,
}

/// An isolated working copy assigned to a single coding agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentWorkspace {
    pub workspace_id: String,
    pub agent_id: String,
    #[serde(default)]
    pub git_branch: Option<String>,
    pub base_tree: ObjectHash,
    pub head_tree: ObjectHash,
    pub head_op: ObjectHash,
    pub verified: bool,
    #[serde(default)]
    pub last_gate: Option<PromotionGate>,
    #[serde(default)]
    pub conflicts: Vec<SemanticConflict>,
}

/// Automated semantic version impact computed from public API contract diffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SemVerImpact {
    None,
    Patch,
    Minor,
    Major,
}

/// Classification of a symbol-level semantic diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffKind {
    Added,
    Removed,
    ModifiedSignature,
    ModifiedLogic,
    Reformatted,
}

/// A single symbol-level change with its SemVer impact and caller blast radius.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolDiff {
    pub name: String,
    pub kind: SymbolKind,
    pub file_path: String,
    pub change: DiffKind,
    pub semver_impact: SemVerImpact,
    pub impacted_callers: Vec<String>,
}

/// Aggregated semantic diff report across one or more files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticDiffReport {
    pub changes: Vec<SymbolDiff>,
    pub overall_semver: SemVerImpact,
}

/// First-class conflict emitted when two concurrent changes mutate the same symbol's logic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticConflict {
    pub symbol_name: String,
    pub file_path: String,
    pub base_hash: Option<AstLogicHash>,
    pub ours_hash: Option<AstLogicHash>,
    pub theirs_hash: Option<AstLogicHash>,
}

/// Result of a symbol-level 3-way semantic merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeResult {
    pub merged_source: String,
    pub conflicts: Vec<SemanticConflict>,
    pub auto_merged_symbols: Vec<String>,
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
    pub sig_hash: AstLogicHash,
    pub body_hash: AstLogicHash,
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
