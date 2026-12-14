use lt_core::TokenNode;
use lt_store::WorkspaceStore;
use std::collections::BTreeMap;
use std::fs;
use tempfile::tempdir;

fn populate_multi_lang_repo(root: &std::path::Path, file_count: usize) {
    fs::create_dir_all(root.join("src/nested")).unwrap();
    fs::create_dir_all(root.join("web")).unwrap();
    fs::create_dir_all(root.join("py")).unwrap();
    fs::create_dir_all(root.join("empty_dir")).unwrap();
    fs::create_dir_all(root.join("target/debug")).unwrap();
    fs::write(root.join("target/debug/ignored.rs"), b"pub fn ignored() {}\n").unwrap();
    fs::write(root.join("README.md"), b"# Test Repo\n").unwrap();

    for i in 0..file_count {
        let rs_code = format!(
            "pub struct Mod{i} {{ pub val: i32 }}\n\
             pub fn compute_{i}(x: i32) -> i32 {{ helper_{i}(x) + 1 }}\n\
             fn helper_{i}(x: i32) -> i32 {{ x * 2 }}\n"
        );
        if i % 2 == 0 {
            fs::write(root.join(format!("src/mod_{i}.rs")), rs_code).unwrap();
        } else {
            fs::write(root.join(format!("src/nested/mod_{i}.rs")), rs_code).unwrap();
        }

        let ts_code = format!(
            "export class Service{i} {{ run(v: number): number {{ return calc_{i}(v); }} }}\n\
             export function calc_{i}(v: number): number {{ return v + {i}; }}\n"
        );
        fs::write(root.join(format!("web/svc_{i}.ts")), ts_code).unwrap();

        let py_code = format!(
            "def process_{i}(n):\n    return helper_py_{i}(n)\n\ndef helper_py_{i}(n):\n    return n + {i}\n"
        );
        fs::write(root.join(format!("py/task_{i}.py")), py_code).unwrap();
    }
}

#[test]
fn parallel_cold_indexing_matches_sequential_merkle_root_and_index_exactly() {
    let dir_seq = tempdir().unwrap();
    let dir_par = tempdir().unwrap();
    populate_multi_lang_repo(dir_seq.path(), 20);
    populate_multi_lang_repo(dir_par.path(), 20);

    let store_seq = WorkspaceStore::open(dir_seq.path().join(".lt")).unwrap();
    let store_par = WorkspaceStore::open(dir_par.path().join(".lt")).unwrap();

    let root_seq = store_seq
        .snapshot_directory_with_threads(dir_seq.path(), 1)
        .unwrap();
    let root_par = store_par.snapshot_directory(dir_par.path()).unwrap();

    assert_eq!(
        root_seq, root_par,
        "Merkle root hash must be byte-for-byte identical between sequential and parallel cold indexing"
    );

    let stats_seq = store_seq.index_stats().unwrap();
    let stats_par = store_par.index_stats().unwrap();
    assert_eq!(stats_seq.files_count, 60);
    assert_eq!(stats_seq.files_count, stats_par.files_count);
    assert_eq!(stats_seq.symbols_count, stats_par.symbols_count);
    assert_eq!(stats_seq.edges_count, stats_par.edges_count);
    assert_eq!(
        stats_seq.last_update.reindexed_files,
        stats_par.last_update.reindexed_files
    );

    // Verify flattened tree files match identically.
    let flat_seq: BTreeMap<_, _> = store_seq
        .flatten_tree_files(&root_seq)
        .unwrap()
        .into_iter()
        .collect();
    let flat_par: BTreeMap<_, _> = store_par
        .flatten_tree_files(&root_par)
        .unwrap()
        .into_iter()
        .collect();
    assert_eq!(flat_seq, flat_par);

    // Verify empty directory tree node was preserved identically.
    let root_node_seq: TokenNode = store_seq.cas().get_json(&root_seq).unwrap();
    let root_node_par: TokenNode = store_par.cas().get_json(&root_par).unwrap();
    assert_eq!(root_node_seq, root_node_par);

    // Verify symbol, caller, callee, and BM25 queries match.
    for name in ["compute_0", "calc_5", "process_12", "Service3"] {
        let syms_seq = store_seq.find_symbols_by_name(name).unwrap();
        let syms_par = store_par.find_symbols_by_name(name).unwrap();
        assert_eq!(syms_seq.len(), syms_par.len());
        assert_eq!(syms_seq[0].symbol.id, syms_par[0].symbol.id);
        assert_eq!(syms_seq[0].symbol.logic_hash, syms_par[0].symbol.logic_hash);
    }

    let callers_seq = store_seq.find_callers("helper_7").unwrap();
    let callers_par = store_par.find_callers("helper_7").unwrap();
    assert_eq!(callers_seq, callers_par);
    assert!(!callers_par.is_empty());

    let search_seq = store_seq.search_symbols("compute_15", 10).unwrap();
    let search_par = store_par.search_symbols("compute_15", 10).unwrap();
    assert_eq!(search_seq.len(), search_par.len());
    for (a, b) in search_seq.iter().zip(search_par.iter()) {
        assert_eq!(a.entry.symbol.id, b.entry.symbol.id);
        assert_eq!(a.score.to_bits(), b.score.to_bits());
    }
}
