pub mod graph_db;

use graph_db::ContextGraphDb;
use lt_ast::{detect_language, AstEngine};
use lt_core::{ObjectHash, Symbol};
use lt_git::GitBridge;
use lt_mcp::{JsonRpcRequest, McpServer};
use lt_store::{hash_bytes, CallEdge};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Errors returned by `gitpunk`.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("git error: {0}")]
    Git(#[from] lt_git::GitError),

    #[error("storage backend error: {0}")]
    Storage(String),
}

/// Scoped tenant & workspace context for LLM KV prefix-cache isolation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheContext {
    pub org_id: String,
    pub repo_id: String,
    pub workspace_id: String,
}

impl CacheContext {
    pub fn new(
        org_id: impl Into<String>,
        repo_id: impl Into<String>,
        workspace_id: impl Into<String>,
    ) -> Self {
        Self {
            org_id: org_id.into(),
            repo_id: repo_id.into(),
            workspace_id: workspace_id.into(),
        }
    }

    /// Deterministic `cache_salt` scoped to `(org_id, repo_id)` so shared repo prefixes
    /// can be cached safely across agents inside the same organization only.
    pub fn org_repo_cache_salt(&self) -> ObjectHash {
        let payload = format!("lt-org-prefix:{}:{}", self.org_id, self.repo_id);
        hash_bytes(payload.as_bytes())
    }

    /// Deterministic `prompt_cache_key` scoped to `(org_id, repo_id, workspace_id)` so
    /// append-only workspace suffixes never bleed across concurrent agents.
    pub fn prompt_cache_key(&self) -> ObjectHash {
        let payload = format!(
            "lt-ws-cache:{}:{}:{}",
            self.org_id, self.repo_id, self.workspace_id
        );
        hash_bytes(payload.as_bytes())
    }
}

/// Structured prompt envelope splitting the immutable shared org/repo prefix
/// from the append-only per-agent workspace suffix.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrefixEnvelope {
    pub shared_prefix: String,
    pub workspace_suffix: String,
    pub cache_salt: ObjectHash,
    pub prompt_cache_key: ObjectHash,
}

impl PrefixEnvelope {
    pub fn build(
        ctx: &CacheContext,
        shared_prefix: impl Into<String>,
        workspace_suffix: impl Into<String>,
    ) -> Self {
        Self {
            shared_prefix: shared_prefix.into(),
            workspace_suffix: workspace_suffix.into(),
            cache_salt: ctx.org_repo_cache_salt(),
            prompt_cache_key: ctx.prompt_cache_key(),
        }
    }
}

/// Pluggable Write-Ahead Log storage trait (e.g., S3/GCS/MinIO object store for HA deployments).
pub trait WalObjectStore: Send + Sync {
    fn append_entry(&self, stream: &str, payload: &[u8]) -> Result<ObjectHash, ServerError>;
    fn read_stream(&self, stream: &str) -> Result<Vec<Vec<u8>>, ServerError>;
}

/// Local filesystem JSONL WAL implementation for single-node / dev deployments.
#[derive(Debug, Clone)]
pub struct LocalFsWalStore {
    root: PathBuf,
}

impl LocalFsWalStore {
    pub fn new(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
        }
    }

    fn stream_path(&self, stream: &str) -> PathBuf {
        let safe = stream.replace('/', "_");
        self.root.join(format!("{safe}.wal"))
    }
}

impl WalObjectStore for LocalFsWalStore {
    fn append_entry(&self, stream: &str, payload: &[u8]) -> Result<ObjectHash, ServerError> {
        fs::create_dir_all(&self.root)?;
        let digest = hash_bytes(payload);
        let path = self.stream_path(stream);
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        let line = serde_json::to_string(&json!({
            "hash": digest.as_str(),
            "payload": String::from_utf8_lossy(payload),
        }))?;
        writeln!(f, "{line}")?;
        Ok(digest)
    }

