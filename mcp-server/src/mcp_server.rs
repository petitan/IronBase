//! The MCP protocol layer on the official Rust SDK (`rmcp`).
//!
//! `rmcp` owns the protocol: JSON-RPC framing, the lifecycle (the
//! `initialize` handshake up to 2025-11-25, per-request `_meta` from
//! 2026-07-28), version negotiation, cancellation, the transports (stdio,
//! Streamable HTTP) and the result shape of each version. This handler only
//! maps the four MCP features to the server's own functions: tools,
//! prompts and resources. The tool names, arguments and result texts do not
//! change.
//!
//! Two backends:
//! - **local** (stdio): the process that started the server; tools are
//!   dispatched directly ([`dispatch_tool`]);
//! - **service** (HTTP): every call goes through [`IronBaseService`], which
//!   checks the API key, the localhost-only tools and the ACL of the caller
//!   (its address and key, from the HTTP request), and each tool runs under
//!   the configured time limit.

use crate::acl::CallerContext;
use crate::{
    dispatch_tool, get_prompt_content, get_prompts_list, get_resources_list,
    get_tools_list_filtered, read_resource, EmbeddingManager, IronBaseAdapter, IronBaseService,
    JobManager, ServiceContext, ToolRequest, ToolResult, VERSION,
};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorCode,
    GetPromptRequestParams, GetPromptResponse, GetPromptResult, Implementation, ListPromptsResult,
    ListResourcesResult, ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams,
    ReadResourceResponse, ReadResourceResult, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Name the server reports in `serverInfo`
pub const SERVER_NAME: &str = "ironbase-mcp";

/// JSON-RPC code of a request the caller may not make (API key, ACL)
const ACCESS_DENIED: i32 = -32001;
/// JSON-RPC code of a tool that ran out of time
const TIMEOUT: i32 = -32008;

/// The MCP server of one connection (stdio) or of every HTTP request
#[derive(Clone)]
pub struct IronBaseMcp {
    backend: Backend,
}

#[derive(Clone)]
enum Backend {
    Local {
        adapter: Arc<IronBaseAdapter>,
        embedding_manager: Option<Arc<EmbeddingManager>>,
        job_manager: Option<Arc<JobManager>>,
        /// Whether the `admin_*` tools are listed (stdio: unless
        /// `MCP_STDIO_RESTRICT_TOOLS` is set)
        show_admin_tools: bool,
    },
    Service {
        service: Arc<IronBaseService>,
        /// The global tool time limit (`tool_timeout_secs`); a tool's own
        /// default may be shorter, index builds have none
        tool_timeout: Duration,
    },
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
            backend: Backend::Local {
                adapter,
                embedding_manager,
                job_manager,
                show_admin_tools,
            },
        }
    }

    /// The server of the HTTP transport: every call is authorized by the
    /// service for the caller of the HTTP request
    pub fn http(service: Arc<IronBaseService>, tool_timeout: Duration) -> Self {
        Self {
            backend: Backend::Service {
                service,
                tool_timeout,
            },
        }
    }

    /// Whether `MCP_STDIO_RESTRICT_TOOLS` hides the `admin_*` tools in stdio mode
    pub fn stdio_restricts_admin_tools() -> bool {
        std::env::var("MCP_STDIO_RESTRICT_TOOLS")
            .map(|v| !v.is_empty() && v != "0" && v.to_lowercase() != "false")
            .unwrap_or(false)
    }

    fn adapter(&self) -> &Arc<IronBaseAdapter> {
        match &self.backend {
            Backend::Local { adapter, .. } => adapter,
            Backend::Service { service, .. } => service.adapter(),
        }
    }
}

/// The caller of an HTTP request: its address and API key. The key comes
/// from `Authorization: Bearer …`, else from the tool's `api_key` argument.
/// `None` outside HTTP.
fn http_caller(
    context: &RequestContext<RoleServer>,
    arguments: Option<&Value>,
) -> Option<(Option<SocketAddr>, Option<String>)> {
    let parts = context.extensions.get::<axum::http::request::Parts>()?;
    let remote = parts
        .extensions
        .get::<axum::extract::ConnectInfo<SocketAddr>>()
        .map(|info| info.0);
    let bearer = parts
        .headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.get(..7)
                .filter(|prefix| prefix.eq_ignore_ascii_case("bearer "))
                .map(|_| v[7..].to_string())
        });
    let key = bearer.or_else(|| {
        arguments
            .and_then(|a| a.get("api_key"))
            .and_then(|k| k.as_str())
            .map(String::from)
    });
    Some((remote, key))
}

