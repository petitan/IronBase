//! MCP Client - high-level API for IronBase MCP operations
//!
//! The protocol is the official Rust SDK's (`rmcp`): MCP 2026-07-28 (no
//! handshake: `server/discover`, then per-request metadata), over
//! Streamable HTTP or the stdio of a server process the client starts.

use crate::logging::{redact_arguments, sanitize_for_log};
use crate::mcp::error::{McpError, McpResult};
use ironbase_mcp_types::protocol::{
    Prompt, PromptsGetResponse, PromptsListResponse, Resource, ResourcesListResponse,
    ResourcesReadResponse,
};
use ironbase_mcp_types::Tool;
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CancelledNotification, CancelledNotificationParam,
    ClientRequest, DiscoverRequest, DiscoverRequestParams, GetPromptRequestParams, ProtocolVersion,
    ReadResourceRequestParams, RequestId, ServerResult,
};
use rmcp::service::{
    ClientLifecycleMode, ClientServiceExt, PeerRequestOptions, RunningService, ServiceError,
};
use rmcp::{Peer, RoleClient};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;

/// Log how a request to the server ended: what was called, how long it took
/// and, on failure, the (sanitised) error text
fn log_outcome<T>(what: &str, tool: &str, started: Instant, result: &McpResult<T>) {
    let duration_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(_) => tracing::info!(tool, duration_ms, outcome = "ok", "{}", what),
        Err(e) => tracing::warn!(
            tool,
            duration_ms,
            outcome = "error",
            error = %sanitize_for_log(&e.to_string()),
            "{}",
            what
        ),
    }
}

/// Whether a server URL is reached without a proxy: a loopback one
fn is_direct(base_url: &str) -> bool {
    crate::state::ConnectionType::from_url(base_url) == crate::state::ConnectionType::Localhost
}

/// The MCP endpoint of a server URL (`…/mcp`)
fn mcp_url(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/mcp") {
        base.to_string()
    } else {
        format!("{}/mcp", base)
    }
}

/// The HTTP client of a server URL
fn http_client(base_url: &str, insecure: bool) -> McpResult<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120)) // Longer timeout for large collections
        // A redirect would resend the request body (which can carry the
        // admin key) to wherever it points: the MCP endpoint is the URL
        // given, a 3xx answer is an error
        .redirect(reqwest::redirect::Policy::none());
    // A local server is reached directly: through a proxy (`HTTP_PROXY`
    // and friends) the request would leave the machine, and `localhost`
    // would mean the proxy's own host
    if is_direct(base_url) {
        builder = builder.no_proxy();
    }
    // Accept self-signed certificates if insecure mode is enabled
    if insecure {
        builder = builder.danger_accept_invalid_certs(true);
    }
    builder
        .build()
        .map_err(|e| McpError::connection(format!("Failed to create HTTP client: {}", e)))
}

/// How long a stdio server may take to exit after its stdin closes (it
/// flushes and closes the database) before it is killed
const GRACEFUL_SHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// How the client starts: the newest protocol, no `initialize` handshake.
/// The TUI is released together with the server, which speaks it.
fn lifecycle() -> ClientLifecycleMode {
    ClientLifecycleMode::Discover {
        preferred_versions: vec![ProtocolVersion::LATEST],
    }
}

/// An SDK error as the client's error: the server's JSON-RPC error keeps
/// its code and message
fn service_error(error: ServiceError) -> McpError {
    match error {
        ServiceError::McpError(e) => McpError::rpc(i64::from(e.code.0), e.message),
        ServiceError::TransportClosed => McpError::connection("the server closed the connection"),
        other => McpError::connection(other.to_string()),
    }
}

/// An SDK value as one of the client's types, strictly: a missing or
/// wrong-typed field is an error naming `what`
fn convert<T: DeserializeOwned>(value: impl serde::Serialize, what: &str) -> McpResult<T> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|e| McpError::invalid_response(format!("{}: {}", what, e)))
}

/// MCP Client for IronBase operations (a clone shares the connection)
#[derive(Clone)]
pub struct McpClient {
    peer: Peer<RoleClient>,
    /// The running session: closing it closes the transport (and lets a
    /// stdio server exit on its own before it is signalled)
    service: Arc<Mutex<Option<RunningService<RoleClient, ()>>>>,
    /// The server URL over HTTP (its `/health` answers `server_info`)
    base_url: Option<String>,
    /// The server process the client started (stdio)
    child: Arc<Mutex<Option<tokio::process::Child>>>,
}

