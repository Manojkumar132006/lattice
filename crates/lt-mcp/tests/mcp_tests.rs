use lt_mcp::{JsonRpcRequest, McpServer};
use lt_store::WorkspaceStore;
use serde_json::json;
use std::fs;
use tempfile::tempdir;

#[test]
fn mcp_initialize_tools_list_and_tools_call_end_to_end() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/lib.rs"),
        r#"
pub fn target_fn(x: i32) -> i32 {
    let a = x + 1;
    let b = a * 2;
    b
}

pub fn big_unrelated() -> i32 {
    let v1 = 10;
    let v2 = 20;
    let v3 = 30;
    v1 + v2 + v3
}
"#,
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.create_workspace(repo, "mcp-agent", None).unwrap();

    let server = McpServer::with_root(repo);

    // 1. initialize
    let init_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "initialize".to_string(),
            params: None,
        })
        .unwrap();
    assert_eq!(init_resp.result.unwrap()["serverInfo"]["name"], "lattice-mcp");

    // 2. tools/list (deterministic order)
    let list_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/list".to_string(),
            params: None,
        })
        .unwrap();
    let tools = list_resp.result.unwrap()["tools"].as_array().unwrap().clone();
    let names: Vec<_> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec![
            "lt_workspace_snapshot",
            "lt_find_symbols",
            "lt_get_symbol_skeleton",
            "lt_get_token_slice",
            "lt_semantic_diff",
            "lt_workspace_verify"
        ]
    );

    // 3. tools/call -> lt_get_symbol_skeleton
    let skel_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(3)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_symbol_skeleton",
                "arguments": { "file_path": "src/lib.rs" }
            })),
        })
        .unwrap();
    let skel_text = skel_resp.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(skel_text.contains("pub fn target_fn(x: i32) -> i32 { /* ... */ }"));
    assert!(!skel_text.contains("let v1 = 10;"));

    // 4. tools/call -> lt_get_token_slice
    let slice_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(4)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": { "file_path": "src/lib.rs", "symbol_name": "target_fn" }
            })),
        })
        .unwrap();
    let slice_text = slice_resp.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(slice_text.contains("let b = a * 2;"));
    assert!(!slice_text.contains("let v1 = 10;"));

    // 5. tools/call -> lt_workspace_snapshot
    fs::write(repo.join("src/lib.rs"), b"pub fn target_fn(x: i32) -> i32 { x + 2 }\n").unwrap();
    let snap_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(5)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_workspace_snapshot",
                "arguments": { "workspace_id": "mcp-agent", "message": "updated" }
            })),
        })
        .unwrap();
    let snap_text = snap_resp.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(snap_text.contains("Snapshot recorded for workspace 'mcp-agent'"));

    // 6. Reversible stub on repeat unchanged skeleton call + refresh=true re-emits full body
    let skel_updated = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(6)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_symbol_skeleton",
                "arguments": { "file_path": "src/lib.rs" }
            })),
        })
        .unwrap();
    let skel_updated_text = skel_updated.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(skel_updated_text.contains("pub fn target_fn"));

    let skel_stub = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(7)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_symbol_skeleton",
                "arguments": { "file_path": "src/lib.rs" }
            })),
        })
        .unwrap();
    let skel_stub_text = skel_stub.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(skel_stub_text.contains("[lt:cached hash="));

    let skel_refresh = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(8)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_symbol_skeleton",
                "arguments": { "file_path": "src/lib.rs", "refresh": true }
            })),
        })
        .unwrap();
    let skel_refresh_text = skel_refresh.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(skel_refresh_text.contains("pub fn target_fn"));

    // 7. tools/call -> lt_workspace_verify
    let verify_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(9)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_workspace_verify",
                "arguments": { "workspace_id": "mcp-agent", "command": "grep -q target_fn src/lib.rs" }
            })),
        })
        .unwrap();
    let verify_text = verify_resp.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(verify_text.contains("PromotionGate PASSED"));

    // Telemetry log should have recorded 7 events in .lt/metrics.jsonl
    let metrics_raw = fs::read_to_string(repo.join(".lt/metrics.jsonl")).unwrap();
    assert_eq!(metrics_raw.lines().count(), 7);
}

