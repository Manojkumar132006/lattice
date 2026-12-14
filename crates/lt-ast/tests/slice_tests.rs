use lt_ast::{
    count_o200k_tokens, extract_ranked_token_slice, extract_token_slice, AstEngine,
    RankedSliceOptions, SliceGraphEdge,
};
use lt_core::Language;
use std::collections::BTreeSet;

#[test]
fn token_slice_includes_target_body_callers_and_exported_deps() {
    let auth_src = r#"
pub struct User {
    pub id: u64,
}

pub fn verify_token(tok: &str) -> bool {
    let trimmed = tok.trim();
    !trimmed.is_empty()
}

pub fn unrelated_big_fn() -> i32 {
    let a = 1;
    let b = 2;
    let c = 3;
    a + b + c
}
"#;

    let api_src = r#"
pub fn login_endpoint() -> bool {
    verify_token("abc")
}
"#;

    let engine = AstEngine::new();
    let corpus = [("src/auth.rs", auth_src), ("src/api.rs", api_src)];
    let slice = extract_token_slice(
        &engine,
        "src/auth.rs",
        auth_src,
        "verify_token",
        Language::Rust,
        &corpus,
    )
    .unwrap()
    .expect("expected verify_token slice");

    assert_eq!(slice.target_symbol.name, "verify_token");
    assert!(slice.body.contains("let trimmed = tok.trim();"));
    assert!(!slice.body.contains("unrelated_big_fn"));
    assert_eq!(slice.caller_signatures, vec!["src/api.rs::login_endpoint"]);
    assert!(slice
        .dependency_signatures
        .iter()
        .any(|s| s.contains("unrelated_big_fn")));
}

#[test]
fn workspace_biased_pagerank_prioritizes_active_workspace_callers_and_deps() {
    let auth_src = r#"
pub fn verify_token(tok: &str) -> bool {
    !tok.trim().is_empty()
}
"#;
    let alpha_src = r#"
pub fn alpha_login() -> bool {
    verify_token("alpha")
}
"#;
    let zeta_src = r#"
pub fn zeta_login() -> bool {
    verify_token("zeta")
}
"#;

    let engine = AstEngine::new();
    let mut symbols = Vec::new();
    symbols.extend(
        engine
            .extract_symbols("src/auth.rs", auth_src, Language::Rust)
            .unwrap(),
    );
    symbols.extend(
        engine
            .extract_symbols("src/alpha_api.rs", alpha_src, Language::Rust)
            .unwrap(),
    );
    symbols.extend(
        engine
            .extract_symbols("src/zeta_api.rs", zeta_src, Language::Rust)
            .unwrap(),
    );

    let alpha_id = symbols
        .iter()
        .find(|s| s.name == "alpha_login")
        .unwrap()
        .id
        .clone();
    let zeta_id = symbols
        .iter()
        .find(|s| s.name == "zeta_login")
        .unwrap()
        .id
        .clone();

    let edges = vec![
        SliceGraphEdge {
            caller_id: alpha_id,
            callee_name: "verify_token".to_string(),
        },
        SliceGraphEdge {
            caller_id: zeta_id,
            callee_name: "verify_token".to_string(),
        },
    ];

    // Without workspace bias: alpha_api.rs < zeta_api.rs by deterministic tie-break.
    let neutral = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &symbols,
        &edges,
        &RankedSliceOptions::default(),
    )
    .expect("expected verify_token slice");
    assert_eq!(neutral.caller_signatures.len(), 2);
    assert!(neutral.caller_signatures[0].contains("src/alpha_api.rs::alpha_login"));
    assert!(neutral.caller_signatures[1].contains("src/zeta_api.rs::zeta_login"));

    // With AgentWorkspace touching src/zeta_api.rs: zeta_login ranks first.
    let mut ws_files = BTreeSet::new();
    ws_files.insert("src/zeta_api.rs".to_string());
    let biased = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &symbols,
        &edges,
        &RankedSliceOptions {
            workspace_files: ws_files,
            ..RankedSliceOptions::default()
        },
    )
    .expect("expected biased verify_token slice");
    assert_eq!(biased.caller_signatures.len(), 2);
    assert!(biased.caller_signatures[0].contains("src/zeta_api.rs::zeta_login"));
    assert!(biased.caller_signatures[1].contains("src/alpha_api.rs::alpha_login"));
}

