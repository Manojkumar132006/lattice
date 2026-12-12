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