#[test]
fn mcp_find_symbols_returns_ranked_matches_with_call_graph_and_metrics() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/auth.rs"),
        r#"
pub fn verify_token(token: &str) -> bool {
    decode_jwt(token)
}

fn decode_jwt(token: &str) -> bool {
    !token.is_empty()
}
"#,
    )
    .unwrap();
    fs::write(
        repo.join("src/api.rs"),
        r#"
use crate::auth::verify_token;

pub fn handle_login(token: &str) -> bool {
    verify_token(token)
}
"#,
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let server = McpServer::with_root(repo);
    let resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(10)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "verify_token" }
            })),
        })
        .unwrap();

    let result = resp.result.unwrap();
    assert!(result.get("isError").is_none());
    let text = result["content"][0]["text"].as_str().unwrap();

    // Should include symbol name, kind, file path, exact 1-based line span, signature, and caller/callee graph
    assert!(text.contains("verify_token"), "output: {text}");
    assert!(text.contains("src/auth.rs:2-4"), "output: {text}");
    assert!(text.contains("callers (1): src/api.rs::handle_login"), "output: {text}");
    assert!(text.contains("callees (2): decode_jwt, token"), "output: {text}");

    // Should record a MetricEvent for lt_find_symbols
    let metrics_raw = fs::read_to_string(repo.join(".lt/metrics.jsonl")).unwrap();
    let last_line: serde_json::Value =
        serde_json::from_str(metrics_raw.lines().last().unwrap()).unwrap();
    assert_eq!(last_line["tool"], "lt_find_symbols");
    assert_eq!(last_line["target"], "verify_token");
}

#[test]
fn mcp_find_symbols_paginates_bounds_tokens_and_handles_empty_matches() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    fs::create_dir_all(repo.join("src")).unwrap();
    let mut src = String::new();
    for i in 1..=6 {
        src.push_str(&format!(
            "pub fn process_item_{i}(val: i32) -> i32 {{ val + {i} }}\n"
        ));
    }
    fs::write(repo.join("src/items.rs"), src).unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();
    let server = McpServer::with_root(repo);

    // 1. Page 1 (limit=2, offset=0)
    let page1 = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "process_item", "limit": 2, "offset": 0 }
            })),
        })
        .unwrap();
    let page1_text = page1.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(page1_text.contains("showing 1..2 of 6"), "page1: {page1_text}");
    assert!(page1_text.contains("pass offset=2"), "page1: {page1_text}");

    // 2. Page 2 (limit=2, offset=2)
    let page2 = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "process_item", "limit": 2, "offset": 2 }
            })),
        })
        .unwrap();
    let page2_text = page2.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(page2_text.contains("showing 3..4 of 6"), "page2: {page2_text}");
    assert!(page2_text.contains("pass offset=4"), "page2: {page2_text}");

    // 3. Token budget truncation (max_tokens=100)
    let bounded = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(3)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "process_item", "limit": 10, "max_tokens": 100 }
            })),
        })
        .unwrap();
    let bounded_text = bounded.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        bounded_text.contains("Token budget (100 tokens) reached"),
        "bounded: {bounded_text}"
    );

    // 4. Empty match returns actionable hint
    let empty = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(4)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "nonexistent_xyz_symbol" }
            })),
        })
        .unwrap();
    let empty_text = empty.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        empty_text.contains("No symbols matched query 'nonexistent_xyz_symbol'"),
        "empty: {empty_text}"
    );
}

#[test]
fn mcp_get_token_slice_resolves_without_file_path_or_returns_hints() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/a.rs"),
        r#"
pub fn unique_helper(n: i32) -> i32 {
    n * 42
}