/// The service context of an HTTP request (resources: no time limit)
fn http_context(context: &RequestContext<RoleServer>) -> ServiceContext {
    let (remote, key) = http_caller(context, None).unwrap_or((None, None));
    ServiceContext::new(CallerContext::new(remote, key), true, None)
}

fn is_localhost(remote: Option<SocketAddr>) -> bool {
    remote.is_some_and(|addr| {
        crate::InterfaceType::from_socket_addr(addr) == crate::InterfaceType::Localhost
    })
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

/// A tool error: a result with isError, not a JSON-RPC error
fn tool_error(text: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(text)])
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
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        // Only a localhost caller sees the admin_* tools
        let show_admin_tools = match &self.backend {
            Backend::Local {
                show_admin_tools, ..
            } => *show_admin_tools,
            Backend::Service { .. } => {
                is_localhost(http_caller(&context, None).and_then(|(remote, _)| remote))
            }
        };
        sdk_value(get_tools_list_filtered(show_admin_tools), "tool list")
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
        let name = request.name.to_string();
        // A cancellation (`notifications/cancelled`, or an HTTP client that
        // goes away) cancels the token: the tool sees it through the
        // cooperative cancel flag
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let watcher = {
            let flag = cancel_flag.clone();
            let token = context.ct.clone();
            tokio::spawn(async move {
                token.cancelled().await;
                flag.store(true, Ordering::Relaxed);
            })
        };
        let result = match &self.backend {
            Backend::Local {
                adapter,
                embedding_manager,
                job_manager,
                ..
            } => {
                let (adapter, embedding_manager, job_manager) = (
                    adapter.clone(),
                    embedding_manager.clone(),
                    job_manager.clone(),
                );
                let flag = cancel_flag.clone();
                let outcome = tokio::task::spawn_blocking(move || {
                    dispatch_tool(
                        &name,
                        arguments,
                        &adapter,
                        None,
                        None,
                        None,
                        Some(flag),
                        &embedding_manager,
                        &job_manager,
                    )
                })
                .await;
                match outcome {
                    Ok(Ok(result)) => {
                        CallToolResult::success(vec![ContentBlock::text(tool_result_text(&result))])
                    }
                    Ok(Err(e)) => tool_error(format!("[Error {}] {}", e.code.code(), e)),
                    Err(e) => {
                        watcher.abort();
                        return Err(ErrorData::internal_error(
                            format!("Tool task failed: {e}"),
                            None,
                        ));
                    }
                }
            }
            Backend::Service {
                service,
                tool_timeout,
            } => {
                let (remote, key) = http_caller(&context, Some(&arguments)).unwrap_or((None, None));
                let outcome = run_service_tool(
                    service.clone(),
                    *tool_timeout,
                    name,
                    arguments,
                    remote,
                    key,
                    cancel_flag.clone(),
                )
                .await;
                match outcome {
                    Ok(result) => result,
                    Err(error) => {
                        watcher.abort();
                        return Err(error);
                    }
                }
            }
        };
        watcher.abort();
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
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        // It names every visible collection: the same checks as collection_list
        if let Backend::Service { service, .. } = &self.backend {
            service
                .authorize_resource_list(&http_context(&context))
                .map_err(|msg| ErrorData::new(ErrorCode(ACCESS_DENIED), msg, None))?;
        }
        sdk_value(get_resources_list(self.adapter()), "resource list")
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        // Same API-key, localhost and ACL checks as the equivalent tool
        if let Backend::Service { service, .. } = &self.backend {
            service
                .authorize_resource(&http_context(&context), &request.uri)
                .map_err(|msg| ErrorData::new(ErrorCode(ACCESS_DENIED), msg, None))?;
        }
        match read_resource(self.adapter(), &request.uri) {
            Ok(content) => Ok(sdk_value::<ReadResourceResult>(content, "resource")?.into()),
            Err(e) => Err(ErrorData::invalid_params(e, None)),
        }
    }
}