    fn read_stream(&self, stream: &str) -> Result<Vec<Vec<u8>>, ServerError> {
        let path = self.stream_path(stream);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(path)?;
        let mut out = Vec::new();
        for line in raw.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(p) = v.get("payload").and_then(|s| s.as_str()) {
                    out.push(p.as_bytes().to_vec());
                }
            }
        }
        Ok(out)
    }
}

/// Trait for Git Smart HTTP endpoints (`/info/refs`, `/git-upload-pack`, `/git-receive-pack`).
pub trait GitSmartHttpAdapter: Send + Sync {
    fn info_refs(&self, repo_path: &str, service: &str) -> Result<Vec<u8>, ServerError>;
    fn upload_pack(&self, repo_path: &str, request_body: &[u8]) -> Result<Vec<u8>, ServerError>;
    fn receive_pack(&self, repo_path: &str, request_body: &[u8]) -> Result<Vec<u8>, ServerError>;
}

/// Minimal HTTP response produced by `GitpunkServer::handle_http_request`.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestSummary {
    pub repo_id: String,
    pub source: String,
    pub symbols_count: usize,
    pub edges_count: usize,
}

#[derive(Deserialize)]
struct PackedContextPayload {
    exported_symbols: Vec<Symbol>,
    call_edges: Vec<CallEdge>,
}

/// Hosted `gitpunk` context harness serving HTTP/SSE MCP, push ingestion, and the Company-Wide Context Graph.
pub struct GitpunkServer {
    mcp: McpServer,
    graph: Mutex<ContextGraphDb>,
}

impl GitpunkServer {
    pub fn new(data_dir: impl AsRef<Path>) -> Result<Self, ServerError> {
        let dir = data_dir.as_ref();
        let graph = ContextGraphDb::open(dir)?;
        Ok(Self {
            mcp: McpServer::with_root(dir),
            graph: Mutex::new(graph),
        })
    }

    /// Ingests a pushed repository into `gitpunk.db`:
    /// 1. Fast path: reads `refs/lattice/context` blob via `gix` if present.
    /// 2. Fallback (`post-receive` without `lt`): parses `HEAD` tree files with `lt-ast`.
    pub fn ingest_repo_push(
        &self,
        repo_id: &str,
        repo_path: &Path,
    ) -> Result<IngestSummary, ServerError> {
        let canonical = fs::canonicalize(repo_path).unwrap_or_else(|_| repo_path.to_path_buf());
        let repo_path_str = canonical.display().to_string();

        if let Some(oid) = GitBridge::read_lattice_ref(&canonical, "context")? {
            let blob = GitBridge::read_object(&canonical, &oid)?;
            if let Ok(payload) = serde_json::from_slice::<PackedContextPayload>(&blob) {
                return self.persist_repo_summary(
                    repo_id,
                    &repo_path_str,
                    "refs/lattice/context",
                    &payload.exported_symbols,
                    &payload.call_edges,
                );
            }
        }

        // Fallback: server-side `post-receive` indexing of HEAD tree via `lt-ast`.
        let ls_out = Command::new("git")
            .current_dir(&canonical)
            .args(["ls-tree", "-r", "--name-only", "HEAD"])
            .output()?;
        let mut symbols = Vec::new();
        let mut edges = Vec::new();
        if ls_out.status.success() {
            let engine = AstEngine::new();
            let file_list = String::from_utf8_lossy(&ls_out.stdout);
            for rel_path in file_list.lines().map(str::trim).filter(|s| !s.is_empty()) {
                let Some(lang) = detect_language(rel_path) else {
                    continue;
                };
                let show_out = Command::new("git")
                    .current_dir(&canonical)
                    .args(["show", &format!("HEAD:{rel_path}")])
                    .output()?;
                if !show_out.status.success() {
                    continue;
                }
                let source = String::from_utf8_lossy(&show_out.stdout);
                if let Ok(extracted) = engine.extract_index_data(rel_path, &source, lang) {
                    for info in extracted {
                        for callee in info.references {
                            edges.push(CallEdge {
                                caller_id: info.symbol.id.clone(),
                                caller_name: info.symbol.name.clone(),
                                caller_file: info.symbol.file_path.clone(),
                                callee_name: callee,
                            });
                        }
                        if info.symbol.is_exported {
                            symbols.push(info.symbol);
                        }
                    }
                }
            }
        }

        self.persist_repo_summary(
            repo_id,
            &repo_path_str,
            "post-receive-ast",
            &symbols,
            &edges,
        )
    }

