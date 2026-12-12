use lt_server::{CacheContext, LatticeServer, LocalFsWalStore, PrefixEnvelope, WalObjectStore};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn cache_context_isolates_orgs_and_workspaces() {
    let a1 = CacheContext::new("org-a", "repo-1", "agent-1");
    let a2 = CacheContext::new("org-a", "repo-1", "agent-2");
    let b1 = CacheContext::new("org-b", "repo-1", "agent-1");

    // Same org+repo shares cache_salt, differs across orgs
    assert_eq!(a1.org_repo_cache_salt(), a2.org_repo_cache_salt());
    assert_ne!(a1.org_repo_cache_salt(), b1.org_repo_cache_salt());

    // Distinct workspaces never share prompt_cache_key
    assert_ne!(a1.prompt_cache_key(), a2.prompt_cache_key());
    assert_ne!(a1.prompt_cache_key(), b1.prompt_cache_key());

    let env = PrefixEnvelope::build(&a1, "shared-prefix", "ws-suffix");
    assert_eq!(env.cache_salt, a1.org_repo_cache_salt());
    assert_eq!(env.prompt_cache_key, a1.prompt_cache_key());
}

#[test]
fn local_wal_store_appends_and_reads_stream() {
    let dir = tempdir().unwrap();
    let wal = LocalFsWalStore::new(dir.path().join("wal"));

    let h1 = wal.append_entry("org/repo", b"op-1").unwrap();
    let h2 = wal.append_entry("org/repo", b"op-2").unwrap();
    assert!(h1.is_valid() && h2.is_valid());
    assert_ne!(h1, h2);

    let entries = wal.read_stream("org/repo").unwrap();
    assert_eq!(entries, vec![b"op-1".to_vec(), b"op-2".to_vec()]);
}

#[test]
fn server_routes_health_sse_and_mcp_jsonrpc() {
    let dir = tempdir().unwrap();
    let srv = LatticeServer::new(dir.path());

    let health = srv.handle_http_request("GET", "/health", "");
    assert_eq!(health.status, 200);
    assert!(health.body.contains("lt-server"));

    let sse = srv.handle_http_request("GET", "/mcp/sse", "");
    assert_eq!(sse.status, 200);
    assert_eq!(sse.content_type, "text/event-stream");
    assert!(sse.body.contains("data: /mcp"));

    let rpc = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list"
    })
    .to_string();
    let mcp = srv.handle_http_request("POST", "/mcp", &rpc);
    assert_eq!(mcp.status, 200);
    assert!(mcp.body.contains("lt_workspace_verify"));
}
