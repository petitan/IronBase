//! The MCP protocol layer on the official Rust SDK (`rmcp`).
//!
//! `rmcp` owns the protocol: JSON-RPC framing, the lifecycle (the
//! `initialize` handshake up to 2025-11-25, per-request `_meta` from
//! 2026-07-28), version negotiation, cancellation and the result shape of
//! each version. This handler only maps the four MCP features to the
//! server's own functions: tools ([`dispatch_tool`]), prompts and
//! resources. The tool names, arguments and result texts do not change.

use crate::{
    dispatch_tool, get_prompt_content, get_prompts_list, get_resources_list,
    get_tools_list_filtered, read_resource, EmbeddingManager, IronBaseAdapter, JobManager, VERSION,
};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, Implementation, ListPromptsResult, ListResourcesResult,
    ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse,
    ReadResourceResult, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Name the server reports in `serverInfo`
pub const SERVER_NAME: &str = "ironbase-mcp";

/// The MCP server of one connection
#[derive(Clone)]
pub struct IronBaseMcp {
    adapter: Arc<IronBaseAdapter>,
    embedding_manager: Option<Arc<EmbeddingManager>>,
    job_manager: Option<Arc<JobManager>>,
    /// Whether the `admin_*` tools are listed (stdio: unless
    /// `MCP_STDIO_RESTRICT_TOOLS` is set)
    show_admin_tools: bool,
}

impl IronBaseMcp {
    /// The server of the stdio transport: the local process that started
    /// it, which calls the tools directly
    pub fn stdio(
        adapter: Arc<IronBaseAdapter>,
        embedding_manager: Option<Arc<EmbeddingManager>>,
        job_manager: Option<Arc<JobManager>>,
        show_admin_tools: bool,
    ) -> Self {
        Self {
            adapter,
            embedding_manager,
            job_manager,
            show_admin_tools,
        }
    }

    /// Whether `MCP_STDIO_RESTRICT_TOOLS` hides the `admin_*` tools in stdio mode
    pub fn stdio_restricts_admin_tools() -> bool {
        std::env::var("MCP_STDIO_RESTRICT_TOOLS")
            .map(|v| !v.is_empty() && v != "0" && v.to_lowercase() != "false")
            .unwrap_or(false)
    }
}

/// One of the server's JSON lists (`{"tools": [...]}`, …) as the SDK type
fn sdk_value<T: DeserializeOwned>(value: Value, what: &str) -> Result<T, ErrorData> {
    serde_json::from_value(value)
        .map_err(|e| ErrorData::internal_error(format!("Invalid {what}: {e}"), None))
}

/// The text block of a tool result: the pretty-printed JSON, as before
fn tool_result_text(result: &Value) -> String {
    serde_json::to_string_pretty(result).unwrap_or_else(|_| "{}".to_string())
}

