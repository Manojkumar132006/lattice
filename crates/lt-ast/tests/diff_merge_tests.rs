use lt_ast::{semantic_diff_file, semantic_merge_file, AstEngine};
use lt_core::{DiffKind, Language, SemVerImpact};

#[test]
fn diff_distinguishes_logic_signature_reformat_and_blast_radius() {
    let old_src = r#"
pub fn verify_token(token: &str) -> bool {
    !token.is_empty()
}

pub fn format_header(name: &str) -> String {
    format!("X-{name}")
}

pub fn deprecated_fn() {}
"#;

    let new_src = r#"
// Signature changed -> MAJOR
pub fn verify_token(token: &str, strict: bool) -> bool {
    !token.is_empty() && strict
}

// Only formatted/commented -> REFORMATTED (NONE)
pub fn format_header(
    name: &str, // header name
) -> String {
    format!("X-{name}")
}

// Added pub fn -> MINOR
pub fn refresh_token() -> bool {
    true
}
"#;

    let caller_src = r#"
pub fn login_handler() -> bool {
    verify_token("abc", true)
}
"#;

    let engine = AstEngine::new();
    let corpus = [("src/auth.rs", new_src), ("src/handler.rs", caller_src)];
    let report =
        semantic_diff_file(&engine, "src/auth.rs", old_src, new_src, Language::Rust, &corpus)
            .unwrap();

    assert_eq!(report.overall_semver, SemVerImpact::Major);

    let find = |name: &str| report.changes.iter().find(|c| c.name == name).unwrap();

    let verify = find("verify_token");
    assert_eq!(verify.change, DiffKind::ModifiedSignature);
    assert_eq!(verify.semver_impact, SemVerImpact::Major);
    assert_eq!(verify.impacted_callers, vec!["src/handler.rs::login_handler"]);

    let fmt = find("format_header");
    assert_eq!(fmt.change, DiffKind::Reformatted);
    assert_eq!(fmt.semver_impact, SemVerImpact::None);

    let added = find("refresh_token");
    assert_eq!(added.change, DiffKind::Added);
    assert_eq!(added.semver_impact, SemVerImpact::Minor);

    let removed = find("deprecated_fn");
    assert_eq!(removed.change, DiffKind::Removed);
    assert_eq!(removed.semver_impact, SemVerImpact::Major);
}

#[test]
fn merge_auto_resolves_disjoint_symbols_and_ignores_formatting() {
    let base = r#"pub fn alpha() -> i32 {
    1
}

pub fn beta() -> i32 {
    2
}"#;

    // Agent A mutates `alpha` and reformats `beta`
    let ours = r#"pub fn alpha() -> i32 {
    10
}

pub fn beta() -> i32 {
    // formatted by agent A
    2
}"#;

    // Agent B mutates `beta`
    let theirs = r#"pub fn alpha() -> i32 {
    1
}

pub fn beta() -> i32 {
    20
}"#;

    let engine = AstEngine::new();
    let res = semantic_merge_file(&engine, "lib.rs", base, ours, theirs, Language::Rust).unwrap();

    assert!(res.conflicts.is_empty(), "disjoint symbols must auto-merge");
    assert!(res.merged_source.contains("10"));
    assert!(res.merged_source.contains("20"));
    assert_eq!(res.auto_merged_symbols, vec!["alpha", "beta"]);
}

#[test]
fn merge_emits_first_class_conflict_when_same_symbol_mutates_differently() {
    let base = "pub fn calc() -> i32 { 1 }";
    let ours = "pub fn calc() -> i32 { 2 }";
    let theirs = "pub fn calc() -> i32 { 3 }";

    let engine = AstEngine::new();
    let res = semantic_merge_file(&engine, "calc.rs", base, ours, theirs, Language::Rust).unwrap();

    assert_eq!(res.conflicts.len(), 1);
    assert_eq!(res.conflicts[0].symbol_name, "calc");
    assert!(res.merged_source.contains("<<<<<<< ours (symbol: calc)"));
    assert!(res.merged_source.contains(">>>>>>> theirs (symbol: calc)"));
}
