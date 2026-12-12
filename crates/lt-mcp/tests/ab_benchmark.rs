use lt_mcp::telemetry::count_bpe_tokens;
use lt_mcp::{JsonRpcRequest, McpServer};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

struct AbTask {
    name: &'static str,
    files: &'static [&'static str],
    skeleton_file: &'static str,
    slice_file: &'static str,
    slice_symbol: &'static str,
    required_snippets: &'static [&'static str],
}

fn repo_root() -> PathBuf {
    // crates/lt-mcp -> repo root
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn call_tool(server: &McpServer, id: u64, name: &str, args: serde_json::Value) -> String {
    let resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(id)),
            method: "tools/call".to_string(),
            params: Some(json!({ "name": name, "arguments": args })),
        })
        .expect("mcp response");
    let res = resp.result.expect("mcp result");
    res["content"][0]["text"]
        .as_str()
        .expect("text content")
        .to_string()
}

#[test]
fn ab_token_benchmark_real_repo() {
    let root = repo_root();
    let server = McpServer::with_root(&root);

    // Measure actual tools/list JSON schema overhead (paid once per turn, prefix-cached)
    let list_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/list".to_string(),
            params: None,
        })
        .unwrap();
    let tools_list_json = serde_json::to_string(&list_resp.result.unwrap()).unwrap();
    let tools_overhead = count_bpe_tokens(&tools_list_json);

    let tasks = [
        AbTask {
            name: "Inspect snapshot CAS retry in lt-store",
            files: &["crates/lt-store/src/workspace.rs"],
            skeleton_file: "crates/lt-store/src/workspace.rs",
            slice_file: "crates/lt-store/src/workspace.rs",
            slice_symbol: "record_snapshot",
            required_snippets: &["pub fn record_snapshot", "record_snapshot_if_match"],
        },
        AbTask {
            name: "Inspect 3-way merge in lt-store/rebase.rs",
            files: &["crates/lt-store/src/rebase.rs"],
            skeleton_file: "crates/lt-store/src/rebase.rs",
            slice_file: "crates/lt-store/src/rebase.rs",
            slice_symbol: "three_way_merge_trees",
            required_snippets: &["pub fn three_way_merge_trees", "semantic_merge_file"],
        },
        AbTask {
            name: "Inspect verify_workspace in lt-sandbox",
            files: &["crates/lt-sandbox/src/lib.rs"],
            skeleton_file: "crates/lt-sandbox/src/lib.rs",
            slice_file: "crates/lt-sandbox/src/lib.rs",
            slice_symbol: "verify_workspace",
            required_snippets: &["pub fn verify_workspace", "teardown"],
        },
        AbTask {
            name: "Inspect extract_token_slice in lt-ast",
            files: &["crates/lt-ast/src/slice.rs"],
            skeleton_file: "crates/lt-ast/src/slice.rs",
            slice_file: "crates/lt-ast/src/slice.rs",
            slice_symbol: "extract_token_slice",
            required_snippets: &["pub fn extract_token_slice"],
        },
        AbTask {
            name: "Inspect TUI draw_workspaces in lt-cli",
            files: &["crates/lt-cli/src/tui.rs"],
            skeleton_file: "crates/lt-cli/src/tui.rs",
            slice_file: "crates/lt-cli/src/tui.rs",
            slice_symbol: "draw_workspaces",
            required_snippets: &["fn draw_workspaces"],
        },
        AbTask {
            name: "Inspect struct definitions in lt-core (worst-case control)",
            files: &["crates/lt-core/src/lib.rs"],
            skeleton_file: "crates/lt-core/src/lib.rs",
            slice_file: "crates/lt-core/src/lib.rs",
            slice_symbol: "is_valid",
            required_snippets: &["pub fn is_valid"],
        },
    ];

    let mut total_raw = 0usize;
    let mut total_lt_first = 0usize;
    let mut total_lt_repeat = 0usize;
    let mut id = 10u64;

    println!("\n=== A/B End-to-End Context Benchmark (tiktoken o200k_base) ===");
    println!("tools/list schema overhead: {tools_overhead} tokens (prefix-cacheable)\n");
    println!(
        "| Task | Raw File | lt (skel+slice) | lt (+tools/list) | Repeat Stub | Accuracy |"
    );
    println!("|---|---:|---:|---:|---:|---|");

    for task in tasks {
        let mut raw_tokens = 0usize;
        for f in task.files {
            let src = fs::read_to_string(root.join(f)).unwrap();
            raw_tokens += count_bpe_tokens(&src);
        }

        id += 1;
        let skel = call_tool(
            &server,
            id,
            "lt_get_symbol_skeleton",
            json!({ "file_path": task.skeleton_file }),
        );
        id += 1;
        let slice = call_tool(
            &server,
            id,
            "lt_get_token_slice",
            json!({ "file_path": task.slice_file, "symbol_name": task.slice_symbol }),
        );

        let combined = format!("{skel}\n{slice}");
        let all_found = task.required_snippets.iter().all(|s| combined.contains(s));
        assert!(
            all_found,
            "Task '{}' missing required snippet(s) in MCP output",
            task.name
        );

        let lt_context = count_bpe_tokens(&skel) + count_bpe_tokens(&slice);
        let lt_with_tools = lt_context + tools_overhead;

        // Repeat unchanged turn (measures reversible KV prefix stubs)
        id += 1;
        let skel_repeat = call_tool(
            &server,
            id,
            "lt_get_symbol_skeleton",
            json!({ "file_path": task.skeleton_file }),
        );
        id += 1;
        let slice_repeat = call_tool(
            &server,
            id,
            "lt_get_token_slice",
            json!({ "file_path": task.slice_file, "symbol_name": task.slice_symbol }),
        );
        let repeat_tokens = count_bpe_tokens(&skel_repeat) + count_bpe_tokens(&slice_repeat);
        assert!(skel_repeat.contains("[lt:cached hash="));
        assert!(slice_repeat.contains("[lt:cached hash="));

        let delta_pct = 100.0 * (raw_tokens as f64 - lt_with_tools as f64) / raw_tokens as f64;
        let repeat_pct = 100.0 * (raw_tokens as f64 - repeat_tokens as f64) / raw_tokens as f64;

        println!(
            "| {} | {} | {} | {} ({:+.1}%) | {} ({:+.1}%) | PASS |",
            task.name, raw_tokens, lt_context, lt_with_tools, -delta_pct, repeat_tokens, -repeat_pct
        );

        total_raw += raw_tokens;
        total_lt_first += lt_with_tools;
        total_lt_repeat += repeat_tokens;
    }

    let net_pct = 100.0 * (total_raw as f64 - total_lt_first as f64) / total_raw as f64;
    let rep_pct = 100.0 * (total_raw as f64 - total_lt_repeat as f64) / total_raw as f64;
    println!(
        "| **Total** | **{}** | — | **{} ({:+.1}%)** | **{} ({:+.1}%)** | **6/6** |\n",
        total_raw, total_lt_first, -net_pct, total_lt_repeat, -rep_pct
    );
}