impl McpClient {
    async fn start<T, E, A>(transport: T, base_url: Option<String>) -> McpResult<Self>
    where
        T: rmcp::transport::IntoTransport<RoleClient, E, A>,
        E: std::error::Error + Send + Sync + 'static,
    {
        let started = Instant::now();
        let result =
            ().serve_with_lifecycle(transport, lifecycle())
                .await
                .map_err(|e| McpError::connection(e.to_string()));
        log_outcome("MCP connect", "server/discover", started, &result);
        let service = result?;
        Ok(Self {
            peer: service.peer().clone(),
            service: Arc::new(Mutex::new(Some(service))),
            base_url,
            child: Arc::new(Mutex::new(None)),
        })
    }

    /// Connect via HTTP transport with TLS options
    pub async fn connect_http_with_options(
        url: &str,
        api_key: Option<String>,
        insecure: bool,
    ) -> McpResult<Self> {
        use rmcp::transport::streamable_http_client::{
            StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
        };
        let mut config = StreamableHttpClientTransportConfig::with_uri(mcp_url(url));
        if let Some(key) = api_key {
            config = config.auth_header(key);
        }
        let transport =
            StreamableHttpClientTransport::with_client(http_client(url, insecure)?, config);
        Self::start(transport, Some(url.to_string())).await
    }

    /// Connect via stdio transport (spawns MCP server)
    pub async fn connect_stdio(server_path: &Path, db_path: &Path) -> McpResult<Self> {
        let mut command = tokio::process::Command::new(server_path);
        command.arg("--stdio").arg("--db").arg(db_path);
        Self::spawn(command).await
    }

