use lt_core::Language;
use lt_store::WorkspaceStore;
use std::fs;
use tempfile::TempDir;

#[test]
fn snapshot_directory_incrementally_indexes_only_changed_files() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path();
    fs::create_dir_all(repo.join("src")).unwrap();

    fs::write(
        repo.join("src/alpha.rs"),
        "pub fn alpha_one() -> i32 {\n    42\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/beta.ts"),
        "export function betaTwo(x: number): number {\n  return x + 1;\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/gamma.py"),
        "def gamma_three(name):\n    return f'hi {name}'\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/delta.go"),
        "package main\n\nfunc DeltaFour() int {\n\treturn 7\n}\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let stats1 = store.index_stats().unwrap();
    assert_eq!(stats1.files_count, 4);
    assert_eq!(stats1.symbols_count, 4);
    assert_eq!(stats1.last_update.reindexed_files, 4);
    assert_eq!(stats1.last_update.skipped_files, 0);
    assert_eq!(stats1.last_update.removed_files, 0);

    let alpha_syms = store.get_file_symbols("src/alpha.rs").unwrap();
    assert_eq!(alpha_syms.len(), 1);
    assert_eq!(alpha_syms[0].symbol.name, "alpha_one");
    assert_eq!(alpha_syms[0].language, Language::Rust);
    assert_eq!(alpha_syms[0].start_line, 1);
    assert_eq!(alpha_syms[0].end_line, 3);
    assert_eq!(alpha_syms[0].symbol.start_byte, 0);

    let delta_syms = store.get_file_symbols("src/delta.go").unwrap();
    assert_eq!(delta_syms.len(), 1);
    assert_eq!(delta_syms[0].symbol.name, "DeltaFour");
    assert_eq!(delta_syms[0].language, Language::Go);
    assert_eq!(delta_syms[0].start_line, 3);
    assert_eq!(delta_syms[0].end_line, 5);

    // Second snapshot with no changes: 0 files reindexed, all 4 skipped.
    store.snapshot_directory(repo).unwrap();
    let stats2 = store.index_stats().unwrap();
    assert_eq!(stats2.last_update.reindexed_files, 0);
    assert_eq!(stats2.last_update.skipped_files, 4);
    assert_eq!(stats2.last_update.removed_files, 0);

    // Edit only src/alpha.rs; only 1 file should be re-parsed/re-indexed.
    fs::write(
        repo.join("src/alpha.rs"),
        "pub fn alpha_one() -> i32 {\n    99\n}\n\npub fn alpha_two() -> i32 {\n    100\n}\n",
    )
    .unwrap();
    store.snapshot_directory(repo).unwrap();

    let stats3 = store.index_stats().unwrap();
    assert_eq!(stats3.files_count, 4);
    assert_eq!(stats3.symbols_count, 5);
    assert_eq!(stats3.last_update.reindexed_files, 1);
    assert_eq!(stats3.last_update.skipped_files, 3);
    assert_eq!(stats3.last_update.removed_files, 0);

    let alpha_syms_after = store.get_file_symbols("src/alpha.rs").unwrap();
    assert_eq!(alpha_syms_after.len(), 2);
    assert_eq!(alpha_syms_after[1].symbol.name, "alpha_two");
    assert_eq!(alpha_syms_after[1].start_line, 5);
    assert_eq!(alpha_syms_after[1].end_line, 7);
}