pub fn duplicate_fn() -> i32 {
    1
}
"#,
    )
    .unwrap();
    fs::write(
        repo.join("src/b.rs"),
        r#"
pub fn duplicate_fn() -> i32 {
    2
}
"#,
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();
    let server = McpServer::with_root(repo);

    // 1. tools/list schema should only require symbol_name for lt_get_token_slice
    let list_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/list".to_string(),
            params: None,
        })
        .unwrap();
    let tools = list_resp.result.unwrap()["tools"].as_array().unwrap().clone();
    let slice_tool = tools
        .iter()
        .find(|t| t["name"] == "lt_get_token_slice")
        .unwrap();
    assert_eq!(slice_tool["inputSchema"]["required"], json!(["symbol_name"]));

    // 2. Unique symbol resolves cleanly without file_path
    let unique_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": { "symbol_name": "unique_helper" }
            })),
        })
        .unwrap();
    let unique_res = unique_resp.result.unwrap();
    assert!(unique_res.get("isError").is_none(), "res: {unique_res}");
    let unique_text = unique_res["content"][0]["text"].as_str().unwrap();
    assert!(unique_text.contains("src/a.rs::unique_helper"), "text: {unique_text}");
    assert!(unique_text.contains("n * 42"), "text: {unique_text}");

    // 3. Ambiguous symbol returns actionable hint with candidate paths and lt_find_symbols
    let ambig_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(3)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": { "symbol_name": "duplicate_fn" }
            })),
        })
        .unwrap();
    let ambig_res = ambig_resp.result.unwrap();
    assert_eq!(ambig_res["isError"], json!(true));
    let ambig_text = ambig_res["content"][0]["text"].as_str().unwrap();
    assert!(ambig_text.contains("src/a.rs"), "ambig: {ambig_text}");
    assert!(ambig_text.contains("src/b.rs"), "ambig: {ambig_text}");
    assert!(ambig_text.contains("lt_find_symbols"), "ambig: {ambig_text}");

    // 4. Missing symbol returns actionable hint pointing to lt_find_symbols
    let missing_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(4)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": { "symbol_name": "no_such_symbol" }
            })),
        })
        .unwrap();
    let missing_res = missing_resp.result.unwrap();
    assert_eq!(missing_res["isError"], json!(true));
    let missing_text = missing_res["content"][0]["text"].as_str().unwrap();
    assert!(missing_text.contains("lt_find_symbols"), "missing: {missing_text}");
}

#[test]
fn mcp_tools_list_has_contrastive_steering_descriptions_and_compact_static_schema() {
    let dir = tempdir().unwrap();
    let server = McpServer::with_root(dir.path());

    let req = || JsonRpcRequest {
        jsonrpc: "2.0".to_string(),
        id: Some(json!(1)),
        method: "tools/list".to_string(),
        params: None,
    };

    let resp1 = server.handle_request(req()).unwrap().result.unwrap();
    let resp2 = server.handle_request(req()).unwrap().result.unwrap();
    assert_eq!(resp1, resp2, "tools/list must be static and deterministic");

    let schema_json = serde_json::to_string(&resp1).unwrap();
    let schema_tokens = lt_ast::count_o200k_tokens(&schema_json);
    assert!(
        schema_tokens < 1200,
        "tools/list schema should stay compact (<1200 o200k_base tokens), got {schema_tokens}"
    );

    let tools = resp1["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let desc = tool["description"].as_str().unwrap();
        let lower = desc.to_lowercase();
        assert!(
            lower.contains("instead of") || lower.contains("over raw"),
            "tool {name} description must contrastively state when to use it instead of raw read_file/grep: {desc}"
        );
        assert!(
            lower.contains("read_file") || lower.contains("grep") || lower.contains("raw"),
            "tool {name} description must reference read_file/grep/raw reads: {desc}"
        );
    }
}