    /// Start a server process and speak MCP over its stdin/stdout
    async fn spawn(mut command: tokio::process::Command) -> McpResult<Self> {
        let mut child = command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| McpError::connection(format!("Failed to spawn server: {}", e)))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(McpError::connection(
                "Failed to get the server's stdin/stdout",
            ));
        };
        let client = Self::start((stdout, stdin), None).await?;
        *client.child.lock().await = Some(child);
        Ok(client)
    }

    /// Client of an in-memory server (tests)
    #[cfg(test)]
    pub(crate) async fn in_process<S: rmcp::ServerHandler + 'static>(server: S) -> Self {
        use rmcp::ServiceExt;
        let (client_io, server_io) = tokio::io::duplex(1 << 20);
        tokio::spawn(async move {
            if let Ok(running) = server.serve(server_io).await {
                let _ = running.waiting().await;
            }
        });
        Self::start(client_io, None)
            .await
            .expect("the in-memory server answers")
    }

    /// Call an MCP tool and get the result. Every call is logged: name,
    /// duration and outcome at info level, the (redacted) arguments only at
    /// debug level - the result is never logged.
    async fn call_tool(&self, name: &str, arguments: Value) -> McpResult<Value> {
        tracing::debug!(
            tool = name,
            arguments = %sanitize_for_log(&redact_arguments(&arguments).to_string()),
            "MCP tool call started"
        );
        let started = Instant::now();
        // Boxed: the SDK's request futures are large, and every handler
        // that awaits a call would carry them in its own state
        let result = Box::pin(self.call_tool_unlogged(name, arguments)).await;
        log_outcome("MCP tool call", name, started, &result);
        result
    }

    async fn call_tool_unlogged(&self, name: &str, arguments: Value) -> McpResult<Value> {
        let mut params = CallToolRequestParams::new(name.to_string());
        if let Value::Object(map) = arguments {
            params = params.with_arguments(map);
        }
        let request = ClientRequest::CallToolRequest(CallToolRequest::new(params));
        let ServerResult::CallToolResult(result) = self.send_cancellable(request).await? else {
            return Err(McpError::invalid_response(format!(
                "{}: not a tool result",
                name
            )));
        };
        let text = result
            .content
            .iter()
            .find_map(|block| block.as_text().map(|t| t.text.clone()));
        if result.is_error == Some(true) {
            return Err(McpError::tool(text.as_deref().unwrap_or("Unknown error")));
        }
        Ok(serde_json::from_str(text.as_deref().unwrap_or("null"))?)
    }

    /// Send a request; if the caller stops waiting for it (a cancelled
    /// background load), the server is told to stop working on it
    async fn send_cancellable(&self, request: ClientRequest) -> McpResult<ServerResult> {
        let handle = self
            .peer
            .send_cancellable_request(request, PeerRequestOptions::no_options())
            .await
            .map_err(service_error)?;
        let guard = CancelOnDrop {
            peer: Some(self.peer.clone()),
            id: handle.id.clone(),
        };
        let response = handle.await_response().await;
        guard.disarm();
        response.map_err(service_error)
    }

    /// Call the tool `T` with typed arguments. The result must parse as
    /// `T::Resp`: a missing or wrong-typed field is an error, never a default.
    pub async fn call<T: Tool>(&self, args: &T::Args) -> McpResult<T::Resp> {
        let result = self.call_tool(T::NAME, serde_json::to_value(args)?).await?;
        serde_json::from_value(result)
            .map_err(|e| McpError::invalid_response(format!("{}: {}", T::NAME, e)))
    }

    /// Close the connection. A stdio server sees its stdin close and exits
    /// on its own (it flushes and closes the database); it is killed only
    /// if it has not exited in time.
    pub async fn close(&self) -> McpResult<()> {
        self.close_with_timeout(GRACEFUL_SHUTDOWN_TIMEOUT).await
    }

    async fn close_with_timeout(&self, timeout: std::time::Duration) -> McpResult<()> {
        if let Some(mut service) = self.service.lock().await.take() {
            // Closes the transport: the server's stdin gets EOF
            service
                .close()
                .await
                .map_err(|e| McpError::connection(e.to_string()))?;
        }
        if let Some(mut child) = self.child.lock().await.take() {
            if tokio::time::timeout(timeout, child.wait()).await.is_err() {
                let _ = child.kill().await;
            }
        }
        Ok(())
    }

    // === High-level database operations ===

    /// Get server info (version, etc.)
    pub async fn server_info(&self) -> McpResult<Value> {
        // The HTTP server's /health endpoint
        if let Some(url) = &self.base_url {
            let health_url = format!(
                "{}/health",
                url.trim_end_matches('/').trim_end_matches("/mcp")
            );
            if let Ok(client) = http_client(url, false) {
                if let Ok(response) = client.get(&health_url).send().await {
                    if let Ok(json) = response.json::<Value>().await {
                        return Ok(json);
                    }
                }
            }
        }
        // Fallback: the server's name and version from discovery
        let version = self
            .peer
            .peer_info()
            .and_then(|info| {
                info.server_info
                    .as_ref()
                    .map(|server| server.version.clone())
            })
            .unwrap_or_else(|| "unknown".to_string());
        Ok(serde_json::json!({ "version": version }))
    }

    /// Get list of available MCP tools
    pub async fn tools_list(&self) -> McpResult<Vec<Value>> {
        let tools = Box::pin(self.peer.list_all_tools())
            .await
            .map_err(service_error)?;
        convert(tools, "tools/list")
    }

    /// Run a request that is not a tool call; its outcome is logged like a
    /// tool call's. The caller boxes the request, as a tool call is boxed.
    async fn method<T>(
        &self,
        method: &str,
        request: impl std::future::Future<Output = Result<T, ServiceError>>,
    ) -> McpResult<T> {
        let started = Instant::now();
        let result = request.await.map_err(service_error);
        log_outcome("mcp method", method, started, &result);
        result
    }

    /// Every prompt of the server (`prompts/list`)
    pub async fn prompts_list(&self) -> McpResult<Vec<Prompt>> {
        let prompts = self
            .method("prompts/list", Box::pin(self.peer.list_all_prompts()))
            .await?;
        convert::<PromptsListResponse>(serde_json::json!({ "prompts": prompts }), "prompts/list")
            .map(|list| list.prompts)
    }

    /// A prompt's messages, with its arguments (strings, as MCP sends them)
    pub async fn prompts_get(
        &self,
        name: &str,
        arguments: &BTreeMap<String, String>,
    ) -> McpResult<PromptsGetResponse> {
        let arguments: serde_json::Map<String, Value> = arguments
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        let params = GetPromptRequestParams::new(name.to_string()).with_arguments(arguments);
        let result = self
            .method("prompts/get", Box::pin(self.peer.get_prompt(params)))
            .await?;
        convert(result, "prompts/get")
    }

    /// Every resource of the server (`resources/list`)
    pub async fn resources_list(&self) -> McpResult<Vec<Resource>> {
        let resources = self
            .method("resources/list", Box::pin(self.peer.list_all_resources()))
            .await?;
        convert::<ResourcesListResponse>(
            serde_json::json!({ "resources": resources }),
            "resources/list",
        )
        .map(|list| list.resources)
    }

    /// A resource's content (`resources/read`)
    pub async fn resources_read(&self, uri: &str) -> McpResult<ResourcesReadResponse> {
        let result = self
            .method(
                "resources/read",
                Box::pin(
                    self.peer
                        .read_resource(ReadResourceRequestParams::new(uri.to_string())),
                ),
            )
            .await?;
        convert(result, "resources/read")
    }

    /// Ask the server whether it answers; returns the round trip. MCP
    /// 2026-07-28 has no `ping`: the request is a `server/discover`, the
    /// lightest one it has.
    pub async fn ping(&self) -> McpResult<std::time::Duration> {
        let started = Instant::now();
        let request =
            ClientRequest::DiscoverRequest(DiscoverRequest::new(DiscoverRequestParams {}));
        Box::pin(self.peer.send_request(request))
            .await
            .map_err(service_error)?;
        Ok(started.elapsed())
    }
}