#[test]
fn index_removes_deleted_and_updates_renamed_files() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path();
    fs::create_dir_all(repo.join("src")).unwrap();

    fs::write(
        repo.join("src/old_mod.rs"),
        "pub fn legacy_handler() -> bool {\n    true\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/keep.py"),
        "def stay_here():\n    return 1\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();
    assert_eq!(store.find_symbols_by_name("legacy_handler").unwrap().len(), 1);

    // Rename src/old_mod.rs -> src/new_mod.rs, and delete src/keep.py.
    fs::rename(repo.join("src/old_mod.rs"), repo.join("src/new_mod.rs")).unwrap();
    fs::remove_file(repo.join("src/keep.py")).unwrap();

    store.snapshot_directory(repo).unwrap();
    let stats = store.index_stats().unwrap();
    assert_eq!(stats.files_count, 1);
    assert_eq!(stats.symbols_count, 1);
    assert_eq!(stats.last_update.removed_files, 2);
    assert_eq!(stats.last_update.reindexed_files, 1);

    assert!(store.get_file_symbols("src/old_mod.rs").unwrap().is_empty());
    assert!(store.get_file_symbols("src/keep.py").unwrap().is_empty());
    assert!(store.find_symbols_by_name("stay_here").unwrap().is_empty());

    let renamed = store.find_symbols_by_name("legacy_handler").unwrap();
    assert_eq!(renamed.len(), 1);
    assert_eq!(renamed[0].symbol.file_path, "src/new_mod.rs");
}

#[test]
fn bm25_lexical_search_queries_persisted_index_across_core_languages_without_reparsing() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path();
    fs::create_dir_all(repo.join("src")).unwrap();

    fs::write(
        repo.join("src/auth.ts"),
        "export function authenticateSessionToken(token: string): boolean {\n  return token.startsWith('Bearer ');\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/client.js"),
        "export function dispatchHttpRequest(url) {\n  return fetch(url);\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/billing.py"),
        "def calculate_invoice_total(items):\n    return sum(item.price for item in items)\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/router.go"),
        "package main\n\nfunc RegisterHealthRoute() string {\n\treturn \"/healthz\"\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/storage.rs"),
        "pub fn compact_wal_segments(dir: &str) -> usize {\n    dir.len()\n}\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    // Delete all source files on disk and reopen a fresh WorkspaceStore handle
    // to prove queries read strictly from .lt/symbol_index.json without re-parsing.
    fs::remove_dir_all(repo.join("src")).unwrap();
    let reopened = WorkspaceStore::open(repo.join(".lt")).unwrap();

    // CamelCase split query in TypeScript
    let ts_hits = reopened.search_symbols("authenticate session", 5).unwrap();
    assert!(!ts_hits.is_empty());
    assert_eq!(ts_hits[0].entry.symbol.name, "authenticateSessionToken");
    assert_eq!(ts_hits[0].entry.symbol.file_path, "src/auth.ts");
    assert_eq!(ts_hits[0].entry.language, Language::TypeScript);
    assert_eq!(ts_hits[0].entry.start_line, 1);
    assert_eq!(ts_hits[0].entry.end_line, 3);
    assert!(ts_hits[0].score > 0.0);

    // JavaScript keyword query
    let js_hits = reopened.search_symbols("dispatchHttpRequest", 5).unwrap();
    assert_eq!(js_hits[0].entry.symbol.name, "dispatchHttpRequest");
    assert_eq!(js_hits[0].entry.language, Language::JavaScript);

    // Python snake_case query
    let py_hits = reopened.search_symbols("invoice total", 5).unwrap();
    assert_eq!(py_hits[0].entry.symbol.name, "calculate_invoice_total");
    assert_eq!(py_hits[0].entry.language, Language::Python);

    // Go query
    let go_hits = reopened.search_symbols("healthz route", 5).unwrap();
    assert_eq!(go_hits[0].entry.symbol.name, "RegisterHealthRoute");
    assert_eq!(go_hits[0].entry.language, Language::Go);
    assert_eq!(go_hits[0].entry.start_line, 3);
    assert_eq!(go_hits[0].entry.end_line, 5);

    // Rust query
    let rs_hits = reopened.search_symbols("compact wal", 5).unwrap();
    assert_eq!(rs_hits[0].entry.symbol.name, "compact_wal_segments");
    assert_eq!(rs_hits[0].entry.language, Language::Rust);
}