#[test]
fn mcp_invalid_or_missing_args_return_actionable_next_tool_hints() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/lib.rs"), "pub fn alpha() -> i32 { 1 }\n").unwrap();
    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let server = McpServer::with_root(repo);
    let call = |tool: &str, args: serde_json::Value| {
        let resp = server
            .handle_request(JsonRpcRequest {
                jsonrpc: "2.0".to_string(),
                id: Some(json!(99)),
                method: "tools/call".to_string(),
                params: Some(json!({ "name": tool, "arguments": args })),
            })
            .unwrap();
        let res = resp.result.unwrap();
        assert_eq!(res["isError"], json!(true), "expected error for {tool}: {res}");
        res["content"][0]["text"].as_str().unwrap().to_string()
    };

    let e1 = call("lt_workspace_snapshot", json!({ "workspace_id": "  " }));
    assert!(e1.contains("lt_workspace_snapshot") && e1.contains("workspace_id"), "e1: {e1}");

    let e2 = call("lt_find_symbols", json!({ "query": "" }));
    assert!(e2.contains("lt_find_symbols") && e2.contains("query"), "e2: {e2}");

    let e3 = call("lt_get_symbol_skeleton", json!({}));
    assert!(e3.contains("lt_get_symbol_skeleton") && e3.contains("file_path"), "e3: {e3}");

    let e4 = call("lt_get_symbol_skeleton", json!({ "file_path": "src/missing.rs" }));
    assert!(e4.contains("lt_find_symbols"), "e4: {e4}");

    let e5 = call("lt_get_token_slice", json!({}));
    assert!(e5.contains("lt_get_token_slice") && e5.contains("symbol_name"), "e5: {e5}");

    let e6 = call(
        "lt_get_token_slice",
        json!({ "file_path": "src/missing.rs", "symbol_name": "alpha" }),
    );
    assert!(e6.contains("lt_find_symbols"), "e6: {e6}");

    let e7 = call("lt_semantic_diff", json!({}));
    assert!(
        e7.contains("lt_semantic_diff") && e7.contains("workspace_id"),
        "e7: {e7}"
    );

    let e8 = call("lt_workspace_verify", json!({}));
    assert!(e8.contains("lt_workspace_verify") && e8.contains("workspace_id"), "e8: {e8}");
}

#[test]
fn mcp_get_token_slice_supports_workspace_biased_ranked_budget() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/core.rs"),
        "pub fn core_fn(x: i32) -> i32 { x + 1 }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/active.rs"),
        "use crate::core::core_fn;\npub fn active_caller() -> i32 { core_fn(10) }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/cold.rs"),
        "use crate::core::core_fn;\npub fn cold_caller() -> i32 { core_fn(20) }\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.create_workspace(repo, "dev", None).unwrap();
    // Touch src/active.rs and snapshot so dev workspace has src/active.rs modified
    fs::write(
        repo.join("src/active.rs"),
        "use crate::core::core_fn;\npub fn active_caller() -> i32 { core_fn(99) }\n",
    )
    .unwrap();
    store.record_snapshot(repo, "dev", "edit active").unwrap();

    let server = McpServer::with_root(repo);
    let resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(100)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": {
                    "symbol_name": "core_fn",
                    "workspace_id": "dev",
                    "max_tokens": 500
                }
            })),
        })
        .unwrap();
    let res = resp.result.unwrap();
    assert!(res.get("isError").is_none(), "res: {res}");
    let text = res["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("core_fn"), "text: {text}");
    assert!(text.contains("active_caller"), "text: {text}");
}

#[test]
fn mcp_telemetry_records_kv_prefix_cache_fields_and_deserializes_legacy_lines() {
    let legacy_json = r#"{"tool":"lt_get_symbol_skeleton","target":"src/lib.rs","raw_tokens":500,"served_tokens":50,"saved_tokens":450,"latency_ms":2}"#;
    let legacy_ev: lt_mcp::telemetry::MetricEvent = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(legacy_ev.tool, "lt_get_symbol_skeleton");
    assert_eq!(legacy_ev.schema_hash, "");
    assert!(!legacy_ev.prefix_stable);
    assert!(!legacy_ev.cache_hit_eligible);

    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/lib.rs"), "pub fn ping() -> i32 { 1 }\n").unwrap();
    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let server = McpServer::with_root(repo);
    server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_symbol_skeleton",
                "arguments": { "file_path": "src/lib.rs" }
            })),
        })
        .unwrap();

    let metrics_raw = fs::read_to_string(repo.join(".lt/metrics.jsonl")).unwrap();
    let last_line = metrics_raw.lines().last().unwrap();
    let ev: lt_mcp::telemetry::MetricEvent = serde_json::from_str(last_line).unwrap();
    assert!(!ev.schema_hash.is_empty(), "schema_hash must be populated");
    assert!(ev.prefix_stable, "prefix_stable must be true");
    assert!(ev.cache_hit_eligible, "cache_hit_eligible must be true");
}