impl ServerHandler for IronBaseMcp {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .enable_resources_list_changed()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new(SERVER_NAME, VERSION))
            .with_instructions(crate::http_server::get_server_instructions())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        sdk_value(get_tools_list_filtered(self.show_admin_tools), "tool list")
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = request
            .arguments
            .map(Value::Object)
            .unwrap_or_else(|| Value::Object(Default::default()));
        // A `notifications/cancelled` cancels the token: the tool sees it
        // through the cooperative cancel flag
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let watcher = {
            let flag = cancel_flag.clone();
            let token = context.ct.clone();
            tokio::spawn(async move {
                token.cancelled().await;
                flag.store(true, Ordering::Relaxed);
            })
        };
        let server = self.clone();
        let name = request.name.to_string();
        let outcome = tokio::task::spawn_blocking(move || {
            dispatch_tool(
                &name,
                arguments,
                &server.adapter,
                None,
                None,
                None,
                Some(cancel_flag),
                &server.embedding_manager,
                &server.job_manager,
            )
        })
        .await;
        watcher.abort();
        let result = match outcome {
            Ok(Ok(result)) => {
                CallToolResult::success(vec![ContentBlock::text(tool_result_text(&result))])
            }
            // A tool error is a result with isError, not a JSON-RPC error
            Ok(Err(e)) => CallToolResult::error(vec![ContentBlock::text(format!(
                "[Error {}] {}",
                e.code.code(),
                e
            ))]),
            Err(e) => {
                return Err(ErrorData::internal_error(
                    format!("Tool task failed: {e}"),
                    None,
                ))
            }
        };
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        sdk_value(get_prompts_list(), "prompt list")
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        let arguments = request
            .arguments
            .map(Value::Object)
            .unwrap_or_else(|| Value::Object(Default::default()));
        match get_prompt_content(&request.name, &arguments) {
            Some(content) => Ok(sdk_value::<GetPromptResult>(content, "prompt")?.into()),
            None => Err(ErrorData::invalid_params(
                format!("Prompt '{}' not found", request.name),
                None,
            )),
        }
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        sdk_value(get_resources_list(&self.adapter), "resource list")
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        match read_resource(&self.adapter, &request.uri) {
            Ok(content) => Ok(sdk_value::<ReadResourceResult>(content, "resource")?.into()),
            Err(e) => Err(ErrorData::invalid_params(e, None)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::pbt::{random_request, tool_names, Gen};
    use serde_json::json;
    use tokio::io::{
        AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines, ReadHalf, WriteHalf,
    };

    /// The keys a 2026-07-28 request carries in `_meta` instead of a handshake
    fn meta_2026() -> Value {
        json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {},
            "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "0"}
        })
    }

    /// A raw JSON-RPC client of one server session, over an in-memory pipe
    struct Client {
        writer: WriteHalf<DuplexStream>,
        lines: Lines<BufReader<ReadHalf<DuplexStream>>>,
        _dir: tempfile::TempDir,
    }

    impl Client {
        async fn start() -> Self {
            use rmcp::ServiceExt;
            let dir = tempfile::tempdir().unwrap();
            let adapter = Arc::new(IronBaseAdapter::new(dir.path().join("m.mlite")).unwrap());
            adapter
                .insert_one("users", json!({"name": "a", "n": 1}))
                .unwrap();
            let (client_end, server_end) = tokio::io::duplex(1 << 20);
            let server = IronBaseMcp::stdio(adapter, None, None, true);
            tokio::spawn(async move {
                if let Ok(session) = server.serve(server_end).await {
                    let _ = session.waiting().await;
                }
            });
            let (read, writer) = tokio::io::split(client_end);
            Self {
                writer,
                lines: BufReader::new(read).lines(),
                _dir: dir,
            }
        }

        async fn send(&mut self, message: &Value) {
            let mut line = serde_json::to_string(message).unwrap();
            line.push('\n');
            self.writer.write_all(line.as_bytes()).await.unwrap();
        }

        /// The messages up to and including the answer to `id`
        async fn until(&mut self, id: &Value) -> Vec<Value> {
            self.until_all(|seen| seen.iter().any(|m| &m["id"] == id))
                .await
        }

        /// The messages until `done` holds for them
        async fn until_all(&mut self, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
            let mut seen = Vec::new();
            loop {
                let line = tokio::time::timeout(
                    std::time::Duration::from_secs(30),
                    self.lines.next_line(),
                )
                .await
                .expect("answer in time")
                .unwrap()
                .expect("session open");
                seen.push(serde_json::from_str(&line).unwrap());
                if done(&seen) {
                    return seen;
                }
            }
        }

        async fn call(&mut self, message: Value) -> Value {
            let id = message["id"].clone();
            self.send(&message).await;
            self.until(&id).await.pop().unwrap()
        }

        /// The handshake of the protocol versions before 2026-07-28
        async fn initialize(&mut self, version: &str) -> Value {
            let answer = self
                .call(
                    json!({"jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {
                    "protocolVersion": version, "capabilities": {},
                    "clientInfo": {"name": "test", "version": "0"}}}),
                )
                .await;
            self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                .await;
            answer
        }
    }

    /// The text of a tool result
    fn text(answer: &Value) -> &str {
        answer["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{answer}"))
    }

    /// Every protocol version with a handshake negotiates to itself, and
    /// tools, prompts and resources answer as before: a tool result is the
    /// pretty-printed JSON, a tool error a result with isError
    #[tokio::test]
    async fn test_handshake_versions_and_features() {
        for version in ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"] {
            let mut client = Client::start().await;
            let init = client.initialize(version).await;
            assert_eq!(init["result"]["protocolVersion"], version, "{init}");
            assert_eq!(init["result"]["serverInfo"]["name"], SERVER_NAME);
            assert_eq!(init["result"]["serverInfo"]["version"], VERSION);

            let count = client
                .call(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": "count", "arguments": {"collection": "users"}}}))
                .await;
            let result: Value = serde_json::from_str(text(&count)).unwrap();
            assert_eq!(result["count"], 1, "{count}");
            assert_eq!(count["result"]["isError"], false);
            assert!(count["result"].get("resultType").is_none(), "{count}");

            let missing = client
                .call(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": {"name": "count", "arguments": {"collection": "nope"}}}))
                .await;
            assert_eq!(missing["result"]["isError"], true, "{missing}");
            assert!(text(&missing).starts_with("[Error "), "{missing}");

            let tools = client
                .call(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}))
                .await;
            let names: Vec<&str> = tools["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|t| t["name"].as_str())
                .collect();
            assert_eq!(
                names.len(),
                tool_names().len() + 1,
                "every tool, db_compact too"
            );
            assert!(names.contains(&"admin_collection_list"));

            let prompt = client
                .call(json!({"jsonrpc": "2.0", "id": 4, "method": "prompts/get",
                    "params": {"name": "best-practices"}}))
                .await;
            assert!(prompt["result"]["messages"].is_array(), "{prompt}");
            let unknown = client
                .call(json!({"jsonrpc": "2.0", "id": 5, "method": "prompts/get",
                    "params": {"name": "nope"}}))
                .await;
            assert_eq!(unknown["error"]["code"], -32602, "{unknown}");

            let resources = client
                .call(
                    json!({"jsonrpc": "2.0", "id": 6, "method": "resources/read",
                    "params": {"uri": "ironbase://stats"}}),
                )
                .await;
            assert!(resources["result"]["contents"].is_array(), "{resources}");
        }
    }

    /// 2026-07-28: no handshake; each request carries the version in
    /// `_meta`, and every result its `resultType`
    #[tokio::test]
    async fn test_protocol_2026_07_28_without_handshake() {
        let mut client = Client::start().await;
        let discover = client
            .call(
                json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover",
                "params": {"_meta": meta_2026()}}),
            )
            .await;
        let versions = discover["result"]["supportedVersions"].as_array().unwrap();
        assert!(versions.contains(&json!("2026-07-28")), "{discover}");
        assert!(versions.contains(&json!("2024-11-05")), "{discover}");

        let count = client
            .call(
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                "name": "count", "arguments": {"collection": "users"}, "_meta": meta_2026()}}),
            )
            .await;
        assert_eq!(count["result"]["resultType"], "complete", "{count}");
        let result: Value = serde_json::from_str(text(&count)).unwrap();
        assert_eq!(result["count"], 1);
    }

    /// The tools hidden by `MCP_STDIO_RESTRICT_TOOLS` are not listed
    #[tokio::test]
    async fn test_restricted_stdio_hides_admin_tools() {
        use rmcp::ServiceExt;
        let dir = tempfile::tempdir().unwrap();
        let adapter = Arc::new(IronBaseAdapter::new(dir.path().join("r.mlite")).unwrap());
        let (client_end, server_end) = tokio::io::duplex(1 << 20);
        tokio::spawn(async move {
            if let Ok(session) = IronBaseMcp::stdio(adapter, None, None, false)
                .serve(server_end)
                .await
            {
                let _ = session.waiting().await;
            }
        });
        let (read, writer) = tokio::io::split(client_end);
        let mut client = Client {
            writer,
            lines: BufReader::new(read).lines(),
            _dir: dir,
        };
        client.initialize("2025-06-18").await;
        let tools = client
            .call(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
            .await;
        let listed = tools["result"]["tools"].to_string();
        assert!(!listed.contains("admin_collection_list"), "{listed}");
        assert!(listed.contains("\"find\""));
    }

    /// P8: no random request ends the session; a request with a number or
    /// string id gets exactly one answer with that id (a result or an error)
    #[tokio::test]
    async fn test_any_request_gets_a_jsonrpc_answer_with_its_id() {
        let tools = tool_names();
        let mut client = Client::start().await;
        client.initialize("2025-06-18").await;
        let mut gen = Gen(0x5851_f42d_4c95_7f2d);
        for case in 0..crate::transport::pbt::cases() {
            let request = random_request(&mut gen, &tools);
            let mut message = json!({"jsonrpc": "2.0", "method": request.method,
                "params": request.params});
            if let Some(id) = &request.id {
                message["id"] = id.clone();
            }
            client.send(&message).await;
            // A ping after it: its answer proves the session survived
            let ping = json!(format!("ping-{case}"));
            client
                .send(&json!({"jsonrpc": "2.0", "id": ping, "method": "ping"}))
                .await;
            let keyed = matches!(&request.id, Some(Value::Number(_) | Value::String(_)));
            // Requests run concurrently: the ping may be answered first
            let seen = client
                .until_all(|seen| {
                    seen.iter().any(|m| m["id"] == ping)
                        && (!keyed
                            || seen.iter().any(|m| {
                                request.id.as_ref() == Some(&m["id"])
                                    || (m["error"]["code"] == -32600 && m.get("id").is_none())
                            }))
                })
                .await;
            let answers: Vec<&Value> = seen
                .iter()
                .filter(|m| keyed && request.id.as_ref() == Some(&m["id"]))
                .collect();
            let shown = format!("case {case}: {message}");
            assert!(answers.len() <= 1, "{shown}: {seen:?}");
            if keyed {
                // Its own answer (a result or an error), or, for a message
                // rmcp cannot read as a typed request (params of another
                // shape), an id-less "Invalid request"
                match answers.first() {
                    Some(answer) => {
                        assert_eq!(answer["jsonrpc"], "2.0", "{shown}");
                        assert!(
                            answer.get("result").is_some() != answer.get("error").is_some(),
                            "{shown}: {answer}"
                        );
                    }
                    None => assert!(
                        seen.iter()
                            .any(|m| m["error"]["code"] == -32600 && m.get("id").is_none()),
                        "{shown}: {seen:?}"
                    ),
                }
            }
        }
    }
}