#[test]
fn call_and_reference_edges_persist_and_update_incrementally() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path();
    fs::create_dir_all(repo.join("src")).unwrap();

    fs::write(
        repo.join("src/callee.rs"),
        "pub fn validate_token(t: &str) -> bool {\n    !t.is_empty()\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/caller.rs"),
        "use crate::callee::validate_token;\n\npub fn handle_login(t: &str) -> bool {\n    validate_token(t)\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/worker.py"),
        "def run_job(token):\n    return validate_token(token)\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let callers = store.find_callers("validate_token").unwrap();
    let caller_names: Vec<&str> = callers.iter().map(|e| e.caller_name.as_str()).collect();
    assert!(caller_names.contains(&"handle_login"));
    assert!(caller_names.contains(&"run_job"));

    let login_sym = store.find_symbols_by_name("handle_login").unwrap();
    assert_eq!(login_sym.len(), 1);
    let callees = store.find_callees(&login_sym[0].symbol.id).unwrap();
    assert!(callees.iter().any(|e| e.callee_name == "validate_token"));

    // Edit src/caller.rs so handle_login no longer calls validate_token.
    fs::write(
        repo.join("src/caller.rs"),
        "pub fn handle_login(_t: &str) -> bool {\n    true\n}\n",
    )
    .unwrap();
    store.snapshot_directory(repo).unwrap();

    let callers_after = store.find_callers("validate_token").unwrap();
    let caller_names_after: Vec<&str> = callers_after.iter().map(|e| e.caller_name.as_str()).collect();
    assert!(!caller_names_after.contains(&"handle_login"));
    assert!(caller_names_after.contains(&"run_job"));
}

#[test]
fn symbol_index_persists_in_binary_format_and_serves_queries_from_memory() {
    let temp = TempDir::new().unwrap();
    let repo = temp.path();
    fs::create_dir_all(repo.join("src")).unwrap();

    fs::write(
        repo.join("src/auth.rs"),
        "pub fn verify_sig(s: &str) -> bool {\n    !s.is_empty()\n}\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/api.rs"),
        "use crate::auth::verify_sig;\n\npub fn handle_req(s: &str) -> bool {\n    verify_sig(s)\n}\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let bin_path = repo.join(".lt/symbol_index.bin");
    assert!(bin_path.exists(), "symbol_index.bin must be created");

    // Reopen a fresh handle so cached_index starts empty and loads from disk once.
    let reopened = WorkspaceStore::open(repo.join(".lt")).unwrap();
    assert_eq!(reopened.index_stats().unwrap().symbols_count, 2);

    // Delete symbol_index.bin on disk to prove subsequent queries hit in-memory cached_index.
    fs::remove_file(&bin_path).unwrap();

    assert_eq!(reopened.index_stats().unwrap().files_count, 2);
    assert_eq!(reopened.get_file_symbols("src/auth.rs").unwrap().len(), 1);
    let handle_syms = reopened.find_symbols_by_name("handle_req").unwrap();
    assert_eq!(handle_syms.len(), 1);
    assert!(!reopened.search_symbols("verify sig", 5).unwrap().is_empty());
    assert!(reopened
        .find_callers("verify_sig")
        .unwrap()
        .iter()
        .any(|e| e.caller_name == "handle_req"));
    assert!(reopened
        .find_callees(&handle_syms[0].symbol.id)
        .unwrap()
        .iter()
        .any(|e| e.callee_name == "verify_sig"));

    // Incremental edit + snapshot must refresh cached_index and rewrite symbol_index.bin.
    fs::write(
        repo.join("src/auth.rs"),
        "pub fn verify_sig(s: &str) -> bool {\n    !s.is_empty()\n}\n\npub fn refresh_token() -> bool {\n    true\n}\n",
    )
    .unwrap();
    reopened.snapshot_directory(repo).unwrap();

    assert!(bin_path.exists(), "symbol_index.bin must be rewritten after edit");
    assert_eq!(reopened.index_stats().unwrap().symbols_count, 3);
    assert_eq!(
        reopened.find_symbols_by_name("refresh_token").unwrap().len(),
        1
    );
}