#[test]
fn ranked_slice_is_strictly_deterministic_across_input_permutations() {
    let auth_src = r#"
pub fn verify_token(tok: &str) -> bool {
    check_a(tok) && check_b(tok)
}
"#;
    let a_src = r#"
pub fn check_a(tok: &str) -> bool { !tok.is_empty() }
pub fn caller_two() -> bool { verify_token("2") }
pub fn caller_one() -> bool { verify_token("1") }
"#;
    let b_src = r#"
pub fn check_b(tok: &str) -> bool { tok.len() > 2 }
"#;

    let engine = AstEngine::new();
    let mut symbols = Vec::new();
    symbols.extend(
        engine
            .extract_symbols("src/auth.rs", auth_src, Language::Rust)
            .unwrap(),
    );
    symbols.extend(
        engine
            .extract_symbols("src/a.rs", a_src, Language::Rust)
            .unwrap(),
    );
    symbols.extend(
        engine
            .extract_symbols("src/b.rs", b_src, Language::Rust)
            .unwrap(),
    );

    let id_of = |name: &str| {
        symbols
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .id
            .clone()
    };
    let edges = vec![
        SliceGraphEdge {
            caller_id: id_of("verify_token"),
            callee_name: "check_a".to_string(),
        },
        SliceGraphEdge {
            caller_id: id_of("verify_token"),
            callee_name: "check_b".to_string(),
        },
        SliceGraphEdge {
            caller_id: id_of("caller_one"),
            callee_name: "verify_token".to_string(),
        },
        SliceGraphEdge {
            caller_id: id_of("caller_two"),
            callee_name: "verify_token".to_string(),
        },
    ];

    let mut rev_symbols = symbols.clone();
    rev_symbols.reverse();
    let mut rev_edges = edges.clone();
    rev_edges.reverse();

    let opts = RankedSliceOptions::default();
    let first = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &symbols,
        &edges,
        &opts,
    )
    .unwrap();
    let second = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &rev_symbols,
        &rev_edges,
        &opts,
    )
    .unwrap();

    assert_eq!(first.caller_signatures, second.caller_signatures);
    assert_eq!(first.dependency_signatures, second.dependency_signatures);
    // Tie-break within same file uses symbol name (caller_one before caller_two).
    assert!(first.caller_signatures[0].contains("caller_one"));
    assert!(first.caller_signatures[1].contains("caller_two"));
}

#[test]
fn ranked_slice_enforces_o200k_token_budget_without_truncating_mid_signature() {
    let auth_src = r#"
pub fn verify_token(tok: &str) -> bool {
    !tok.trim().is_empty()
}
"#;
    let caller_a_src = r#"
pub fn alpha_caller_with_long_signature_name(token_value: &str, request_id: u64) -> bool {
    verify_token(token_value) && request_id > 0
}
"#;
    let caller_b_src = r#"
pub fn beta_caller_with_long_signature_name(token_value: &str, tenant_id: u64) -> bool {
    verify_token(token_value) && tenant_id > 0
}
"#;

    let engine = AstEngine::new();
    let mut symbols = Vec::new();
    symbols.extend(
        engine
            .extract_symbols("src/auth.rs", auth_src, Language::Rust)
            .unwrap(),
    );
    symbols.extend(
        engine
            .extract_symbols("src/a.rs", caller_a_src, Language::Rust)
            .unwrap(),
    );
    symbols.extend(
        engine
            .extract_symbols("src/b.rs", caller_b_src, Language::Rust)
            .unwrap(),
    );

    let edges = vec![
        SliceGraphEdge {
            caller_id: symbols
                .iter()
                .find(|s| s.name == "alpha_caller_with_long_signature_name")
                .unwrap()
                .id
                .clone(),
            callee_name: "verify_token".to_string(),
        },
        SliceGraphEdge {
            caller_id: symbols
                .iter()
                .find(|s| s.name == "beta_caller_with_long_signature_name")
                .unwrap()
                .id
                .clone(),
            callee_name: "verify_token".to_string(),
        },
    ];

    let full = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &symbols,
        &edges,
        &RankedSliceOptions::default(),
    )
    .unwrap();
    assert_eq!(full.caller_signatures.len(), 2);

    let body_tokens = count_o200k_tokens(&full.body);
    let first_sig_tokens = count_o200k_tokens(&full.caller_signatures[0]);
    let second_sig_tokens = count_o200k_tokens(&full.caller_signatures[1]);
    // Budget fits body + first signature, but NOT both signatures.
    let budget = body_tokens + first_sig_tokens + (second_sig_tokens / 2);

    let budgeted = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &symbols,
        &edges,
        &RankedSliceOptions {
            token_budget: Some(budget),
            ..RankedSliceOptions::default()
        },
    )
    .unwrap();

    assert_eq!(budgeted.caller_signatures.len(), 1);
    assert_eq!(budgeted.caller_signatures[0], full.caller_signatures[0]);
    let total_tokens = count_o200k_tokens(&budgeted.body)
        + budgeted
            .caller_signatures
            .iter()
            .map(|s| count_o200k_tokens(s))
            .sum::<usize>()
        + budgeted
            .dependency_signatures
            .iter()
            .map(|s| count_o200k_tokens(s))
            .sum::<usize>();
    assert!(total_tokens <= budget);

    // Budget smaller than body drops all extra signatures without panicking.
    let tiny = extract_ranked_token_slice(
        auth_src,
        "src/auth.rs",
        "verify_token",
        &symbols,
        &edges,
        &RankedSliceOptions {
            token_budget: Some(1),
            ..RankedSliceOptions::default()
        },
    )
    .unwrap();
    assert!(tiny.caller_signatures.is_empty());
    assert!(tiny.dependency_signatures.is_empty());
}
