use lt_ast::{extract_token_slice, AstEngine};
use lt_core::Language;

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