/// One tool call through the service, under its time limit: the global
/// `tool_timeout`, or the tool's shorter default; index builds have none
/// (only a cancellation stops them). The thread-local execution context
/// carries the deadline and the cancel flag to the long operations.
async fn run_service_tool(
    service: Arc<IronBaseService>,
    tool_timeout: Duration,
    name: String,
    arguments: Value,
    remote: Option<SocketAddr>,
    key: Option<String>,
    cancel_flag: Arc<AtomicBool>,
) -> Result<CallToolResult, ErrorData> {
    let started = Instant::now();
    let timeout = crate::timeout::effective_timeout_option(tool_timeout.as_millis() as u64, &name);
    let deadline = timeout.map(|t| started + t);
    tracing::info!(
        tool = %name,
        timeout = %timeout.map_or("unlimited".to_string(), |t| format!("{}s", t.as_secs())),
        remote = ?remote,
        "Request started"
    );
    let tool = name.clone();
    let flag = cancel_flag.clone();
    let mut task = tokio::task::spawn_blocking(move || {
        let execution = crate::execution::ExecutionContext::new(deadline, Some(flag.clone()));
        let _guard = crate::execution::set_execution_context(execution);
        let caller = CallerContext::new(remote, key);
        let ctx = ServiceContext::with_cancel_flag(caller, true, deadline, flag);
        service.execute_tool(&ctx, &ToolRequest::new(&tool, arguments))
    });
    let joined = match timeout {
        Some(limit) => tokio::select! {
            joined = &mut task => Some(joined),
            _ = tokio::time::sleep(limit) => None,
        },
        None => Some((&mut task).await),
    };
    let elapsed_ms = started.elapsed().as_millis();
    match joined {
        Some(Ok(outcome)) => {
            tracing::info!(tool = %name, elapsed_ms, status = if outcome.is_success() { "success" } else { "error" }, "Request completed");
            Ok(match outcome {
                ToolResult::Success(result) => {
                    CallToolResult::success(vec![ContentBlock::text(tool_result_text(&result))])
                }
                ToolResult::Error { code, message } => {
                    tool_error(format!("[Error {}] {}", code, message))
                }
                ToolResult::AccessDenied(message) => tool_error(message),
            })
        }
        Some(Err(e)) => {
            // A panicking tool: the details stay in the log
            tracing::error!(tool = %name, elapsed_ms, status = "panic", "Tool task failed: {}", e);
            Err(ErrorData::internal_error("Internal server error", None))
        }
        None => {
            // Out of time: signal the tool, and wait for it to stop
            cancel_flag.store(true, Ordering::SeqCst);
            task.abort();
            let _ = task.await;
            let message = format!(
                "Operation timed out after {} seconds. Tool: '{}'. \
                Solutions: 1) Add 'limit' to your query, 2) Use an indexed field in your filter, \
                3) Increase tool_timeout_secs in config.toml (or use faster tool).",
                started.elapsed().as_secs(),
                name
            );
            tracing::error!(tool = %name, elapsed_ms, status = "timeout", "{}", message);
            Err(ErrorData::new(ErrorCode(TIMEOUT), message, None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pbt::{random_request, tool_names, Gen};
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
        for case in 0..crate::pbt::cases() {
            let request = random_request(&mut gen, &tools);
            let message = request.message();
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

    /// The HTTP transport, through the real router: the caller's address is
    /// the `ConnectInfo` the server attaches to each request
    mod http {
        use super::*;
        use axum::body::Body;
        use axum::extract::ConnectInfo;
        use axum::http::{Request, StatusCode};
        use tower::ServiceExt;

        const LOCAL: &str = "127.0.0.1:5000";
        const EXTERNAL: &str = "8.8.8.8:5000";

        fn service(dir: &std::path::Path, require_api_key: bool) -> Arc<IronBaseService> {
            let adapter = Arc::new(IronBaseAdapter::new(dir.join("h.mlite")).unwrap());
            adapter
                .insert_one("users", json!({"name": "a", "n": 1}))
                .unwrap();
            Arc::new(IronBaseService::new(
                adapter.clone(),
                crate::AclManager::new(adapter),
                crate::ApiKeyCache::new(60, false),
                crate::ServerInfo {
                    protocol: "http".into(),
                    host: "localhost".into(),
                    port: 0,
                    require_api_key,
                },
                require_api_key,
                crate::scripting::LimitsManager::new(),
                None,
                None,
            ))
        }

        fn router(service: Arc<IronBaseService>) -> axum::Router {
            crate::http_server::mcp_router(service, Duration::from_secs(30), 1 << 20)
        }

        /// POST one JSON-RPC message from `addr`; the status and the JSON
        /// answer (`Null` for an empty body)
        async fn post(
            router: &axum::Router,
            addr: &str,
            bearer: Option<&str>,
            message: &Value,
        ) -> (StatusCode, Value) {
            let mut request = Request::post("/mcp")
                .header("host", "localhost")
                .header("content-type", "application/json")
                .header("accept", "application/json, text/event-stream")
                .header("mcp-protocol-version", "2025-06-18");
            if let Some(key) = bearer {
                request = request.header("authorization", format!("Bearer {key}"));
            }
            let mut request = request
                .body(Body::from(serde_json::to_vec(message).unwrap()))
                .unwrap();
            request
                .extensions_mut()
                .insert(ConnectInfo(addr.parse::<SocketAddr>().unwrap()));
            let response = router.clone().oneshot(request).await.unwrap();
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let json = serde_json::from_slice(&body)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned()));
            (status, json)
        }

        fn call(name: &str, arguments: Value) -> Value {
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}})
        }

        /// A request without the Streamable HTTP `Accept` header is refused
        /// (406): the old plain-POST clients must be updated
        #[tokio::test]
        async fn test_streamable_http_requires_accept() {
            let dir = tempfile::tempdir().unwrap();
            let router = router(service(dir.path(), false));
            let mut request = Request::post("/mcp")
                .header("host", "localhost")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_string(),
                ))
                .unwrap();
            request
                .extensions_mut()
                .insert(ConnectInfo(LOCAL.parse::<SocketAddr>().unwrap()));
            let response = router.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::NOT_ACCEPTABLE);
        }

        /// Stateless: an older-version client calls a tool without a session,
        /// and gets the same result text as over stdio
        #[tokio::test]
        async fn test_tool_call_without_session() {
            let dir = tempfile::tempdir().unwrap();
            let router = router(service(dir.path(), false));
            let (status, init) = post(
                &router,
                LOCAL,
                None,
                &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
                    "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": {"name": "t", "version": "0"}}}),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{init}");
            assert_eq!(init["result"]["serverInfo"]["name"], SERVER_NAME);
            let (status, count) = post(
                &router,
                LOCAL,
                None,
                &call("count", json!({"collection": "users"})),
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{count}");
            let result: Value = serde_json::from_str(text(&count)).unwrap();
            assert_eq!(result["count"], 1, "{count}");
        }

        /// Only a localhost caller sees the admin_* tools
        #[tokio::test]
        async fn test_admin_tools_only_for_localhost() {
            let dir = tempfile::tempdir().unwrap();
            let router = router(service(dir.path(), false));
            let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
            let (_, local) = post(&router, LOCAL, None, &list).await;
            let (_, external) = post(&router, EXTERNAL, None, &list).await;
            assert!(local["result"]["tools"]
                .to_string()
                .contains("admin_collection_list"));
            let external = external["result"]["tools"].to_string();
            assert!(!external.contains("admin_collection_list"), "{external}");
            assert!(external.contains("\"find\""), "{external}");
        }

        /// `resources/list` names the collections: a caller that may not
        /// call `collection_list` (no API key where one is required) gets an
        /// error, not the names; a caller that may gets the list
        #[tokio::test]
        async fn test_resources_list_is_authorized() {
            let list = json!({"jsonrpc": "2.0", "id": 1, "method": "resources/list"});
            let dir = tempfile::tempdir().unwrap();
            let (_, denied) = post(&router(service(dir.path(), true)), EXTERNAL, None, &list).await;
            assert_eq!(denied["error"]["code"], ACCESS_DENIED, "{denied}");
            assert!(!denied.to_string().contains("users"), "{denied}");

            let dir = tempfile::tempdir().unwrap();
            let (_, listed) =
                post(&router(service(dir.path(), false)), EXTERNAL, None, &list).await;
            let uris: Vec<&str> = listed["result"]["resources"]
                .as_array()
                .unwrap_or_else(|| panic!("{listed}"))
                .iter()
                .filter_map(|r| r["uri"].as_str())
                .collect();
            assert_eq!(
                uris,
                [
                    "ironbase://stats",
                    "ironbase://collections/users",
                    "ironbase://schemas/users",
                    "ironbase://indexes/users"
                ]
            );
        }

        /// Where a key is required, a remote call needs one: in the
        /// `Authorization: Bearer` header or in the tool's `api_key` argument
        #[tokio::test]
        async fn test_api_key_from_header_or_argument() {
            let dir = tempfile::tempdir().unwrap();
            let service = service(dir.path(), true);
            let key =
                crate::api_keys::create_api_key(service.adapter(), "test", service.api_key_cache())
                    .unwrap()
                    .key;
            let router = router(service);
            let count = call("count", json!({"collection": "users"}));

            let (_, denied) = post(&router, EXTERNAL, None, &count).await;
            assert_eq!(denied["result"]["isError"], true, "{denied}");

            let (_, by_header) = post(&router, EXTERNAL, Some(&key), &count).await;
            assert_eq!(by_header["result"]["isError"], false, "{by_header}");

            let by_argument = call("count", json!({"collection": "users", "api_key": key}));
            let (_, by_argument) = post(&router, EXTERNAL, None, &by_argument).await;
            assert_eq!(by_argument["result"]["isError"], false, "{by_argument}");

            let (_, wrong) = post(&router, EXTERNAL, Some("sk-wrong"), &count).await;
            assert_eq!(wrong["result"]["isError"], true, "{wrong}");
        }

        /// A tool that runs past its time limit answers a -32008 error
        #[tokio::test]
        async fn test_tool_time_limit() {
            let dir = tempfile::tempdir().unwrap();
            let router = crate::http_server::mcp_router(
                service(dir.path(), false),
                Duration::from_millis(1),
                1 << 20,
            );
            let documents: Vec<Value> = (0..5000)
                .map(|i| json!({"i": i, "pad": "x".repeat(50)}))
                .collect();
            let insert = call(
                "insert_many",
                json!({"collection": "users", "documents": documents}),
            );
            let (_, answer) = post(&router, LOCAL, None, &insert).await;
            let shown = answer.to_string();
            assert!(answer["error"]["code"] == TIMEOUT, "{shown}");
        }

        /// P8 over HTTP: any request from a local or an external caller gets
        /// an answer; a request with a number or string id gets its own (a
        /// result or an error), or an id-less "Invalid request"
        #[tokio::test]
        async fn test_any_request_gets_a_jsonrpc_answer_with_its_id() {
            let dir = tempfile::tempdir().unwrap();
            let router = router(service(dir.path(), false));
            let tools = tool_names();
            let mut gen = Gen(0x2545_f491_4f6c_dd1d);
            for case in 0..crate::pbt::cases() {
                let request = random_request(&mut gen, &tools);
                let message = request.message();
                let addr = if case % 2 == 0 { LOCAL } else { EXTERNAL };
                let (status, answer) = post(&router, addr, None, &message).await;
                let shown = format!("case {case}: {message} -> {status} {answer}");
                assert!(!status.is_server_error(), "{shown}");
                if matches!(&request.id, Some(Value::Number(_) | Value::String(_))) {
                    if answer.get("id").is_some() {
                        // rmcp keeps integer ids: a fractional id (2010.0)
                        // comes back as the same number (2010)
                        let same = match (&answer["id"], request.id.as_ref()) {
                            (Value::Number(a), Some(Value::Number(b))) => a.as_f64() == b.as_f64(),
                            (a, b) => Some(a) == b,
                        };
                        assert!(same, "{shown}");
                        assert!(
                            answer.get("result").is_some() != answer.get("error").is_some(),
                            "{shown}"
                        );
                    } else {
                        assert!(
                            !answer["error"].is_null() || status.is_client_error(),
                            "{shown}"
                        );
                    }
                }
            }
        }
    }
}