/// Sends `notifications/cancelled` for a request whose answer nobody waits
/// for any more (its future was dropped before the answer came)
struct CancelOnDrop {
    peer: Option<Peer<RoleClient>>,
    id: RequestId,
}

impl CancelOnDrop {
    /// The answer came: nothing to cancel
    fn disarm(mut self) {
        self.peer = None;
    }
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        let Some(peer) = self.peer.take() else {
            return;
        };
        let id = self.id.clone();
        // Without a runtime (shutdown) there is no one to send it
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let notification = CancelledNotification::new(CancelledNotificationParam::new(
                    Some(id),
                    Some("cancelled by the user".to_string()),
                ));
                if let Err(e) = peer.send_notification(notification.into()).await {
                    tracing::debug!(error = %e, "could not send the cancellation");
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeHandler, FakeServer};
    use rmcp::model::{
        CallToolResponse, CallToolResult, ContentBlock, ServerCapabilities, ServerConfig,
    };
    use rmcp::service::RequestContext;
    use rmcp::{ErrorData, RoleServer, ServerHandler};
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The client speaks the newest protocol, without a handshake
    #[tokio::test]
    async fn test_the_client_speaks_the_newest_protocol() {
        let client = McpClient::in_process(FakeHandler(FakeServer::new(vec![]))).await;
        let info = client.peer.peer_info().expect("discovered");
        assert_eq!(info.protocol_version, ProtocolVersion::LATEST);
        assert!(client.ping().await.is_ok());
    }

