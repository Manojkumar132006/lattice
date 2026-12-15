use gitpunk::{CacheContext, GitpunkServer, LocalFsWalStore, PrefixEnvelope, WalObjectStore};
use lt_git::GitBridge;
use lt_store::WorkspaceStore;
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;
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
    let srv = GitpunkServer::new(dir.path()).unwrap();

    let health = srv.handle_http_request("GET", "/health", "");
    assert_eq!(health.status, 200);
    assert!(health.body.contains("gitpunk"));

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

fn run_git(cwd: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("git should run");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn ingests_refs_lattice_context_and_post_receive_fallback_for_cross_repo_graph() {
    let dir = tempdir().unwrap();
    let srv = GitpunkServer::new(dir.path().join("gitpunk-data")).unwrap();

    // Repo A: pushed WITH refs/lattice/context
    let repo_a = dir.path().join("auth-service");
    fs::create_dir_all(repo_a.join("src")).unwrap();
    run_git(&repo_a, &["init"]);
    run_git(&repo_a, &["config", "user.email", "dev@example.com"]);
    run_git(&repo_a, &["config", "user.name", "Dev"]);
    fs::write(
        repo_a.join("src/lib.rs"),
        "pub fn verify_jwt(tok: &str) -> bool {\n    tok.starts_with(\"ok_\")\n}\n",
    )
    .unwrap();
    run_git(&repo_a, &["add", "."]);
    run_git(&repo_a, &["commit", "-m", "init auth"]);

    let store_a = WorkspaceStore::open(repo_a.join(".lt")).unwrap();
    store_a.snapshot_directory(&repo_a).unwrap();
    let summary_bytes = store_a.export_context_summary_json().unwrap();
    let blob_oid = GitBridge::write_blob(&repo_a, &summary_bytes).unwrap();
    GitBridge::write_lattice_ref(&repo_a, "context", &blob_oid, "pack context").unwrap();

    let ingest_a = srv.ingest_repo_push("auth-service", &repo_a).unwrap();
    assert_eq!(ingest_a.source, "refs/lattice/context");
    assert_eq!(ingest_a.symbols_count, 1);

    // Repo B: pushed WITHOUT refs/lattice/context (plain git -> post-receive-ast fallback)
    let repo_b = dir.path().join("api-gateway");
    fs::create_dir_all(repo_b.join("src")).unwrap();
    run_git(&repo_b, &["init"]);
    run_git(&repo_b, &["config", "user.email", "dev@example.com"]);
    run_git(&repo_b, &["config", "user.name", "Dev"]);
    fs::write(
        repo_b.join("src/handler.rs"),
        "pub fn handle_login(tok: &str) -> bool {\n    verify_jwt(tok)\n}\n",
    )
    .unwrap();
    run_git(&repo_b, &["add", "."]);
    run_git(&repo_b, &["commit", "-m", "init gateway"]);

    let ingest_b = srv.ingest_repo_push("api-gateway", &repo_b).unwrap();
    assert_eq!(ingest_b.source, "post-receive-ast");
    assert_eq!(ingest_b.symbols_count, 1);

    // Query cross-repo symbols
    let sym_resp = srv.handle_http_request("GET", "/api/v1/symbols?q=verify_jwt", "");
    assert_eq!(sym_resp.status, 200);
    assert!(sym_resp.body.contains("auth-service"), "{}", sym_resp.body);

    // Query cross-repo blast radius: modifying verify_jwt impacts api-gateway::handle_login
    let br_resp = srv.handle_http_request("GET", "/api/v1/blast-radius?symbol=verify_jwt", "");
    assert_eq!(br_resp.status, 200);
    assert!(br_resp.body.contains("api-gateway"), "{}", br_resp.body);
    assert!(br_resp.body.contains("handle_login"), "{}", br_resp.body);

    // Fetch symbol body on demand
    let sym_json: serde_json::Value = serde_json::from_str(&sym_resp.body).unwrap();
    let sym = &sym_json["symbols"][0];
    let body_path = format!(
        "/api/v1/symbol-body?repo_id={}&file_path={}&start_byte={}&end_byte={}",
        sym["repo_id"].as_str().unwrap(),
        sym["file_path"].as_str().unwrap(),
        sym["start_byte"].as_u64().unwrap(),
        sym["end_byte"].as_u64().unwrap(),
    );
    let body_resp = srv.handle_http_request("GET", &body_path, "");
    assert_eq!(body_resp.status, 200);
    assert!(body_resp.body.contains("starts_with"), "{}", body_resp.body);

    // List repos, repo tree, and repo file + Symbol Skeleton
    let repos_resp = srv.handle_http_request("GET", "/api/v1/repos", "");
    assert_eq!(repos_resp.status, 200);
    assert!(repos_resp.body.contains("auth-service"), "{}", repos_resp.body);
    assert!(repos_resp.body.contains("api-gateway"), "{}", repos_resp.body);

    let tree_resp = srv.handle_http_request("GET", "/api/v1/repo/tree?repo_id=auth-service", "");
    assert_eq!(tree_resp.status, 200);
    assert!(tree_resp.body.contains("src/lib.rs"), "{}", tree_resp.body);

    let file_resp = srv.handle_http_request(
        "GET",
        "/api/v1/repo/file?repo_id=auth-service&path=src/lib.rs",
        "",
    );
    assert_eq!(file_resp.status, 200);
    assert!(file_resp.body.contains("verify_jwt"), "{}", file_resp.body);
    assert!(file_resp.body.contains("skeleton"), "{}", file_resp.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lt_mcp_bridges_cross_repo_blast_radius_and_on_demand_body_from_gitpunk() {
    let dir = tempdir().unwrap();
    let srv = std::sync::Arc::new(GitpunkServer::new(dir.path().join("gitpunk-data")).unwrap());

    let repo_a = dir.path().join("auth-service");
    fs::create_dir_all(repo_a.join("src")).unwrap();
    run_git(&repo_a, &["init"]);
    run_git(&repo_a, &["config", "user.email", "dev@example.com"]);
    run_git(&repo_a, &["config", "user.name", "Dev"]);
    fs::write(
        repo_a.join("src/lib.rs"),
        "pub fn verify_jwt(tok: &str) -> bool {\n    tok.starts_with(\"ok_\")\n}\n",
    )
    .unwrap();
    run_git(&repo_a, &["add", "."]);
    run_git(&repo_a, &["commit", "-m", "init auth"]);
    srv.ingest_repo_push("auth-service", &repo_a).unwrap();

    let repo_b = dir.path().join("api-gateway");
    fs::create_dir_all(repo_b.join("src")).unwrap();
    run_git(&repo_b, &["init"]);
    run_git(&repo_b, &["config", "user.email", "dev@example.com"]);
    run_git(&repo_b, &["config", "user.name", "Dev"]);
    fs::write(
        repo_b.join("src/handler.rs"),
        "pub fn handle_login(tok: &str) -> bool {\n    verify_jwt(tok)\n}\n",
    )
    .unwrap();
    run_git(&repo_b, &["add", "."]);
    run_git(&repo_b, &["commit", "-m", "init gateway"]);
    srv.ingest_repo_push("api-gateway", &repo_b).unwrap();

    // Find a free port and start GitpunkServer in background.
    let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = probe.local_addr().unwrap().to_string();
    drop(probe);

    let srv_bg = srv.clone();
    let addr_bg = addr.clone();
    tokio::spawn(async move {
        let _ = srv_bg.serve(&addr_bg).await;
    });
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    // Configure .lt/gitpunk.json inside auth-service and query via lt_mcp::McpServer.
    let store_a = WorkspaceStore::open(repo_a.join(".lt")).unwrap();
    store_a.snapshot_directory(&repo_a).unwrap();
    fs::write(
        repo_a.join(".lt/gitpunk.json"),
        json!({ "url": format!("http://{addr}") }).to_string(),
    )
    .unwrap();

    let mcp = lt_mcp::McpServer::with_root(&repo_a);
    let find_resp = mcp
        .handle_request(lt_mcp::JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_find_symbols",
                "arguments": { "query": "verify_jwt", "cross_repo": true }
            })),
        })
        .unwrap();
    let find_text = find_resp.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(find_text.contains("Cross-Repo Blast Radius"), "{find_text}");
    assert!(find_text.contains("api-gateway"), "{find_text}");
    assert!(find_text.contains("handle_login"), "{find_text}");

    let slice_resp = mcp
        .handle_request(lt_mcp::JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(2)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "lt_get_token_slice",
                "arguments": { "symbol_name": "handle_login", "repo_id": "api-gateway" }
            })),
        })
        .unwrap();
    let slice_text = slice_resp.result.unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(slice_text.contains("api-gateway::src/handler.rs"), "{slice_text}");
    assert!(slice_text.contains("verify_jwt(tok)"), "{slice_text}");
}