#[test]
fn mcp_get_token_slice_uses_ranked_index_by_default_and_records_semantic_diff_metrics() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/core.rs"),
        "pub fn core_target(x: i32) -> i32 { x + 1 }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/caller.rs"),
        "use crate::core::core_target;\npub fn cross_file_caller() -> i32 { core_target(7) }\n",
    )
    .unwrap();

    let server = McpServer::with_root(repo);

    // Call lt_get_token_slice WITHOUT workspace_id or max_tokens: should lazily build index
    // and include cross-file callers via extract_ranked_token_slice.
    let slice_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(201)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": {
                    "file_path": "src/core.rs",
                    "symbol_name": "core_target"
                }
            })),
        })
        .unwrap();
    let slice_res = slice_resp.result.unwrap();
    assert!(slice_res.get("isError").is_none(), "res: {slice_res}");
    let slice_text = slice_res["content"][0]["text"].as_str().unwrap();
    assert!(
        slice_text.contains("cross_file_caller"),
        "expected ranked cross-file caller in default slice: {slice_text}"
    );

    // Unindexed file added after initial index build should still work via single-file fallback.
    fs::write(
        repo.join("src/unindexed.rs"),
        "pub fn late_fn(v: i32) -> i32 { v * 2 }\n",
    )
    .unwrap();
    let fallback_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(202)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": {
                    "file_path": "src/unindexed.rs",
                    "symbol_name": "late_fn"
                }
            })),
        })
        .unwrap();
    let fallback_res = fallback_resp.result.unwrap();
    assert!(fallback_res.get("isError").is_none(), "res: {fallback_res}");
    assert!(fallback_res["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("pub fn late_fn"));

    // Empty lt_find_symbols should record cache_hit_eligible = false
    server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(203)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "nonexistent_xyz_symbol" }
            })),
        })
        .unwrap();

    // lt_semantic_diff should emit a MetricEvent with cache_hit_eligible = false
    let diff_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(204)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_semantic_diff",
                "arguments": {
                    "old_file": "src/core.rs",
                    "new_file": "src/unindexed.rs"
                }
            })),
        })
        .unwrap();
    assert!(diff_resp.result.unwrap().get("isError").is_none());

    let metrics_raw = fs::read_to_string(repo.join(".lt/metrics.jsonl")).unwrap();
    let events: Vec<lt_mcp::telemetry::MetricEvent> = metrics_raw
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let empty_find = events
        .iter()
        .find(|e| e.tool == "lt_find_symbols")
        .expect("lt_find_symbols metric");
    assert!(!empty_find.cache_hit_eligible);

    let diff_ev = events
        .iter()
        .find(|e| e.tool == "lt_semantic_diff")
        .expect("lt_semantic_diff metric");
    assert!(diff_ev.prefix_stable);
    assert!(!diff_ev.cache_hit_eligible);
}

#[test]
fn mcp_supports_explicit_repo_root_and_ancestor_discovery_from_non_repo_default_root() {
    let unrelated = tempdir().unwrap();
    let repo_dir = tempdir().unwrap();
    let repo = repo_dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    let lib_rs = repo.join("src/lib.rs");
    fs::write(&lib_rs, "pub fn remote_hello() -> i32 { 42 }\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let server = McpServer::with_root(unrelated.path());

    // 1. Explicit `repo_root` resolves against `repo` even though server default root is `unrelated`.
    let find_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(301)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": {
                    "query": "remote_hello",
                    "repo_root": repo.to_string_lossy()
                }
            })),
        })
        .unwrap();
    let find_res = find_resp.result.unwrap();
    assert!(find_res.get("isError").is_none(), "{find_res:?}");
    let find_text = find_res["content"][0]["text"].as_str().unwrap();
    assert!(find_text.contains("remote_hello"), "{find_text}");

    // 2. Absolute `file_path` without `repo_root` walks up to discover `repo/.lt`.
    let skel_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(302)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_symbol_skeleton",
                "arguments": {
                    "file_path": lib_rs.to_string_lossy()
                }
            })),
        })
        .unwrap();
    let skel_res = skel_resp.result.unwrap();
    assert!(skel_res.get("isError").is_none(), "{skel_res:?}");
    let skel_text = skel_res["content"][0]["text"].as_str().unwrap();
    assert!(skel_text.contains("remote_hello"), "{skel_text}");
    assert!(repo.join(".lt/metrics.jsonl").exists());
}