    /// A JSON-RPC error keeps the server's code and message
    #[tokio::test]
    async fn test_a_rpc_error_keeps_its_code() {
        let client = McpClient::in_process(FakeHandler(FakeServer::new(vec![]))).await;
        let err = client
            .prompts_get("nope", &BTreeMap::new())
            .await
            .unwrap_err();
        match err {
            McpError::Rpc { code, message } => {
                assert_eq!(code, -32602);
                assert!(message.contains("prompts/get"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    /// A tool error is the tool's text, not a JSON-RPC error
    #[tokio::test]
    async fn test_a_tool_error_is_its_text() {
        let server = FakeServer::new(vec![]);
        server.fail("count", "Collection 'x' does not exist");
        let client = McpClient::in_process(FakeHandler(server)).await;
        let err = client
            .call_tool("count", serde_json::json!({"collection": "x"}))
            .await
            .unwrap_err();
        assert!(
            matches!(&err, McpError::Tool(m) if m == "Collection 'x' does not exist"),
            "{err:?}"
        );
    }

    /// A result of the wrong shape is an error naming the method, not an
    /// empty value
    #[tokio::test]
    async fn test_a_method_result_is_parsed_strictly() {
        let server = FakeServer::new(vec![]);
        server.respond(
            "resources/read",
            serde_json::json!({"contents": "not a list"}),
        );
        let client = McpClient::in_process(FakeHandler(server)).await;
        let err = client.resources_read("ironbase://stats").await.unwrap_err();
        assert!(err.to_string().contains("resources/read"), "{err}");
    }

    /// A server whose tool call waits until it is cancelled, and notes it
    #[derive(Clone, Default)]
    struct SlowServer {
        cancelled: Arc<AtomicBool>,
        started: Arc<tokio::sync::Notify>,
    }

    impl ServerHandler for SlowServer {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
        }

        async fn call_tool(
            &self,
            _request: CallToolRequestParams,
            context: RequestContext<RoleServer>,
        ) -> Result<CallToolResponse, ErrorData> {
            self.started.notify_one();
            let waited =
                tokio::time::timeout(std::time::Duration::from_secs(10), context.ct.cancelled())
                    .await;
            self.cancelled.store(waited.is_ok(), Ordering::SeqCst);
            Ok(CallToolResult::success(vec![ContentBlock::text("{}")]).into())
        }
    }

    /// A call nobody waits for any more tells the server to stop it (the
    /// server could not tell before, and kept working on a cancelled load)
    #[tokio::test]
    async fn test_a_dropped_call_is_cancelled_on_the_server() {
        let server = SlowServer::default();
        let client = McpClient::in_process(server.clone()).await;
        let call = {
            let client = client.clone();
            tokio::spawn(async move { client.call_tool("find", serde_json::json!({})).await })
        };
        server.started.notified().await;
        call.abort();
        for _ in 0..100 {
            if server.cancelled.load(Ordering::SeqCst) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("the server was not told to stop the dropped call");
    }

    /// A local server is reached without a proxy; any other through the
    /// system's proxy as before
    #[test]
    fn test_only_local_servers_bypass_the_proxy() {
        assert!(is_direct("http://127.0.0.1:8080/mcp"));
        assert!(is_direct("https://localhost/mcp"));
        assert!(!is_direct("http://192.168.2.211:8080/mcp"));
        assert!(!is_direct("http://localhost.example.com/mcp"));
    }

    #[test]
    fn test_mcp_url() {
        assert_eq!(mcp_url("http://h:8080"), "http://h:8080/mcp");
        assert_eq!(mcp_url("http://h:8080/"), "http://h:8080/mcp");
        assert_eq!(mcp_url("http://h:8080/mcp"), "http://h:8080/mcp");
    }

    /// A 3xx answer is not followed: the request (which can hold the
    /// admin key) never reaches the redirect's target
    #[tokio::test]
    async fn test_http_client_does_not_follow_redirects() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        // The redirect's target: notes a connection and drops it at once
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_url = format!("http://{}/mcp", target.local_addr().unwrap());
        let reached = Arc::new(AtomicBool::new(false));
        let noted = reached.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = target.accept().await {
                noted.store(true, Ordering::SeqCst);
                drop(socket);
            }
        });
        let redirector = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/mcp", redirector.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = redirector.accept().await {
                let mut buf = vec![0u8; 8192];
                let _ = socket.read(&mut buf).await;
                let answer = format!(
                    "HTTP/1.1 307 Temporary Redirect\r\nLocation: {target_url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = socket.write_all(answer.as_bytes()).await;
            }
        });

        let result = McpClient::connect_http_with_options(&base, Some("k".into()), false).await;
        assert!(result.is_err(), "a redirect is not a server");
        assert!(
            !reached.load(Ordering::SeqCst),
            "the redirect's target was contacted"
        );
    }

    /// A server process that does not exit after its stdin closes is
    /// killed once the grace period is over
    #[cfg(unix)]
    #[tokio::test]
    async fn test_close_kills_a_server_that_does_not_exit() {
        let client = McpClient::in_process(FakeHandler(FakeServer::new(vec![]))).await;
        let child = tokio::process::Command::new("sleep")
            .arg("30")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let pid = child.id().unwrap();
        *client.child.lock().await = Some(child);
        let started = Instant::now();
        client
            .close_with_timeout(std::time::Duration::from_millis(200))
            .await
            .unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let alive = std::path::Path::new(&format!("/proc/{pid}")).exists()
            && !std::fs::read_to_string(format!("/proc/{pid}/stat"))
                .unwrap_or_default()
                .contains(") Z ");
        assert!(!alive, "the server process still runs");
    }

    /// A server process that exits on its own is waited for, not killed
    #[cfg(unix)]
    #[tokio::test]
    async fn test_close_waits_for_a_server_that_exits() {
        let client = McpClient::in_process(FakeHandler(FakeServer::new(vec![]))).await;
        let child = tokio::process::Command::new("sh")
            .args(["-c", "sleep 0.3; exit 7"])
            .spawn()
            .unwrap();
        *client.child.lock().await = Some(child);
        let started = Instant::now();
        client
            .close_with_timeout(std::time::Duration::from_secs(10))
            .await
            .unwrap();
        let elapsed = started.elapsed();
        assert!(
            elapsed >= std::time::Duration::from_millis(250),
            "{elapsed:?}"
        );
        assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
    }
}
