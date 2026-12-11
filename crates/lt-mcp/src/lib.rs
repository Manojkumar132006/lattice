use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::{self, BufRead, Write};

#[derive(Debug, Serialize, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Option<serde_json::Value>,
    pub method: String,
    pub params: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<serde_json::Value>,
}

pub struct McpServer;

impl McpServer {
    pub fn new() -> Self {
        Self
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
                let resp = self.handle_request(req);
                let out = serde_json::to_string(&resp).unwrap();
                writeln!(stdout, "{}", out)?;
                stdout.flush()?;
            }
        }
        Ok(())
    }

    fn handle_request(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        match req.method.as_str() {
            "initialize" => JsonRpcResponse {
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
            },
            "tools/list" => JsonRpcResponse {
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
                            "description": "Extracts high-density symbol skeletons from a source file, stripping bodies to minimize tokens.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "file_path": { "type": "string" }
                                },
                                "required": ["file_path"]
                            }
                        },
                        {
                            "name": "lt_semantic_diff",
                            "description": "Returns token-level AST logic diffs without whitespace/formatting churn.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "symbol_id": { "type": "string" }
                                }
                            }
                        }
                    ]
                })),
                error: None,
            },
            _ => JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: req.id,
                result: None,
                error: Some(json!({
                    "code": -32601,
                    "message": format!("Method not found: {}", req.method)
                })),
            },
        }
    }
}
