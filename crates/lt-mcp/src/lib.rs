pub mod telemetry;

use lt_ast::{
    count_o200k_tokens as count_bpe_tokens, detect_language, extract_ranked_token_slice,
    extract_token_slice, semantic_diff_file, AstEngine, RankedSliceOptions, SliceGraphEdge,
};
use lt_core::{DiffKind, Language, ObjectHash};
use lt_sandbox::{verify_workspace, LocalCowBackend};
use lt_store::{hash_bytes, IndexedSymbol, WorkspaceStore};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use telemetry::{record_metric, MetricEvent};

#[derive(Debug, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

pub struct McpServer {
    repo_root: Mutex<PathBuf>,
    supports_roots: AtomicBool,
    /// Tracks previously served outputs (`cache_key -> SHA-256`) so unchanged
    /// repeat calls emit compact reversible stubs (KV prefix-cache preservation).
    served_cache: Mutex<BTreeMap<String, ObjectHash>>,
    initial_schema_hash: String,
    watched_roots: Mutex<BTreeSet<PathBuf>>,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            repo_root: Mutex::new(PathBuf::from(".")),
            supports_roots: AtomicBool::new(false),
            served_cache: Mutex::new(BTreeMap::new()),
            initial_schema_hash: Self::tools_schema_hash(),
            watched_roots: Mutex::new(BTreeSet::new()),
        }
    }

    pub fn with_root(repo_root: impl AsRef<Path>) -> Self {
        Self {
            repo_root: Mutex::new(repo_root.as_ref().to_path_buf()),
            supports_roots: AtomicBool::new(false),
            served_cache: Mutex::new(BTreeMap::new()),
            initial_schema_hash: Self::tools_schema_hash(),
            watched_roots: Mutex::new(BTreeSet::new()),
        }
    }

    fn current_root(&self) -> PathBuf {
        self.repo_root.lock().unwrap().clone()
    }

    fn set_current_root(&self, root: PathBuf) {
        *self.repo_root.lock().unwrap() = root.clone();
        self.ensure_background_sync(&root);
    }

    fn ensure_background_sync(&self, root: &Path) {
        let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        if !canonical.exists() || canonical == Path::new(".") {
            return;
        }
        let Ok(mut watched) = self.watched_roots.lock() else {
            return;
        };
        if !watched.insert(canonical.clone()) {
            return;
        }
        drop(watched);

        std::thread::spawn(move || {
            let Ok(store) = WorkspaceStore::open(canonical.join(".lt")) else {
                return;
            };
            let _ = store.snapshot_directory(&canonical);

            let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
            let Ok(mut watcher) = RecommendedWatcher::new(
                move |res| {
                    let _ = tx.send(res);
                },
                notify::Config::default(),
            ) else {
                return;
            };
            if watcher.watch(&canonical, RecursiveMode::Recursive).is_err() {
                return;
            }

            while let Ok(first) = rx.recv() {
                let mut relevant = Self::is_relevant_watch_event(&first);
                // Debounce bursts of file edits (~100ms).
                let deadline = Instant::now() + Duration::from_millis(100);
                while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(remaining) {
                        Ok(ev) => {
                            if Self::is_relevant_watch_event(&ev) {
                                relevant = true;
                            }
                        }
                        Err(_) => break,
                    }
                }
                if relevant {
                    let _ = store.snapshot_directory(&canonical);
                }
            }
        });
    }

    fn is_relevant_watch_event(res: &notify::Result<Event>) -> bool {
        let Ok(ev) = res else {
            return false;
        };
        ev.paths.iter().any(|p| {
            !p.components().any(|c| {
                let s = c.as_os_str();
                s == ".git" || s == ".lt" || s == "target" || s == "node_modules"
            })
        })
    }

    fn uri_to_path(uri: &str) -> Option<PathBuf> {
        let raw = uri
            .strip_prefix("file://localhost")
            .or_else(|| uri.strip_prefix("file://"))?;
        let decoded = percent_decode(raw);
        #[cfg(windows)]
        let decoded = {
            let bytes = decoded.as_bytes();
            if bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' {
                decoded[1..].to_string()
            } else {
                decoded
            }
        };
        Some(PathBuf::from(decoded))
    }

    fn effective_root(&self, args: &Value) -> PathBuf {
        if let Some(explicit) = args
            .get("repo_root")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return PathBuf::from(explicit);
        }

        let current = self.current_root();
        if current.join(".lt").exists() {
            return current;
        }

        for key in ["file_path", "old_file", "new_file"] {
            if let Some(p_str) = args.get(key).and_then(|v| v.as_str()) {
                let p = Path::new(p_str);
                if p.is_absolute() {
                    let mut cur = p.parent();
                    while let Some(dir) = cur {
                        if dir.join(".lt").exists() {
                            return dir.to_path_buf();
                        }
                        cur = dir.parent();
                    }
                }
            }
        }

        current
    }

    fn apply_roots_from_value(&self, val: &Value) {
        if let Some(roots) = val.get("roots").and_then(|v| v.as_array()) {
            for r in roots {
                if let Some(uri) = r.get("uri").and_then(|v| v.as_str()) {
                    if let Some(path) = Self::uri_to_path(uri) {
                        self.set_current_root(path);
                        return;
                    }
                }
            }
        }
    }

    /// Returns a deterministic 12-char SHA-256 prefix of the static `tools/list` schema.
    pub fn tools_schema_hash() -> String {
        static SCHEMA_HASH: OnceLock<String> = OnceLock::new();
        SCHEMA_HASH
            .get_or_init(|| {
                let bytes = serde_json::to_vec(&Self::tools_list_value()).unwrap_or_default();
                hash_bytes(&bytes).as_str()[..12].to_string()
            })
            .clone()
    }

    /// Checks whether `cache_key` already served the exact same `content_hash`.
    /// When `refresh == false` and it matches, returns a compact reversible stub.
    fn apply_reversible_stub(
        &self,
        cache_key: &str,
        full_output: String,
        refresh: bool,
    ) -> (String, bool) {
        let content_hash = hash_bytes(full_output.as_bytes());
        let mut cache = self.served_cache.lock().expect("served_cache lock");
        if !refresh && cache.get(cache_key) == Some(&content_hash) {
            let stub = format!(
                "[lt:cached hash={} key={} — unchanged; pass refresh=true to re-emit]",
                &content_hash.as_str()[..12],
                cache_key
            );
            return (stub, true);
        }
        cache.insert(cache_key.to_string(), content_hash);
        (full_output, false)
    }

    fn record_tool_metric(
        &self,
        repo_root: &Path,
        tool: &str,
        target: String,
        raw_tokens: usize,
        served_tokens: usize,
        latency_ms: u64,
        cache_hit_eligible: bool,
    ) {
        let schema_hash = Self::tools_schema_hash();
        let prefix_stable = schema_hash == self.initial_schema_hash;
        record_metric(
            repo_root,
            &MetricEvent {
                tool: tool.to_string(),
                target,
                raw_tokens,
                served_tokens,
                saved_tokens: raw_tokens.saturating_sub(served_tokens),
                latency_ms,
                schema_hash,
                prefix_stable,
                cache_hit_eligible,
            },
        );
    }

    fn resolve_gitpunk_url(args: &Value, root: &Path) -> Option<String> {
        if let Some(u) = args
            .get("gitpunk_url")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(u.to_string());
        }
        if let Ok(u) = std::env::var("GITPUNK_URL") {
            let trimmed = u.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        let cfg = root.join(".lt").join("gitpunk.json");
        if let Ok(raw) = fs::read_to_string(cfg) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if let Some(u) = val
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return Some(u.to_string());
                }
            }
        }
        None
    }

    fn http_get_json(base_url: &str, path_and_query: &str) -> Result<Value, String> {
        let host_port = base_url
            .trim()
            .strip_prefix("http://")
            .unwrap_or(base_url.trim())
            .trim_end_matches('/');
        let mut stream = TcpStream::connect(host_port)
            .map_err(|e| format!("Failed to connect to gitpunk at {host_port}: {e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let req = format!(
            "GET {path_and_query} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("HTTP write failed: {e}"))?;
        let mut raw = String::new();
        stream
            .read_to_string(&mut raw)
            .map_err(|e| format!("HTTP read failed: {e}"))?;
        let body = raw
            .split_once("\r\n\r\n")
            .map(|(_, b)| b)
            .ok_or_else(|| "Malformed HTTP response from gitpunk".to_string())?;
        serde_json::from_str(body).map_err(|e| format!("Invalid JSON from gitpunk: {e}"))
    }

    fn query_gitpunk_cross_repo(base_url: &str, query: &str, limit: usize) -> Option<String> {
        let q_enc = url_encode(query);
        let sym_val = Self::http_get_json(
            base_url,
            &format!("/api/v1/symbols?q={q_enc}&limit={limit}"),
        )
        .ok()?;
        let br_val = Self::http_get_json(
            base_url,
            &format!("/api/v1/blast-radius?symbol={q_enc}&depth=3"),
        )
        .ok();

        let mut lines = Vec::new();
        if let Some(arr) = sym_val.get("symbols").and_then(|v| v.as_array()) {
            if !arr.is_empty() {
                lines.push("// Cross-Repo (gitpunk) Symbols:".to_string());
                for s in arr {
                    lines.push(format!(
                        "- [{}::{}] {} ({}) — {}",
                        s["repo_id"].as_str().unwrap_or("?"),
                        s["file_path"].as_str().unwrap_or("?"),
                        s["name"].as_str().unwrap_or("?"),
                        s["kind"].as_str().unwrap_or("?"),
                        s["signature"].as_str().unwrap_or(""),
                    ));
                }
            }
        }
        if let Some(br) = br_val {
            let repos = br
                .get("impacted_repos")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            let edges = br
                .get("impacted_edges")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if !repos.is_empty() || !edges.is_empty() {
                lines.push(format!(
                    "// Cross-Repo Blast Radius (impacted repos: {}):",
                    if repos.is_empty() { "none" } else { &repos }
                ));
                for e in edges.iter().take(15) {
                    lines.push(format!(
                        "  -> [{}::{}] {} calls {}",
                        e["repo_id"].as_str().unwrap_or("?"),
                        e["caller_file"].as_str().unwrap_or("?"),
                        e["caller_name"].as_str().unwrap_or("?"),
                        e["callee_name"].as_str().unwrap_or("?"),
                    ));
                }
            }
        }
        if lines.is_empty() {
            None
        } else {
            Some(lines.join("\n"))
        }
    }

    fn fetch_remote_symbol_slice(
        base_url: &str,
        repo_id: &str,
        symbol_name: &str,
    ) -> Result<String, String> {
        let q_enc = url_encode(symbol_name);
        let r_enc = url_encode(repo_id);
        let syms = Self::http_get_json(
            base_url,
            &format!("/api/v1/symbols?q={q_enc}&repo={r_enc}&limit=5"),
        )?;
        let sym = syms
            .get("symbols")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|s| s["name"].as_str() == Some(symbol_name))
                    .or_else(|| arr.first())
            })
            .ok_or_else(|| format!("Symbol '{symbol_name}' not found in repo '{repo_id}' on gitpunk"))?;

        let file_path = sym["file_path"].as_str().unwrap_or("");
        let start_byte = sym["start_byte"].as_u64().unwrap_or(0);
        let end_byte = sym["end_byte"].as_u64().unwrap_or(0);
        let body_val = Self::http_get_json(
            base_url,
            &format!(
                "/api/v1/symbol-body?repo_id={}&file_path={}&start_byte={}&end_byte={}",
                url_encode(repo_id),
                url_encode(file_path),
                start_byte,
                end_byte
            ),
        )?;
        let body = body_val["body"].as_str().unwrap_or("");
        Ok(format!(
            "// Remote Symbol from gitpunk: {repo_id}::{file_path}\n{body}"
        ))
    }

    fn format_truncated_list(items: &[String], limit: usize) -> String {
        if items.is_empty() {
            "none".to_string()
        } else if items.len() > limit {
            format!(
                "{}, ... (+{} more)",
                items[..limit].join(", "),
                items.len() - limit
            )
        } else {
            items.join(", ")
        }
    }

    /// Processes a single incoming JSON-RPC line (request, notification, or client response)
    /// and returns any outbound JSON-RPC messages to write to stdout.
    pub fn process_incoming_line(&self, line: &str) -> Vec<Value> {
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };

        if val.get("method").is_some() {
            let Ok(req) = serde_json::from_value::<JsonRpcRequest>(val) else {
                return Vec::new();
            };
            let method = req.method.clone();
            let mut out = Vec::new();
            if let Some(resp) = self.handle_request(req) {
                if let Ok(v) = serde_json::to_value(resp) {
                    out.push(v);
                }
            }
            let should_request_roots = (method == "notifications/initialized"
                && self.supports_roots.load(Ordering::Relaxed))
                || method == "notifications/roots/list_changed";
            if should_request_roots {
                out.push(json!({
                    "jsonrpc": "2.0",
                    "id": "lt-roots-1",
                    "method": "roots/list"
                }));
            }
            return out;
        }

        if val
            .get("id")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.starts_with("lt-roots-"))
        {
            if let Some(result) = val.get("result") {
                self.apply_roots_from_value(result);
            }
        }

        Vec::new()
    }

    /// Runs a stdio-based JSON-RPC MCP server loop.
    pub async fn run_stdio(&self) -> io::Result<()> {
        let stdin = io::stdin();
        let mut stdout = io::stdout();
        let reader = stdin.lock();

        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }

            for msg in self.process_incoming_line(&line) {
                let out = serde_json::to_string(&msg).unwrap();
                writeln!(stdout, "{}", out)?;
                stdout.flush()?;
            }
        }
        Ok(())
    }

    fn tools_list_value() -> Value {
        json!({
            "tools": [
                {
                    "name": "lt_workspace_snapshot",
                    "description": "Record a clean AST+file baseline in the Operation Log before editing. Use instead of raw git/shell state checks; use lt_semantic_diff after edits to inspect symbol changes.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "workspace_id": { "type": "string" },
                            "message": { "type": "string" },
                            "repo_root": { "type": "string" }
                        },
                        "required": ["workspace_id"]
                    }
                },
                {
                    "name": "lt_find_symbols",
                    "description": "Find symbols by keyword/name across the repo without needing file_path. Use instead of raw grep or read_file to locate definitions, line spans, and callers; follow with lt_get_token_slice for full bodies.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string" },
                            "limit": { "type": "integer" },
                            "offset": { "type": "integer" },
                            "max_tokens": { "type": "integer" },
                            "repo_root": { "type": "string" },
                            "cross_repo": { "type": "boolean" },
                            "gitpunk_url": { "type": "string" }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "lt_get_symbol_skeleton",
                    "description": "Read a file's AST signatures and structure without bodies. Use instead of raw read_file to inspect a source file at ~80-90% fewer tokens; use lt_get_token_slice when you need one symbol's body.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "file_path": { "type": "string" },
                            "exported_only": { "type": "boolean" },
                            "refresh": { "type": "boolean" },
                            "repo_root": { "type": "string" }
                        },
                        "required": ["file_path"]
                    }
                },
                {
                    "name": "lt_get_token_slice",
                    "description": "Fetch one symbol's full body plus ranked callers and dependencies (file_path optional if unique). Use instead of raw read_file or grep once you know the symbol; use lt_get_symbol_skeleton for a whole file.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "file_path": { "type": "string" },
                            "symbol_name": { "type": "string" },
                            "workspace_id": { "type": "string" },
                            "max_tokens": { "type": "integer" },
                            "refresh": { "type": "boolean" },
                            "repo_root": { "type": "string" },
                            "repo_id": { "type": "string" },
                            "gitpunk_url": { "type": "string" }
                        },
                        "required": ["symbol_name"]
                    }
                },
                {
                    "name": "lt_semantic_diff",
                    "description": "Compare AST logic changes, SemVer impact, and caller blast radius across a workspace or file pair. Use instead of raw diff/grep or read_file; use lt_workspace_verify to run sandboxed tests.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "workspace_id": { "type": "string" },
                            "old_file": { "type": "string" },
                            "new_file": { "type": "string" },
                            "repo_root": { "type": "string" }
                        }
                    }
                },
                {
                    "name": "lt_workspace_verify",
                    "description": "Run verification commands in an isolated CoW sandbox and record a PromotionGate. Use instead of raw shell test runs or read_file status checks; use lt_workspace_snapshot first to commit edits.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "workspace_id": { "type": "string" },
                            "command": { "type": "string" },
                            "repo_root": { "type": "string" }
                        },
                        "required": ["workspace_id"]
                    }
                }
            ]
        })
    }

    pub fn handle_request(&self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        match req.method.as_str() {
            "notifications/initialized" | "notifications/roots/list_changed" => None,
            "ping" => Some(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: Some(json!({})),
                error: None,
            }),
            "initialize" => {
                if let Some(params) = req.params.as_ref() {
                    if params
                        .get("capabilities")
                        .and_then(|c| c.get("roots"))
                        .is_some()
                    {
                        self.supports_roots.store(true, Ordering::Relaxed);
                    }
                    if let Some(uri) = params
                        .get("workspaceFolders")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|f| f.get("uri"))
                        .and_then(|u| u.as_str())
                        .or_else(|| params.get("rootUri").and_then(|u| u.as_str()))
                    {
                        if let Some(path) = Self::uri_to_path(uri) {
                            self.set_current_root(path);
                        }
                    } else if let Some(root_path) = params.get("rootPath").and_then(|p| p.as_str())
                    {
                        self.set_current_root(PathBuf::from(root_path));
                    }
                }
                Some(JsonRpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id: req.id,
                    result: Some(json!({
                        "protocolVersion": "2024-11-05",
                        "serverInfo": {
                            "name": "lattice-mcp",
                            "version": "0.1.0"
                        },
                        "capabilities": {
                            "tools": {}
                        }
                    })),
                    error: None,
                })
            }
            "tools/list" => Some(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: Some(Self::tools_list_value()),
                error: None,
            }),
            "tools/call" => Some(self.handle_tool_call(req.id, req.params)),
            _ => Some(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: None,
                error: Some(json!({
                    "code": -32601,
                    "message": format!("Method not found: {}", req.method)
                })),
            }),
        }
    }

    fn handle_tool_call(&self, id: Option<Value>, params: Option<Value>) -> JsonRpcResponse {
        let Some(params) = params else {
            return Self::err_resp(id, -32602, "Missing params");
        };
        let Some(tool_name) = params.get("name").and_then(|v| v.as_str()) else {
            return Self::err_resp(id, -32602, "Missing tool name");
        };
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

        let result_text = match tool_name {
            "lt_workspace_snapshot" => self.tool_workspace_snapshot(&args),
            "lt_find_symbols" => self.tool_find_symbols(&args),
            "lt_get_symbol_skeleton" => self.tool_get_symbol_skeleton(&args),
            "lt_get_token_slice" => self.tool_get_token_slice(&args),
            "lt_semantic_diff" => self.tool_semantic_diff(&args),
            "lt_workspace_verify" => self.tool_workspace_verify(&args),
            other => Err(format!("Unknown tool: {other}")),
        };

        match result_text {
            Ok(text) => JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: Some(json!({
                    "content": [{ "type": "text", "text": text }]
                })),
                error: None,
            },
            Err(msg) => JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: Some(json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": msg }]
                })),
                error: None,
            },
        }
    }

    fn err_resp(id: Option<Value>, code: i64, message: &str) -> JsonRpcResponse {
        JsonRpcResponse {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(json!({ "code": code, "message": message })),
        }
    }

    fn resolve_path(repo_root: &Path, rel_or_abs: &str) -> PathBuf {
        let p = Path::new(rel_or_abs);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            repo_root.join(p)
        }
    }

    fn ensure_symbol_index(&self, repo_root: &Path) -> Result<WorkspaceStore, String> {
        self.ensure_background_sync(repo_root);
        let store = WorkspaceStore::open(repo_root.join(".lt"))
            .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
        let stats = store
            .index_stats()
            .map_err(|e| format!("Failed to read context.db stats: {e}"))?;
        if stats.files_count == 0 {
            store
                .snapshot_directory(repo_root)
                .map_err(|e| format!("Failed to build symbol index: {e}"))?;
        }
        Ok(store)
    }

    fn tool_find_symbols(&self, args: &Value) -> Result<String, String> {
        let start = Instant::now();
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .ok_or("Missing or empty required argument `query`. Pass a non-empty `query` keyword or symbol name to `lt_find_symbols`.")?;

        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(10)
            .clamp(1, 25) as usize;
        let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        let max_tokens = args
            .get("max_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(1500)
            .clamp(100, 8000) as usize;

        let cross_repo = args
            .get("cross_repo")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let root = self.effective_root(args);
        let gitpunk_url = Self::resolve_gitpunk_url(args, &root);

        let store = self.ensure_symbol_index(&root)?;
        let matches = store
            .search_symbols_combined(query, 100)
            .map_err(|e| format!("Symbol search failed: {e}"))?;

        let total = matches.len();
        if total == 0 || offset >= total {
            let mut output = if total == 0 {
                format!(
                    "No symbols matched query '{query}'. Try a broader keyword (e.g. function or struct name), or run lt_workspace_snapshot if files were recently added."
                )
            } else {
                format!(
                    "No more symbols at offset {offset} for '{query}' (total matches: {total}). Pass offset=0 to view from the beginning."
                )
            };
            if (cross_repo || total == 0) && gitpunk_url.is_some() {
                if let Some(cross_section) =
                    Self::query_gitpunk_cross_repo(gitpunk_url.as_deref().unwrap(), query, limit)
                {
                    output.push('\n');
                    output.push_str(&cross_section);
                }
            }
            let served_tokens = count_bpe_tokens(&output);
            self.record_tool_metric(
                &root,
                "lt_find_symbols",
                query.to_string(),
                0,
                served_tokens,
                start.elapsed().as_millis() as u64,
                false,
            );
            return Ok(output);
        }

        let window: Vec<&IndexedSymbol> = matches.iter().skip(offset).take(limit).collect();
        let mut blocks = Vec::new();
        let mut matched_files = BTreeSet::new();
        let mut used_tokens = 0usize;
        let mut shown = 0usize;
        let mut truncated_by_budget = false;

        for (idx, entry) in window.iter().enumerate() {
            let callers = store
                .find_callers(&entry.symbol.name)
                .unwrap_or_default();
            let callees = store
                .find_callees(&entry.symbol.id)
                .unwrap_or_default();

            let caller_labels: Vec<String> = callers
                .iter()
                .map(|c| format!("{}::{}", c.caller_file, c.caller_name))
                .collect();
            let callee_labels: Vec<String> =
                callees.iter().map(|c| c.callee_name.clone()).collect();

            let callers_summary = Self::format_truncated_list(&caller_labels, 5);
            let callees_summary = Self::format_truncated_list(&callee_labels, 5);

            let sig_single_line = entry
                .symbol
                .signature
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");

            let block = format!(
                "{}. [{:?}] {} — {}:{}-{}\n   sig: {}\n   callers ({}): {}\n   callees ({}): {}",
                offset + idx + 1,
                entry.symbol.kind,
                entry.symbol.name,
                entry.symbol.file_path,
                entry.start_line,
                entry.end_line,
                sig_single_line,
                callers.len(),
                callers_summary,
                callees.len(),
                callees_summary
            );

            let block_tokens = count_bpe_tokens(&block);
            // Always emit at least 1 entry so callers make progress; enforce budget on subsequent entries.
            if shown > 0 && used_tokens + block_tokens > max_tokens {
                truncated_by_budget = true;
                break;
            }
            used_tokens += block_tokens;
            shown += 1;
            matched_files.insert(entry.symbol.file_path.clone());
            blocks.push(block);
        }

        let next_offset = offset + shown;
        let header = format!(
            "// Lattice Symbol Search: \"{}\" (showing {}..{} of {})",
            query,
            offset + 1,
            next_offset,
            total
        );
        let mut parts = vec![header];
        parts.extend(blocks);

        if truncated_by_budget {
            parts.push(format!(
                "// Token budget ({max_tokens} tokens) reached; pass offset={next_offset} for remaining results."
            ));
        } else if next_offset < total {
            parts.push(format!(
                "// More results available: pass offset={next_offset} (total={total})"
            ));
        }

        if cross_repo {
            if let Some(url) = gitpunk_url.as_deref() {
                if let Some(cross_section) = Self::query_gitpunk_cross_repo(url, query, limit) {
                    parts.push(cross_section);
                }
            }
        }

        let output = parts.join("\n");
        let raw_tokens: usize = matched_files
            .iter()
            .filter_map(|rel| fs::read_to_string(Self::resolve_path(&root, rel)).ok())
            .map(|src| count_bpe_tokens(src.as_str()))
            .sum();
        let served_tokens = count_bpe_tokens(&output);
        self.record_tool_metric(
            &root,
            "lt_find_symbols",
            query.to_string(),
            raw_tokens,
            served_tokens,
            start.elapsed().as_millis() as u64,
            true,
        );

        Ok(output)
    }

    fn tool_workspace_snapshot(&self, args: &Value) -> Result<String, String> {
        let start = Instant::now();
        let ws_id = args
            .get("workspace_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("Missing or empty required argument `workspace_id`. Pass `workspace_id` to `lt_workspace_snapshot` (e.g. \"dev\").")?;
        let message = args
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("mcp-snapshot");

        let root = self.effective_root(args);
        let store = WorkspaceStore::open(root.join(".lt"))
            .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
        let ws = store
            .record_snapshot(&root, ws_id, message)
            .map_err(|e| format!("Snapshot failed: {e}"))?;

        self.record_tool_metric(
            &root,
            "lt_workspace_snapshot",
            ws_id.to_string(),
            0,
            0,
            start.elapsed().as_millis() as u64,
            false,
        );

        Ok(format!(
            "Snapshot recorded for workspace '{}' (head_tree: {}, head_op: {})",
            ws.workspace_id,
            &ws.head_tree.as_str()[..12],
            &ws.head_op.as_str()[..12]
        ))
    }

    fn tool_get_symbol_skeleton(&self, args: &Value) -> Result<String, String> {
        let start = Instant::now();
        let file_path = args
            .get("file_path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .ok_or("Missing or empty required argument `file_path` for `lt_get_symbol_skeleton`. Call `lt_find_symbols(query: ...)` first to locate the file path instead of using read_file/grep.")?;
        let exported_only = args
            .get("exported_only")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let refresh = args
            .get("refresh")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let root = self.effective_root(args);
        let full_path = Self::resolve_path(&root, file_path);
        let source = fs::read_to_string(&full_path).map_err(|e| {
            format!(
                "Failed to read '{}' ({e}). Call `lt_find_symbols(query: ...)` to discover valid file paths instead of raw read_file/grep.",
                full_path.display()
            )
        })?;
        let lang = detect_language(file_path).unwrap_or(Language::Rust);

        let engine = AstEngine::new();
        let skel = engine
            .extract_skeleton_with_options(file_path, &source, lang, exported_only)
            .map_err(|e| format!("AST extraction failed: {e}"))?;

        let raw_tokens = count_bpe_tokens(&source);
        let skel_tokens = count_bpe_tokens(&skel.skeleton_code);
        let full_output = format!(
            "// Lattice Skeleton: {} ({} symbols | {} -> {} tokens, saved {})\n{}",
            file_path,
            skel.symbols.len(),
            raw_tokens,
            skel_tokens,
            raw_tokens.saturating_sub(skel_tokens),
            skel.skeleton_code
        );
        let cache_key = format!("skeleton:{}:{file_path}:exported={exported_only}", root.display());
        let (output, was_stubbed) = self.apply_reversible_stub(&cache_key, full_output, refresh);
        let served_tokens = if was_stubbed {
            count_bpe_tokens(&output)
        } else {
            skel_tokens
        };

        self.record_tool_metric(
            &root,
            "lt_get_symbol_skeleton",
            file_path.to_string(),
            raw_tokens,
            served_tokens,
            start.elapsed().as_millis() as u64,
            true,
        );

        Ok(output)
    }

    fn tool_workspace_verify(&self, args: &Value) -> Result<String, String> {
        let ws_id = args
            .get("workspace_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("Missing or empty required argument `workspace_id` for `lt_workspace_verify`. Pass `workspace_id` (and optionally `command`) to `lt_workspace_verify`.")?;
        let command = args
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("cargo test --workspace");

        let root = self.effective_root(args);
        let store = WorkspaceStore::open(root.join(".lt"))
            .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
        let backend = LocalCowBackend::new();
        let (gate, res) = verify_workspace(&store, &backend, &root, ws_id, command)
            .map_err(|e| format!("Verification failed: {e}"))?;

        self.record_tool_metric(
            &root,
            "lt_workspace_verify",
            ws_id.to_string(),
            0,
            0,
            gate.duration_ms,
            false,
        );

        if gate.passed {
            Ok(format!(
                "PromotionGate PASSED for '{}' (tree {}, attestation {}, {} ms)",
                gate.workspace_id,
                &gate.tree_hash.as_str()[..12],
                &gate.attestation_hash.as_str()[..12],
                gate.duration_ms
            ))
        } else {
            Err(format!(
                "PromotionGate FAILED for '{}' (exit {}, attestation {})\n{}",
                gate.workspace_id,
                gate.exit_code,
                &gate.attestation_hash.as_str()[..12],
                res.stderr
            ))
        }
    }

    fn tool_get_token_slice(&self, args: &Value) -> Result<String, String> {
        let start = Instant::now();
        let symbol_name = args
            .get("symbol_name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("Missing or empty required argument `symbol_name` for `lt_get_token_slice`. Call `lt_find_symbols(query: ...)` to discover symbol names, then pass `symbol_name` to `lt_get_token_slice`.")?;

        let root = self.effective_root(args);
        if let Some(repo_id) = args
            .get("repo_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(base_url) = Self::resolve_gitpunk_url(args, &root) {
                return Self::fetch_remote_symbol_slice(&base_url, repo_id, symbol_name);
            }
        }
        let file_path: String = match args
            .get("file_path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            Some(p) => p.to_string(),
            None => {
                let store = self.ensure_symbol_index(&root)?;
                let hits = store
                    .find_symbols_by_name(symbol_name)
                    .map_err(|e| format!("Symbol index error: {e}"))?;
                match hits.len() {
                    0 => {
                        return Err(format!(
                            "Symbol '{symbol_name}' not found in persistent index. Call lt_find_symbols(query: \"{symbol_name}\") to search by keyword or partial name."
                        ));
                    }
                    1 => hits[0].symbol.file_path.clone(),
                    n => {
                        let candidates: Vec<String> = hits
                            .iter()
                            .map(|h| {
                                format!("{}:{}-{}", h.symbol.file_path, h.start_line, h.end_line)
                            })
                            .collect();
                        return Err(format!(
                            "Ambiguous symbol '{symbol_name}' found in {n} locations ({}). Pass `file_path` to lt_get_token_slice or call lt_find_symbols(query: \"{symbol_name}\") to inspect callers/callees.",
                            Self::format_truncated_list(&candidates, 5)
                        ));
                    }
                }
            }
        };

        let full_path = Self::resolve_path(&root, &file_path);
        let source = fs::read_to_string(&full_path).map_err(|e| {
            format!(
                "Failed to read '{}' ({e}). Call `lt_find_symbols(query: \"{symbol_name}\")` or omit `file_path` on `lt_get_token_slice` to resolve it from the persistent index.",
                full_path.display()
            )
        })?;
        let lang = detect_language(&file_path).unwrap_or(Language::Rust);

        let workspace_id = args
            .get("workspace_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let max_tokens = args
            .get("max_tokens")
            .and_then(|v| v.as_u64())
            .map(|n| n.clamp(100, 8000) as usize)
            .unwrap_or(2000);

        let store = self.ensure_symbol_index(&root)?;
        let all_symbols = store
            .all_symbols()
            .map_err(|e| format!("Failed to read cached symbols: {e}"))?;
        let file_in_index = all_symbols.iter().any(|s| s.file_path == file_path);

        let slice = if file_in_index {
            let mut workspace_files = BTreeSet::new();
            if let Some(ws_id) = workspace_id {
                if let Ok(ws) = store.get_workspace(ws_id) {
                    if let (Ok(base_files), Ok(head_files)) = (
                        store.flatten_tree_files(&ws.base_tree),
                        store.flatten_tree_files(&ws.head_tree),
                    ) {
                        for (path, hash) in &head_files {
                            if base_files.get(path) != Some(hash) {
                                workspace_files.insert(path.clone());
                            }
                        }
                    }
                }
            }
            let all_edges: Vec<SliceGraphEdge> = store
                .all_edges()
                .map_err(|e| format!("Failed to read cached call edges: {e}"))?
                .into_iter()
                .map(|e| SliceGraphEdge {
                    caller_id: e.caller_id,
                    callee_name: e.callee_name,
                })
                .collect();
            let options = RankedSliceOptions {
                workspace_files,
                token_budget: Some(max_tokens),
                ..RankedSliceOptions::default()
            };
            extract_ranked_token_slice(
                &source,
                &file_path,
                symbol_name,
                &all_symbols,
                &all_edges,
                &options,
            )
        } else {
            let engine = AstEngine::new();
            let corpus = [(file_path.as_str(), source.as_str())];
            extract_token_slice(&engine, &file_path, &source, symbol_name, lang, &corpus)
                .map_err(|e| format!("Slice extraction failed: {e}"))?
        }
        .ok_or_else(|| {
            format!(
                "Symbol '{symbol_name}' not found in '{file_path}'. Call `lt_find_symbols(query: \"{symbol_name}\")` to locate it."
            )
        })?;

        let rendered = format!(
            "// Target: {}::{}\n{}\n\n// Callers: {}\n// Exported Siblings:\n{}",
            file_path,
            symbol_name,
            slice.body,
            if slice.caller_signatures.is_empty() {
                "none".to_string()
            } else {
                slice.caller_signatures.join(", ")
            },
            slice.dependency_signatures.join("\n")
        );

        let refresh = args
            .get("refresh")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let cache_key = format!("slice:{}:{file_path}::{symbol_name}", root.display());
        let (output, _) = self.apply_reversible_stub(&cache_key, rendered, refresh);

        let raw_tokens = count_bpe_tokens(&source);
        let served_tokens = count_bpe_tokens(&output);

        self.record_tool_metric(
            &root,
            "lt_get_token_slice",
            format!("{file_path}::{symbol_name}"),
            raw_tokens,
            served_tokens,
            start.elapsed().as_millis() as u64,
            true,
        );

        Ok(output)
    }

    fn tool_semantic_diff(&self, args: &Value) -> Result<String, String> {
        let start = Instant::now();
        let root = self.effective_root(args);
        let engine = AstEngine::new();
        if let Some(ws_id) = args.get("workspace_id").and_then(|v| v.as_str()) {
            let store = WorkspaceStore::open(root.join(".lt"))
                .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
            let report = store
                .diff_workspace_with_engine(ws_id, &engine)
                .map_err(|e| format!("Semantic diff error: {e}"))?;

            let mut lines = Vec::new();
            for c in &report.changes {
                if c.impacted_callers.is_empty() {
                    lines.push(format!(
                        "{:?} {}::{} ({:?})",
                        c.change, c.file_path, c.name, c.semver_impact
                    ));
                } else {
                    lines.push(format!(
                        "{:?} {}::{} ({:?}) [callers: {}]",
                        c.change,
                        c.file_path,
                        c.name,
                        c.semver_impact,
                        c.impacted_callers.join(", ")
                    ));
                }
            }
            let output = if lines.is_empty() {
                format!("No AST logic mutations in workspace '{ws_id}'")
            } else {
                lines.push(format!("Overall SemVer Impact: {:?}", report.overall_semver));
                lines.join("\n")
            };
            let served_tokens = count_bpe_tokens(&output);
            self.record_tool_metric(
                &root,
                "lt_semantic_diff",
                ws_id.to_string(),
                served_tokens,
                served_tokens,
                start.elapsed().as_millis() as u64,
                false,
            );
            Ok(output)
        } else if let (Some(old_f), Some(new_f)) = (
            args.get("old_file").and_then(|v| v.as_str()),
            args.get("new_file").and_then(|v| v.as_str()),
        ) {
            let old_src = fs::read_to_string(Self::resolve_path(&root, old_f))
                .map_err(|e| format!("Read error: {e}"))?;
            let new_src = fs::read_to_string(Self::resolve_path(&root, new_f))
                .map_err(|e| format!("Read error: {e}"))?;
            let lang = detect_language(new_f).unwrap_or(Language::Rust);
            let corpus = [(new_f, new_src.as_str())];
            let report = semantic_diff_file(&engine, new_f, &old_src, &new_src, lang, &corpus)
                .map_err(|e| e.to_string())?;
            let mut out: Vec<String> = report
                .changes
                .iter()
                .map(|c| {
                    let tag = match c.change {
                        DiffKind::Added => "[ADDED]",
                        DiffKind::Removed => "[REMOVED]",
                        DiffKind::ModifiedSignature => "[MODIFIED SIGNATURE]",
                        DiffKind::ModifiedLogic => "[MODIFIED LOGIC]",
                        DiffKind::Reformatted => "[REFORMATTED]",
                    };
                    format!("{tag} {}::{} ({:?})", c.file_path, c.name, c.semver_impact)
                })
                .collect();
            out.push(format!("Overall SemVer Impact: {:?}", report.overall_semver));
            let output = out.join("\n");
            let raw_tokens = count_bpe_tokens(&new_src);
            let served_tokens = count_bpe_tokens(&output);
            self.record_tool_metric(
                &root,
                "lt_semantic_diff",
                format!("{old_f}..{new_f}"),
                raw_tokens,
                served_tokens,
                start.elapsed().as_millis() as u64,
                false,
            );
            Ok(output)
        } else {
            Err("Missing arguments for `lt_semantic_diff`: provide `workspace_id` or both `old_file` and `new_file` to `lt_semantic_diff`.".to_string())
        }
    }
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(s) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(s, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