    fn persist_repo_summary(
        &self,
        repo_id: &str,
        repo_path: &str,
        source: &str,
        symbols: &[Symbol],
        edges: &[CallEdge],
    ) -> Result<IngestSummary, ServerError> {
        let mut graph = self
            .graph
            .lock()
            .map_err(|_| ServerError::Storage("graph lock poisoned".to_string()))?;
        graph.upsert_repo_summary(repo_id, repo_path, symbols, edges)?;
        Ok(IngestSummary {
            repo_id: repo_id.to_string(),
            source: source.to_string(),
            symbols_count: symbols.len(),
            edges_count: edges.len(),
        })
    }

    /// Lists tracked file paths at `HEAD` for a hosted repository.
    pub fn list_repo_tree(&self, repo_id: &str) -> Result<Vec<String>, ServerError> {
        let repo_path = {
            let graph = self
                .graph
                .lock()
                .map_err(|_| ServerError::Storage("graph lock poisoned".to_string()))?;
            graph
                .repo_path(repo_id)?
                .ok_or_else(|| ServerError::Storage(format!("unknown repo_id '{repo_id}'")))?
        };
        let out = Command::new("git")
            .current_dir(repo_path)
            .args(["ls-tree", "-r", "--name-only", "HEAD"])
            .output()?;
        if !out.status.success() {
            return Err(ServerError::Storage("failed to list git tree".to_string()));
        }
        let mut files: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        files.sort();
        Ok(files)
    }

