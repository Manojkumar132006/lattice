pub mod telemetry;

use lt_ast::{detect_language, extract_token_slice, semantic_diff_file, AstEngine};
use lt_core::{DiffKind, Language, ObjectHash, SemVerImpact};
use lt_sandbox::{verify_workspace, LocalCowBackend};
use lt_store::{hash_bytes, WorkspaceStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use telemetry::{count_bpe_tokens, record_metric, MetricEvent};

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
    repo_root: PathBuf,
    /// Tracks previously served outputs (`cache_key -> SHA-256`) so unchanged
    /// repeat calls emit compact reversible stubs (KV prefix-cache preservation).
    served_cache: Mutex<BTreeMap<String, ObjectHash>>,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            repo_root: PathBuf::from("."),
            served_cache: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn with_root(repo_root: impl AsRef<Path>) -> Self {
        Self {
            repo_root: repo_root.as_ref().to_path_buf(),
            served_cache: Mutex::new(BTreeMap::new()),
        }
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

            if let Ok(req) = serde_json::from_str::<JsonRpcRequest>(&line) {
                if let Some(resp) = self.handle_request(req) {
                    let out = serde_json::to_string(&resp).unwrap();
                    writeln!(stdout, "{}", out)?;
                    stdout.flush()?;
                }
            }
        }
        Ok(())
    }

    pub fn handle_request(&self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        match req.method.as_str() {
            "notifications/initialized" => None,
            "ping" => Some(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: Some(json!({})),
                error: None,
            }),
            "initialize" => Some(JsonRpcResponse {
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
            }),
            "tools/list" => Some(JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: Some(json!({
                    "tools": [
                        {
                            "name": "lt_workspace_snapshot",
                            "description": "IMPORTANT: Call this BEFORE making code edits in an AgentWorkspace to record a clean baseline snapshot in the Operation Log.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "workspace_id": { "type": "string" },
                                    "message": { "type": "string" }
                                },
                                "required": ["workspace_id"]
                            }
                        },
                        {
                            "name": "lt_get_symbol_skeleton",
                            "description": "Extracts high-density symbol skeletons from a source file, stripping bodies to minimize tokens. Returns a reversible stub when unchanged unless refresh=true.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "file_path": { "type": "string" },
                                    "exported_only": { "type": "boolean" },
                                    "refresh": { "type": "boolean" }
                                },
                                "required": ["file_path"]
                            }
                        },
                        {
                            "name": "lt_get_token_slice",
                            "description": "Extracts a targeted token slice containing one symbol's body, its callers, and exported file signatures. Returns a reversible stub when unchanged unless refresh=true.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "file_path": { "type": "string" },
                                    "symbol_name": { "type": "string" },
                                    "refresh": { "type": "boolean" }
                                },
                                "required": ["file_path", "symbol_name"]
                            }
                        },
                        {
                            "name": "lt_semantic_diff",
                            "description": "Returns symbol-level AST logic diffs, SemVer impact, and caller blast radius.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "workspace_id": { "type": "string" },
                                    "old_file": { "type": "string" },
                                    "new_file": { "type": "string" }
                                }
                            }
                        },
                        {
                            "name": "lt_workspace_verify",
                            "description": "Verifies an AgentWorkspace inside an isolated CoW sandbox and records a cryptographic PromotionGate in the Operation Log.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "workspace_id": { "type": "string" },
                                    "command": { "type": "string" }
                                },
                                "required": ["workspace_id"]
                            }
                        }
                    ]
                })),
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

    fn resolve_path(&self, rel_or_abs: &str) -> PathBuf {
        let p = Path::new(rel_or_abs);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.repo_root.join(p)
        }
    }

    fn tool_workspace_snapshot(&self, args: &Value) -> Result<String, String> {
        let start = Instant::now();
        let ws_id = args
            .get("workspace_id")
            .and_then(|v| v.as_str())
            .ok_or("Missing required argument: workspace_id")?;
        let message = args
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("mcp-snapshot");

        let store = WorkspaceStore::open(self.repo_root.join(".lt"))
            .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
        let ws = store
            .record_snapshot(&self.repo_root, ws_id, message)
            .map_err(|e| format!("Snapshot failed: {e}"))?;

        record_metric(
            &self.repo_root,
            &MetricEvent {
                tool: "lt_workspace_snapshot".to_string(),
                target: ws_id.to_string(),
                raw_tokens: 0,
                served_tokens: 0,
                saved_tokens: 0,
                latency_ms: start.elapsed().as_millis() as u64,
            },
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
            .ok_or("Missing required argument: file_path")?;
        let exported_only = args
            .get("exported_only")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let refresh = args
            .get("refresh")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let full_path = self.resolve_path(file_path);
        let source = fs::read_to_string(&full_path)
            .map_err(|e| format!("Failed to read '{}': {e}", full_path.display()))?;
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
        let cache_key = format!("skeleton:{file_path}:exported={exported_only}");
        let (output, was_stubbed) = self.apply_reversible_stub(&cache_key, full_output, refresh);
        let served_tokens = if was_stubbed {
            count_bpe_tokens(&output)
        } else {
            skel_tokens
        };
        let saved_tokens = raw_tokens.saturating_sub(served_tokens);

        record_metric(
            &self.repo_root,
            &MetricEvent {
                tool: "lt_get_symbol_skeleton".to_string(),
                target: file_path.to_string(),
                raw_tokens,
                served_tokens,
                saved_tokens,
                latency_ms: start.elapsed().as_millis() as u64,
            },
        );

        Ok(output)
    }

    fn tool_workspace_verify(&self, args: &Value) -> Result<String, String> {
        let ws_id = args
            .get("workspace_id")
            .and_then(|v| v.as_str())
            .ok_or("Missing required argument: workspace_id")?;
        let command = args
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("cargo test --workspace");

        let store = WorkspaceStore::open(self.repo_root.join(".lt"))
            .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
        let backend = LocalCowBackend::new();
        let (gate, res) = verify_workspace(&store, &backend, &self.repo_root, ws_id, command)
            .map_err(|e| format!("Verification failed: {e}"))?;

        record_metric(
            &self.repo_root,
            &MetricEvent {
                tool: "lt_workspace_verify".to_string(),
                target: ws_id.to_string(),
                raw_tokens: 0,
                served_tokens: 0,
                saved_tokens: 0,
                latency_ms: gate.duration_ms,
            },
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
        let file_path = args
            .get("file_path")
            .and_then(|v| v.as_str())
            .ok_or("Missing required argument: file_path")?;
        let symbol_name = args
            .get("symbol_name")
            .and_then(|v| v.as_str())
            .ok_or("Missing required argument: symbol_name")?;

        let full_path = self.resolve_path(file_path);
        let source = fs::read_to_string(&full_path)
            .map_err(|e| format!("Failed to read '{}': {e}", full_path.display()))?;
        let lang = detect_language(file_path).unwrap_or(Language::Rust);

        let engine = AstEngine::new();
        let corpus = [(file_path, source.as_str())];
        let slice = extract_token_slice(&engine, file_path, &source, symbol_name, lang, &corpus)
            .map_err(|e| format!("Slice extraction failed: {e}"))?
            .ok_or_else(|| format!("Symbol '{symbol_name}' not found in '{file_path}'"))?;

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
        let cache_key = format!("slice:{file_path}::{symbol_name}");
        let (output, _) = self.apply_reversible_stub(&cache_key, rendered, refresh);

        let raw_tokens = count_bpe_tokens(&source);
        let served_tokens = count_bpe_tokens(&output);
        let saved_tokens = raw_tokens.saturating_sub(served_tokens);

        record_metric(
            &self.repo_root,
            &MetricEvent {
                tool: "lt_get_token_slice".to_string(),
                target: format!("{file_path}::{symbol_name}"),
                raw_tokens,
                served_tokens,
                saved_tokens,
                latency_ms: start.elapsed().as_millis() as u64,
            },
        );

        Ok(output)
    }

    fn tool_semantic_diff(&self, args: &Value) -> Result<String, String> {
        let engine = AstEngine::new();
        if let Some(ws_id) = args.get("workspace_id").and_then(|v| v.as_str()) {
            let store = WorkspaceStore::open(self.repo_root.join(".lt"))
                .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
            let ws = store
                .get_workspace(ws_id)
                .map_err(|e| format!("Workspace error: {e}"))?;
            let base_files = store
                .flatten_tree_files(&ws.base_tree)
                .map_err(|e| format!("Tree error: {e}"))?;
            let head_files = store
                .flatten_tree_files(&ws.head_tree)
                .map_err(|e| format!("Tree error: {e}"))?;

            let mut all_paths = BTreeSet::new();
            all_paths.extend(base_files.keys().cloned());
            all_paths.extend(head_files.keys().cloned());

            let mut lines = Vec::new();
            let mut overall = SemVerImpact::None;
            for path in all_paths {
                let Some(lang) = detect_language(&path) else {
                    continue;
                };
                if base_files.get(&path) == head_files.get(&path) {
                    continue;
                }
                let old_src = match base_files.get(&path) {
                    Some(h) => String::from_utf8_lossy(
                        &store.cas().get(h).map_err(|e| e.to_string())?,
                    )
                    .to_string(),
                    None => String::new(),
                };
                let new_src = match head_files.get(&path) {
                    Some(h) => String::from_utf8_lossy(
                        &store.cas().get(h).map_err(|e| e.to_string())?,
                    )
                    .to_string(),
                    None => String::new(),
                };
                let corpus = [(path.as_str(), new_src.as_str())];
                let report = semantic_diff_file(&engine, &path, &old_src, &new_src, lang, &corpus)
                    .map_err(|e| e.to_string())?;
                overall = overall.max(report.overall_semver);
                for c in report.changes {
                    lines.push(format!("{:?} {}::{} ({:?})", c.change, c.file_path, c.name, c.semver_impact));
                }
            }
            if lines.is_empty() {
                return Ok(format!("No AST logic mutations in workspace '{ws_id}'"));
            }
            lines.push(format!("Overall SemVer Impact: {:?}", overall));
            Ok(lines.join("\n"))
        } else if let (Some(old_f), Some(new_f)) = (
            args.get("old_file").and_then(|v| v.as_str()),
            args.get("new_file").and_then(|v| v.as_str()),
        ) {
            let old_src = fs::read_to_string(self.resolve_path(old_f))
                .map_err(|e| format!("Read error: {e}"))?;
            let new_src = fs::read_to_string(self.resolve_path(new_f))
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
            Ok(out.join("\n"))
        } else {
            Err("Provide either `workspace_id` or `old_file` + `new_file`".to_string())
        }
    }
}
