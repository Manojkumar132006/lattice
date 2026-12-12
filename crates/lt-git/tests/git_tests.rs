use lt_core::{DiffKind, SemVerImpact, SemanticDiffReport, SymbolDiff, SymbolKind};
use lt_git::{GitBridge, GitError};
use tempfile::tempdir;

#[test]
fn gix_in_process_reads_writes_and_lists_lattice_refs_without_git_cli() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    // Initialize a real Git repo in-process via gix (zero `git` binary invocation)
    gix::init(root).unwrap();
    assert!(GitBridge::is_git_repo(root));
    assert!(GitBridge::current_branch(root).is_some());

    // Store and read back a blob in-process
    let payload = b"lattice semantic token tree metadata";
    let oid = GitBridge::write_blob(root, payload).unwrap();
    assert_eq!(GitBridge::read_object(root, &oid).unwrap(), payload);

    // Atomically write, read, and list refs/lattice/*
    let full = GitBridge::write_lattice_ref(root, "workspaces/dev", &oid, "test write").unwrap();
    assert_eq!(full, "refs/lattice/workspaces/dev");
    assert_eq!(
        GitBridge::read_lattice_ref(root, "workspaces/dev").unwrap(),
        Some(oid.clone())
    );
    assert_eq!(
        GitBridge::read_lattice_ref(root, "workspaces/missing").unwrap(),
        None
    );

    let refs = GitBridge::list_lattice_refs(root).unwrap();
    assert_eq!(refs, vec![("workspaces/dev".to_string(), oid)]);

    // Invalid ref name rejected cleanly
    assert!(matches!(
        GitBridge::write_lattice_ref(root, "../escape", "0000", "bad"),
        Err(GitError::InvalidRefName(_))
    ));
}

#[test]
fn builds_semantic_pr_brief_markdown() {
    let report = SemanticDiffReport {
        overall_semver: SemVerImpact::Major,
        changes: vec![SymbolDiff {
            name: "parse_token".to_string(),
            kind: SymbolKind::Function,
            file_path: "src/parser.rs".to_string(),
            change: DiffKind::ModifiedSignature,
            semver_impact: SemVerImpact::Major,
            impacted_callers: vec!["run".to_string()],
        }],
    };
    let pr = GitBridge::build_semantic_pr("Refactor parser", "agent-a", &report);
    assert_eq!(pr.title, "Refactor parser");
    assert!(pr.body_markdown.contains("**Overall SemVer Impact:** `Major`"));
    assert!(pr.body_markdown.contains("`parse_token`"));
    assert!(pr.body_markdown.contains("Modified Sig"));
}