    /// Reads a file at `HEAD` and computes its AST Symbol Skeleton + symbols on demand.
    pub fn get_repo_file(
        &self,
        repo_id: &str,
        file_path: &str,
    ) -> Result<serde_json::Value, ServerError> {
        if file_path.is_empty() || file_path.contains("..") || file_path.starts_with('/') {
            return Err(ServerError::Storage("invalid file_path".to_string()));
        }
        let repo_path = {
            let graph = self
                .graph
                .lock()
                .map_err(|_| ServerError::Storage("graph lock poisoned".to_string()))?;
            graph
                .repo_path(repo_id)?
                .ok_or_else(|| ServerError::Storage(format!("unknown repo_id '{repo_id}'")))?
        };
        let out = Command::new("git")
            .current_dir(repo_path)
            .args(["show", &format!("HEAD:{file_path}")])
            .output()?;
        if !out.status.success() {
            return Err(ServerError::Storage(format!(
                "failed to read {file_path} at HEAD"
            )));
        }
        let content = String::from_utf8_lossy(&out.stdout).into_owned();
        let lang = detect_language(file_path);
        let (skeleton, symbols) = if let Some(l) = lang {
            let engine = AstEngine::new();
            let skel = engine
                .extract_skeleton(file_path, &content, l)
                .skeleton_code;
            let syms = engine
                .extract_index_data(file_path, &content, l)
                .map(|items| {
                    items
                        .into_iter()
                        .map(|i| {
                            json!({
                                "name": i.symbol.name,
                                "kind": format!("{:?}", i.symbol.kind),
                                "signature": i.symbol.signature,
                                "is_exported": i.symbol.is_exported,
                                "start_line": i.start_line,
                                "end_line": i.end_line,
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            (Some(skel), syms)
        } else {
            (None, Vec::new())
        };

        Ok(json!({
            "repo_id": repo_id,
            "file_path": file_path,
            "language": lang.map(|l| format!("{l:?}")),
            "content": content,
            "skeleton": skeleton,
            "symbols": symbols,
        }))
    }

    /// Fetches a symbol's implementation body on demand from the hosted repository's `HEAD`.
    pub fn fetch_symbol_body(
        &self,
        repo_id: &str,
        file_path: &str,
        start_byte: usize,
        end_byte: usize,
    ) -> Result<String, ServerError> {
        let repo_path = {
            let graph = self
                .graph
                .lock()
                .map_err(|_| ServerError::Storage("graph lock poisoned".to_string()))?;
            graph
                .repo_path(repo_id)?
                .ok_or_else(|| ServerError::Storage(format!("unknown repo_id '{repo_id}'")))?
        };
        let out = Command::new("git")
            .current_dir(repo_path)
            .args(["show", &format!("HEAD:{file_path}")])
            .output()?;
        if !out.status.success() {
            return Err(ServerError::Storage(format!(
                "failed to read {file_path} at HEAD"
            )));
        }
        let source = String::from_utf8_lossy(&out.stdout);
        let mut end = end_byte.min(source.len());
        while end > 0 && !source.is_char_boundary(end) {
            end -= 1;
        }
        let mut start = start_byte.min(end);
        while start > 0 && !source.is_char_boundary(start) {
            start -= 1;
        }
        Ok(source[start..end].to_string())
    }

    fn parse_query_params(raw_path: &str) -> (&str, BTreeMap<String, String>) {
        let mut parts = raw_path.splitn(2, '?');
        let path = parts.next().unwrap_or(raw_path);
        let mut params = BTreeMap::new();
        if let Some(qs) = parts.next() {
            for pair in qs.split('&') {
                let mut kv = pair.splitn(2, '=');
                if let (Some(k), Some(v)) = (kv.next(), kv.next()) {
                    params.insert(k.to_string(), url_decode(v));
                }
            }
        }
        (path, params)
    }

    /// Routes an HTTP request cleanly without pulling in a heavy web framework.
    pub fn handle_http_request(&self, method: &str, raw_path: &str, body: &str) -> HttpResponse {
        let (path, params) = Self::parse_query_params(raw_path);
        match (method, path) {
            ("OPTIONS", _) => HttpResponse {
                status: 204,
                content_type: "application/json",
                body: String::new(),
            },
            ("GET", "/health") => HttpResponse {
                status: 200,
                content_type: "application/json",
                body: json!({ "status": "ok", "service": "gitpunk" }).to_string(),
            },
            ("GET", "/mcp/sse") => HttpResponse {
                status: 200,
                content_type: "text/event-stream",
                body: "event: endpoint\ndata: /mcp\n\n".to_string(),
            },
            ("POST", "/mcp") => match serde_json::from_str::<JsonRpcRequest>(body) {
                Ok(req) => match self.mcp.handle_request(req) {
                    Some(resp) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string()),
                    },
                    None => HttpResponse {
                        status: 204,
                        content_type: "application/json",
                        body: String::new(),
                    },
                },
                Err(e) => HttpResponse {
                    status: 400,
                    content_type: "application/json",
                    body: json!({ "error": format!("Invalid JSON-RPC payload: {e}") }).to_string(),
                },
            },
            ("POST", "/api/v1/ingest") => {
                let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
                    return HttpResponse {
                        status: 400,
                        content_type: "application/json",
                        body: json!({ "error": "Invalid JSON body" }).to_string(),
                    };
                };
                let Some(repo_id) = val.get("repo_id").and_then(|v| v.as_str()) else {
                    return HttpResponse {
                        status: 400,
                        content_type: "application/json",
                        body: json!({ "error": "Missing repo_id" }).to_string(),
                    };
                };
                let Some(repo_path) = val.get("repo_path").and_then(|v| v.as_str()) else {
                    return HttpResponse {
                        status: 400,
                        content_type: "application/json",
                        body: json!({ "error": "Missing repo_path" }).to_string(),
                    };
                };
                match self.ingest_repo_push(repo_id, Path::new(repo_path)) {
                    Ok(summary) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string()),
                    },
                    Err(e) => HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            ("GET", "/api/v1/repos") => {
                let Ok(graph) = self.graph.lock() else {
                    return HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": "graph lock poisoned" }).to_string(),
                    };
                };
                match graph.list_repos() {
                    Ok(repos) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: json!({ "repos": repos }).to_string(),
                    },
                    Err(e) => HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            ("GET", "/api/v1/repo/tree") => {
                let repo_id = params.get("repo_id").map(String::as_str).unwrap_or("");
                match self.list_repo_tree(repo_id) {
                    Ok(files) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: json!({ "repo_id": repo_id, "files": files }).to_string(),
                    },
                    Err(e) => HttpResponse {
                        status: 404,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            ("GET", "/api/v1/repo/file") => {
                let repo_id = params.get("repo_id").map(String::as_str).unwrap_or("");
                let file_path = params.get("path").map(String::as_str).unwrap_or("");
                match self.get_repo_file(repo_id, file_path) {
                    Ok(payload) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: payload.to_string(),
                    },
                    Err(e) => HttpResponse {
                        status: 404,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            ("GET", "/api/v1/symbols") => {
                let q = params.get("q").map(String::as_str).unwrap_or("");
                let repo = params.get("repo").map(String::as_str);
                let limit = params
                    .get("limit")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(20)
                    .clamp(1, 100);
                let Ok(graph) = self.graph.lock() else {
                    return HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": "graph lock poisoned" }).to_string(),
                    };
                };
                match graph.find_symbols(q, repo, limit) {
                    Ok(hits) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: json!({ "symbols": hits }).to_string(),
                    },
                    Err(e) => HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            ("GET", "/api/v1/blast-radius") => {
                let sym = params.get("symbol").map(String::as_str).unwrap_or("");
                let depth = params
                    .get("depth")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(3)
                    .clamp(1, 8);
                let Ok(graph) = self.graph.lock() else {
                    return HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": "graph lock poisoned" }).to_string(),
                    };
                };
                match graph.blast_radius(sym, depth) {
                    Ok(report) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string()),
                    },
                    Err(e) => HttpResponse {
                        status: 500,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            ("GET", "/api/v1/symbol-body") => {
                let repo_id = params.get("repo_id").map(String::as_str).unwrap_or("");
                let file_path = params.get("file_path").map(String::as_str).unwrap_or("");
                let start_byte = params
                    .get("start_byte")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let end_byte = params
                    .get("end_byte")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                match self.fetch_symbol_body(repo_id, file_path, start_byte, end_byte) {
                    Ok(body_text) => HttpResponse {
                        status: 200,
                        content_type: "application/json",
                        body: json!({
                            "repo_id": repo_id,
                            "file_path": file_path,
                            "body": body_text,
                        })
                        .to_string(),
                    },
                    Err(e) => HttpResponse {
                        status: 404,
                        content_type: "application/json",
                        body: json!({ "error": e.to_string() }).to_string(),
                    },
                }
            }
            _ => HttpResponse {
                status: 404,
                content_type: "application/json",
                body: json!({ "error": "Not found" }).to_string(),
            },
        }
    }

    /// Starts the async TCP HTTP/SSE MCP server loop on `addr` (e.g. `"127.0.0.1:7432"`).
    pub async fn serve(&self, addr: &str) -> Result<(), ServerError> {
        let listener = TcpListener::bind(addr).await?;
        loop {
            let (mut socket, _) = listener.accept().await?;
            let mut buf = vec![0u8; 65536];
            let n = socket.read(&mut buf).await?;
            if n == 0 {
                continue;
            }
            let raw = String::from_utf8_lossy(&buf[..n]);
            let mut parts = raw.split("\r\n\r\n");
            let head = parts.next().unwrap_or("");
            let body = parts.next().unwrap_or("");
            let first_line = head.lines().next().unwrap_or("");
            let mut toks = first_line.split_whitespace();
            let method = toks.next().unwrap_or("GET");
            let path = toks.next().unwrap_or("/");

            let resp = self.handle_http_request(method, path, body);
            let reason = match resp.status {
                200 => "OK",
                204 => "No Content",
                400 => "Bad Request",
                404 => "Not Found",
                500 => "Internal Server Error",
                _ => "OK",
            };
            let wire = format!(
                "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n{}",
                resp.status,
                resp.content_type,
                resp.body.len(),
                resp.body
            );
            socket.write_all(wire.as_bytes()).await?;
        }
    }
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
