use lt_core::ObjectHash;
use lt_mcp::{JsonRpcRequest, McpServer};
use lt_store::hash_bytes;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Errors returned by `lt-server`.
#[derive(Debug, Error)]
pub enum ServerError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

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

/// Minimal HTTP response produced by `LatticeServer::handle_http_request`.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
}

/// Self-hosted Lattice server hosting HTTP/SSE MCP endpoints alongside org context graphs.
pub struct LatticeServer {
    mcp: McpServer,
}

impl LatticeServer {
    pub fn new(repo_root: impl AsRef<Path>) -> Self {
        Self {
            mcp: McpServer::with_root(repo_root),
        }
    }

    /// Routes an HTTP request cleanly without pulling in a heavy web framework.
    pub fn handle_http_request(&self, method: &str, path: &str, body: &str) -> HttpResponse {
        match (method, path) {
            ("GET", "/health") => HttpResponse {
                status: 200,
                content_type: "application/json",
                body: json!({ "status": "ok", "service": "lt-server" }).to_string(),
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
                _ => "OK",
            };
            let wire = format!(
                "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp.status,
                resp.content_type,
                resp.body.len(),
                resp.body
            );
            socket.write_all(wire.as_bytes()).await?;
        }
    }
}