#[test]
fn mcp_requests_roots_list_and_updates_default_root_from_client_response() {
    let unrelated = tempdir().unwrap();
    let repo_dir = tempdir().unwrap();
    let repo = repo_dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/lib.rs"),
        "pub fn roots_discovered_fn() -> i32 { 7 }\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.snapshot_directory(repo).unwrap();

    let server = McpServer::with_root(unrelated.path());

    // 1. Client advertises `capabilities.roots`.
    let init_line = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "capabilities": { "roots": { "listChanged": true } }
        }
    }))
    .unwrap();
    let init_out = server.process_incoming_line(&init_line);
    assert_eq!(init_out.len(), 1);

    // 2. After `notifications/initialized`, server emits `roots/list`.
    let initialized_line = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    }))
    .unwrap();
    let notif_out = server.process_incoming_line(&initialized_line);
    assert_eq!(notif_out.len(), 1);
    assert_eq!(notif_out[0]["method"], "roots/list");
    let req_id = notif_out[0]["id"].clone();

    // 3. Client responds with `file://` URI for `repo`.
    let uri = format!("file://{}", repo.to_string_lossy().replace(' ', "%20"));
    let roots_resp_line = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": req_id,
        "result": {
            "roots": [{ "uri": uri, "name": "test-repo" }]
        }
    }))
    .unwrap();
    let resp_out = server.process_incoming_line(&roots_resp_line);
    assert!(resp_out.is_empty());

    // 4. Subsequent tool call without `repo_root` uses the discovered root.
    let find_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "roots_discovered_fn" }
            })),
        })
        .unwrap();
    let find_res = find_resp.result.unwrap();
    assert!(find_res.get("isError").is_none(), "{find_res:?}");
    let find_text = find_res["content"][0]["text"].as_str().unwrap();
    assert!(find_text.contains("roots_discovered_fn"), "{find_text}");
}

#[test]
fn initialize_responds_under_50ms_and_watcher_picks_up_edits() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(
        repo.join("src/lib.rs"),
        "pub fn initial_symbol() -> i32 { 1 }\n",
    )
    .unwrap();

    let server = McpServer::new();
    let root_uri = format!("file://{}", repo.display());
    let start = std::time::Instant::now();
    let init_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "initialize".to_string(),
            params: Some(json!({ "rootUri": root_uri })),
        })
        .unwrap();
    let elapsed = start.elapsed();
    assert!(init_resp.error.is_none(), "{init_resp:?}");
    assert!(
        elapsed < std::time::Duration::from_millis(50),
        "initialize took {elapsed:?}, expected <50ms"
    );

    // Wait briefly for the background sync + watcher to initialize, then write a new file.
    std::thread::sleep(std::time::Duration::from_millis(250));
    std::fs::write(
        repo.join("src/added.rs"),
        "pub fn watcher_discovered_symbol() -> bool { true }\n",
    )
    .unwrap();

    // Poll up to 2s for the background watcher to index the new file into .lt/context.db.
    let mut found = false;
    for _ in 0..20 {
        let resp = server
            .handle_request(JsonRpcRequest {
                jsonrpc: "2.0".to_string(),
                id: Some(json!(2)),
                method: "tools/call".to_string(),
                params: Some(json!({
                    "name": "lt_find_symbols",
                    "arguments": { "query": "watcher_discovered_symbol" }
                })),
            })
            .unwrap();
        let text = resp.result.unwrap()["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        if text.contains("watcher_discovered_symbol") {
            found = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(found, "background watcher did not index src/added.rs in time");
}
