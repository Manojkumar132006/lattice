pub mod telemetry;

use lt_ast::{
    detect_language, extract_ranked_token_slice, extract_token_slice, semantic_diff_file,
    AstEngine, RankedSliceOptions, SliceGraphEdge,
};
use lt_core::{DiffKind, Language, ObjectHash, SemVerImpact};
use lt_sandbox::{verify_workspace, LocalCowBackend};
use lt_store::{hash_bytes, IndexedSymbol, SymbolIndex, WorkspaceStore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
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
                            "message": { "type": "string" }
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
                            "max_tokens": { "type": "integer" }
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
                            "refresh": { "type": "boolean" }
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
                            "refresh": { "type": "boolean" }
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
                            "new_file": { "type": "string" }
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
                            "command": { "type": "string" }
                        },
                        "required": ["workspace_id"]
                    }
                }
            ]
        })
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

    fn resolve_path(&self, rel_or_abs: &str) -> PathBuf {
        let p = Path::new(rel_or_abs);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.repo_root.join(p)
        }
    }

    fn ensure_symbol_index(&self) -> Result<WorkspaceStore, String> {
        let store = WorkspaceStore::open(self.repo_root.join(".lt"))
            .map_err(|e| format!("Failed to open Lattice store: {e}"))?;
        if !SymbolIndex::exists_on_disk(store.lt_root()) {
            store
                .snapshot_directory(&self.repo_root)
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

        let store = self.ensure_symbol_index()?;
        let index = SymbolIndex::load(store.lt_root());

        // Combine exact name matches first, then BM25 lexical hits (deduped by symbol ID).
        let mut seen = BTreeSet::new();
        let mut matches: Vec<IndexedSymbol> = Vec::new();

        for entry in index.find_symbols_by_name(query) {
            if seen.insert(entry.symbol.id.clone()) {
                matches.push(entry);
            }
        }
        for hit in index.search_symbols(query, 100) {
            if seen.insert(hit.entry.symbol.id.clone()) {
                matches.push(hit.entry);
            }
        }

        let total = matches.len();
        if total == 0 || offset >= total {
            let output = if total == 0 {
                format!(
                    "No symbols matched query '{query}'. Try a broader keyword (e.g. function or struct name), or run lt_workspace_snapshot if files were recently added."
                )
            } else {
                format!(
                    "No more symbols at offset {offset} for '{query}' (total matches: {total}). Pass offset=0 to view from the beginning."
                )
            };
            let served_tokens = count_bpe_tokens(&output);
            record_metric(
                &self.repo_root,
                &MetricEvent {
                    tool: "lt_find_symbols".to_string(),
                    target: query.to_string(),
                    raw_tokens: 0,
                    served_tokens,
                    saved_tokens: 0,
                    latency_ms: start.elapsed().as_millis() as u64,
                    schema_hash: Self::tools_schema_hash(),
                    prefix_stable: true,
                    cache_hit_eligible: true,
                },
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
            let callers = index.find_callers(&entry.symbol.name);
            let callees = index.find_callees(&entry.symbol.id);

            let top_callers: Vec<String> = callers
                .iter()
                .take(5)
                .map(|c| format!("{}::{}", c.caller_file, c.caller_name))
                .collect();
            let top_callees: Vec<String> =
                callees.iter().take(5).map(|c| c.callee_name.clone()).collect();

            let callers_summary = if callers.is_empty() {
                "none".to_string()
            } else if callers.len() > 5 {
                format!("{}, ... (+{} more)", top_callers.join(", "), callers.len() - 5)
            } else {
                top_callers.join(", ")
            };

            let callees_summary = if callees.is_empty() {
                "none".to_string()
            } else if callees.len() > 5 {
                format!("{}, ... (+{} more)", top_callees.join(", "), callees.len() - 5)
            } else {
                top_callees.join(", ")
            };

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

        let output = parts.join("\n");
        let raw_tokens: usize = matched_files
            .iter()
            .filter_map(|rel| fs::read_to_string(self.resolve_path(rel)).ok())
            .map(|src| count_bpe_tokens(&src))
            .sum();
        let served_tokens = count_bpe_tokens(&output);
        let saved_tokens = raw_tokens.saturating_sub(served_tokens);

        record_metric(
            &self.repo_root,
            &MetricEvent {
                tool: "lt_find_symbols".to_string(),
                target: query.to_string(),
                raw_tokens,
                served_tokens,
                saved_tokens,
                latency_ms: start.elapsed().as_millis() as u64,
                schema_hash: Self::tools_schema_hash(),
                prefix_stable: true,
                cache_hit_eligible: true,
            },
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
                schema_hash: Self::tools_schema_hash(),
                prefix_stable: true,
                cache_hit_eligible: false,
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

        let full_path = self.resolve_path(file_path);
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
                schema_hash: Self::tools_schema_hash(),
                prefix_stable: true,
                cache_hit_eligible: true,
            },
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
                schema_hash: Self::tools_schema_hash(),
                prefix_stable: true,
                cache_hit_eligible: false,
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
        let symbol_name = args
            .get("symbol_name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("Missing or empty required argument `symbol_name` for `lt_get_token_slice`. Call `lt_find_symbols(query: ...)` to discover symbol names, then pass `symbol_name` to `lt_get_token_slice`.")?;

        let file_path: String = match args
            .get("file_path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            Some(p) => p.to_string(),
            None => {
                let store = self.ensure_symbol_index()?;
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
                            .take(5)
                            .map(|h| {
                                format!("{}:{}-{}", h.symbol.file_path, h.start_line, h.end_line)
                            })
                            .collect();
                        let suffix = if n > 5 {
                            format!(", ... (+{} more)", n - 5)
                        } else {
                            String::new()
                        };
                        return Err(format!(
                            "Ambiguous symbol '{symbol_name}' found in {n} locations ({}{suffix}). Pass `file_path` to lt_get_token_slice or call lt_find_symbols(query: \"{symbol_name}\") to inspect callers/callees.",
                            candidates.join(", ")
                        ));
                    }
                }
            }
        };

        let full_path = self.resolve_path(&file_path);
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
            .map(|n| n.clamp(100, 8000) as usize);

        let slice = if workspace_id.is_some() || max_tokens.is_some() {
            let store = self.ensure_symbol_index()?;
            let index = SymbolIndex::load(store.lt_root());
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
            let all_symbols = index.all_symbols();
            let all_edges: Vec<SliceGraphEdge> = index
                .all_edges()
                .into_iter()
                .map(|e| SliceGraphEdge {
                    caller_id: e.caller_id,
                    callee_name: e.callee_name,
                })
                .collect();
            let options = RankedSliceOptions {
                workspace_files,
                token_budget: max_tokens,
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
            .ok_or_else(|| {
                format!(
                    "Symbol '{symbol_name}' not found in '{file_path}'. Call `lt_find_symbols(query: \"{symbol_name}\")` to locate it."
                )
            })?
        } else {
            let engine = AstEngine::new();
            let corpus = [(file_path.as_str(), source.as_str())];
            extract_token_slice(&engine, &file_path, &source, symbol_name, lang, &corpus)
                .map_err(|e| format!("Slice extraction failed: {e}"))?
                .ok_or_else(|| {
                    format!(
                        "Symbol '{symbol_name}' not found in '{file_path}'. Call `lt_find_symbols(query: \"{symbol_name}\")` to locate it."
                    )
                })?
        };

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
                schema_hash: Self::tools_schema_hash(),
                prefix_stable: true,
                cache_hit_eligible: true,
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
            Err("Missing arguments for `lt_semantic_diff`: provide `workspace_id` or both `old_file` and `new_file` to `lt_semantic_diff`.".to_string())
        }
    }
}
