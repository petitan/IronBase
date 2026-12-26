//! IronBase MCP Bridge
//!
//! STDIO to HTTP/HTTPS bridge for MCP IronBase Server.
//! Compatible with Claude Desktop, ChatGPT Desktop, VS Code Copilot, and other MCP clients.
//!
//! Both sides are the official Rust SDK (`rmcp`): towards the local client
//! the bridge is an MCP server on stdio (any protocol version the client
//! negotiates, 2024-11-05 to 2026-07-28); towards the IronBase server it is
//! an MCP client over Streamable HTTP (2026-07-28). Every request is
//! forwarded as it is, except that the admin key goes into `admin_*` tool
//! calls.
//!
//! Features:
//! - Self-signed certificate support (--insecure)
//! - Graceful shutdown (SIGINT/SIGTERM)
//! - Health check with retry logic; the server may come up later
//! - Cancellation forwarded to the server
//! - Cross-platform (Windows, Linux, macOS)

use anyhow::{Context, Result};
use clap::Parser;
use rmcp::model::{
    CallToolRequest, CallToolRequestParams, CallToolResponse, CancelledNotification,
    CancelledNotificationParam, ClientRequest, GetPromptRequestParams, GetPromptResponse,
    Implementation, ListPromptsResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse,
    ServerCapabilities, ServerConfig, ServerResult,
};
use rmcp::service::{
    ClientLifecycleMode, ClientServiceExt, PeerRequestOptions, RequestContext, RunningService,
    ServiceError,
};
use rmcp::{ErrorData, Peer, RoleClient, RoleServer, ServerHandler, ServiceExt};
use std::sync::Arc;
use std::time::Duration;

// BUG #10 fix: Maximum backoff time for health check retries
const MAX_HEALTH_BACKOFF_MS: u64 = 5000;

/// Time to establish the TCP/TLS connection to the server
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Tools the admin key is injected into (the server requires it only there)
const ADMIN_TOOL_PREFIX: &str = "admin_";

/// Name the bridge reports while the server cannot be reached
const SERVER_NAME: &str = "ironbase-mcp";

/// Parse boolean from env var - accepts "1", "true", "yes" (case-insensitive)
fn parse_bool_flexible(s: &str) -> Result<bool, String> {
    match s.to_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" | "" => Ok(false),
        _ => Err(format!(
            "Invalid boolean value: '{}'. Use true/false/1/0",
            s
        )),
    }
}

// ============================================================================
// CLI Arguments
// ============================================================================

#[derive(Parser, Debug)]
#[command(name = "ironbase-bridge")]
#[command(version, about = "STDIO to HTTP/HTTPS bridge for MCP IronBase Server")]
struct Args {
    /// Server URL
    #[arg(
        short,
        long,
        env = "MCP_SERVER_URL",
        default_value = "http://localhost:8080/mcp"
    )]
    server: String,

    /// API key for authentication
    #[arg(short = 'k', long, env = "IRONBASE_API_KEY")]
    api_key: Option<String>,

    /// Admin key for privileged operations (injected into tools/call arguments)
    #[arg(long, env = "IRONBASE_ADMIN_KEY")]
    admin_key: Option<String>,

    /// Accept invalid/self-signed certificates (env: 1/true/yes)
    #[arg(long, env = "MCP_INSECURE", value_parser = parse_bool_flexible, default_value = "false")]
    insecure: bool,

    /// Enable debug logging (env: 1/true/yes)
    #[arg(short, long, env = "MCP_DEBUG", value_parser = parse_bool_flexible, default_value = "false")]
    debug: bool,

    /// Health check retries before giving up (0 = skip health check)
    #[arg(long, default_value = "3")]
    health_retries: u32,

    /// Seconds to wait for the server's answer to one request (0 = no
    /// limit). Generous by default: the server builds indexes without a
    /// time limit.
    #[arg(long, env = "MCP_TIMEOUT_SECS", default_value = "3600")]
    timeout_secs: u64,
}

// ============================================================================
// Setup
// ============================================================================

fn setup_panic_handler() {
    std::panic::set_hook(Box::new(|panic_info| {
        eprintln!("PANIC: {}", panic_info);
    }));
}

/// Setup logging to stderr
fn setup_logging(args: &Args) {
    use tracing_subscriber::EnvFilter;

    let filter = if args.debug {
        EnvFilter::new("debug")
    } else {
        EnvFilter::new("warn")
    };

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();
}

// ============================================================================
// HTTP Client
// ============================================================================

/// Build the HTTP client of the server connection
/// BUG #8 fix: Better documentation and warnings for insecure mode
fn build_client(args: &Args) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(Duration::from_secs(60))
        .connect_timeout(CONNECT_TIMEOUT)
        // A redirect would resend the request (and its keys) to wherever it
        // points: the MCP endpoint is the URL given
        .redirect(reqwest::redirect::Policy::none());

    // Without a limit a server that never answers held the bridge (and the
    // MCP client waiting on it) forever
    if args.timeout_secs > 0 {
        builder = builder.timeout(Duration::from_secs(args.timeout_secs));
    }

    // BUG #8 fix: Enhanced warning for insecure mode
    // Self-signed cert support - USE WITH CAUTION
    if args.insecure {
        tracing::warn!("╔════════════════════════════════════════════════════════╗");
        tracing::warn!("║ WARNING: TLS CERTIFICATE VERIFICATION DISABLED         ║");
        tracing::warn!("║                                                        ║");
        tracing::warn!("║ The --insecure flag is enabled. This disables ALL      ║");
        tracing::warn!("║ certificate validation, making the connection          ║");
        tracing::warn!("║ vulnerable to man-in-the-middle (MITM) attacks.        ║");
        tracing::warn!("║                                                        ║");
        tracing::warn!("║ Only use this for:                                     ║");
        tracing::warn!("║   - Local development with self-signed certs           ║");
        tracing::warn!("║   - Testing environments                               ║");
        tracing::warn!("║                                                        ║");
        tracing::warn!("║ NEVER use --insecure in production!                    ║");
        tracing::warn!("╚════════════════════════════════════════════════════════╝");
        builder = builder.danger_accept_invalid_certs(true);
    }

    builder.build().context("Failed to build HTTP client")
}

/// The `/health` URL of the server's MCP URL
/// BUG #7 fix: Use proper URL parsing instead of string manipulation
fn health_url(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(mut parsed) => {
            // Remove /mcp path if present and add /health
            let path = parsed.path().trim_end_matches('/');
            let new_path = if path.ends_with("/mcp") {
                format!("{}/health", path.trim_end_matches("/mcp"))
            } else {
                format!("{}/health", path)
            };
            parsed.set_path(&new_path);
            parsed.to_string()
        }
        Err(e) => {
            tracing::warn!("Failed to parse URL '{}': {}, using fallback", url, e);
            // Fallback to simple string replacement
            url.trim_end_matches("/mcp").to_string() + "/health"
        }
    }
}

/// Health check with retry logic
/// BUG #10 fix: Cap backoff time to MAX_HEALTH_BACKOFF_MS
async fn wait_for_server(client: &reqwest::Client, url: &str, retries: u32) -> Result<()> {
    if retries == 0 {
        tracing::debug!("Health check disabled");
        return Ok(());
    }
    let health_url = health_url(url);
    tracing::debug!("Health check URL: {}", health_url);

    for attempt in 1..=retries {
        match client.get(&health_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                tracing::info!("Server reachable at {}", url);
                return Ok(());
            }
            Ok(resp) => {
                tracing::warn!(
                    "Health check attempt {}/{}: HTTP {}",
                    attempt,
                    retries,
                    resp.status()
                );
            }
            Err(e) => {
                tracing::warn!("Health check attempt {}/{}: {}", attempt, retries, e);
            }
        }

        if attempt < retries {
            // BUG #10 fix: Cap backoff to MAX_HEALTH_BACKOFF_MS
            let backoff_ms = std::cmp::min(500 * attempt as u64, MAX_HEALTH_BACKOFF_MS);
            tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
        }
    }

    tracing::warn!(
        "Server not reachable after {} attempts, continuing anyway...",
        retries
    );
    Ok(())
}

// ============================================================================
// Upstream: the IronBase server
// ============================================================================

/// The MCP connection to the IronBase server. It is opened at startup, or
/// at the first request if the server could not be reached then, and
/// opened again after the transport fails.
struct Upstream {
    http: reqwest::Client,
    url: String,
    api_key: Option<String>,
    session: tokio::sync::Mutex<Option<RunningService<RoleClient, ()>>>,
}

impl Upstream {
    fn new(http: reqwest::Client, url: String, api_key: Option<String>) -> Self {
        Self {
            http,
            url,
            api_key,
            session: tokio::sync::Mutex::new(None),
        }
    }

    /// The connected peer; connects if there is none
    async fn peer(&self) -> Result<Peer<RoleClient>, ErrorData> {
        let mut session = self.session.lock().await;
        if let Some(running) = session.as_ref() {
            if !running.is_transport_closed() {
                return Ok(running.peer().clone());
            }
        }
        let running = self.connect().await.map_err(|e| {
            ErrorData::internal_error(format!("IronBase server not reachable: {e}"), None)
        })?;
        let peer = running.peer().clone();
        *session = Some(running);
        Ok(peer)
    }

    async fn connect(&self) -> Result<RunningService<RoleClient, ()>> {
        use rmcp::transport::streamable_http_client::{
            StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
        };
        let mut config = StreamableHttpClientTransportConfig::with_uri(self.url.clone());
        if let Some(key) = &self.api_key {
            config = config.auth_header(key.clone());
        }
        let transport = StreamableHttpClientTransport::with_client(self.http.clone(), config);
        let lifecycle = ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::LATEST],
        };
        Ok(().serve_with_lifecycle(transport, lifecycle).await?)
    }

    /// What the server says about itself, if it can be reached now
    async fn server_config(&self) -> Option<ServerConfig> {
        let peer = self.peer().await.ok()?;
        let info = peer.peer_info()?;
        let mut config = ServerConfig::new(info.capabilities.clone());
        if let Some(server_info) = &info.server_info {
            config = config.with_server_info(server_info.clone());
        }
        if let Some(instructions) = &info.instructions {
            config = config.with_instructions(instructions.clone());
        }
        Some(config)
    }

    async fn close(&self) {
        if let Some(mut running) = self.session.lock().await.take() {
            let _ = running.close().await;
        }
    }
}

/// An upstream error for the local client: the server's JSON-RPC error as
/// it is, anything else an internal error
fn upstream_error(error: ServiceError) -> ErrorData {
    match error {
        ServiceError::McpError(e) => e,
        other => ErrorData::internal_error(format!("IronBase server: {other}"), None),
    }
}

/// Whether a tool call goes to an admin tool: the only calls the admin key
/// is injected into
fn is_admin_tool(name: &str) -> bool {
    name.starts_with(ADMIN_TOOL_PREFIX)
}

/// Inject admin_key into the arguments of an admin tool call. Only an
/// `admin_*` tool gets it (injecting it everywhere handed every tool call
/// the admin key), and an explicit value takes priority.
fn inject_admin_key(request: &mut CallToolRequestParams, admin_key: &str) {
    if !is_admin_tool(&request.name) {
        return;
    }
    if let Some(arguments) = request.arguments.as_mut() {
        arguments
            .entry("admin_key")
            .or_insert_with(|| serde_json::Value::String(admin_key.to_string()));
    }
}

// ============================================================================
// The bridge: the MCP server of the local client
// ============================================================================

#[derive(Clone)]
struct Bridge {
    upstream: Arc<Upstream>,
    admin_key: Option<String>,
    /// What the bridge reports about the server (its own at startup)
    config: ServerConfig,
}

impl Bridge {
    /// The bridge of `upstream`; reports what the server says about itself
    /// when it can be reached now, else tools, prompts and resources
    async fn new(upstream: Arc<Upstream>, admin_key: Option<String>) -> Self {
        let config = match upstream.server_config().await {
            Some(config) => config,
            None => ServerConfig::new(
                ServerCapabilities::builder()
                    .enable_tools()
                    .enable_prompts()
                    .enable_resources()
                    .build(),
            )
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION"))),
        };
        Self {
            upstream,
            admin_key,
            config,
        }
    }

    /// Forward a tool call; a cancellation by the local client is passed
    /// on to the server
    async fn forward_call(
        &self,
        request: ClientRequest,
        context: &RequestContext<RoleServer>,
    ) -> Result<ServerResult, ErrorData> {
        let peer = self.upstream.peer().await?;
        let handle = peer
            .send_cancellable_request(request, PeerRequestOptions::no_options())
            .await
            .map_err(upstream_error)?;
        let id = handle.id.clone();
        tokio::select! {
            response = handle.await_response() => response.map_err(upstream_error),
            _ = context.ct.cancelled() => {
                let notification = CancelledNotification::new(CancelledNotificationParam::new(
                    Some(id),
                    Some("cancelled by the client".to_string()),
                ));
                if let Err(e) = peer.send_notification(notification.into()).await {
                    tracing::debug!("could not forward the cancellation: {}", e);
                }
                Err(ErrorData::internal_error("cancelled", None))
            }
        }
    }
}

impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        self.config.clone()
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let peer = self.upstream.peer().await?;
        peer.list_tools(request).await.map_err(upstream_error)
    }

    async fn call_tool(
        &self,
        mut request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if let Some(admin_key) = &self.admin_key {
            inject_admin_key(&mut request, admin_key);
        }
        // The local client's metadata is its own: the upstream connection
        // sends the bridge's
        request.meta = None;
        let request = ClientRequest::CallToolRequest(CallToolRequest::new(request));
        match self.forward_call(request, &context).await? {
            ServerResult::CallToolResult(result) => Ok(result.into()),
            _ => Err(ErrorData::internal_error(
                "IronBase server: not a tool result",
                None,
            )),
        }
    }

    async fn list_prompts(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        let peer = self.upstream.peer().await?;
        peer.list_prompts(request).await.map_err(upstream_error)
    }

    async fn get_prompt(
        &self,
        mut request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        request.meta = None;
        let peer = self.upstream.peer().await?;
        let result = peer.get_prompt(request).await.map_err(upstream_error)?;
        Ok(result.into())
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let peer = self.upstream.peer().await?;
        peer.list_resources(request).await.map_err(upstream_error)
    }

    async fn read_resource(
        &self,
        mut request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        request.meta = None;
        let peer = self.upstream.peer().await?;
        let result = peer.read_resource(request).await.map_err(upstream_error)?;
        Ok(result.into())
    }
}

// ============================================================================
// Signal Handling
// ============================================================================

/// BUG #1 fix: Handle signal installation errors gracefully
#[cfg(unix)]
async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};

    let sigint = async {
        match signal(SignalKind::interrupt()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::error!("Failed to setup SIGINT handler: {}", e);
                std::future::pending::<()>().await;
            }
        }
    };

    let sigterm = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::error!("Failed to setup SIGTERM handler: {}", e);
                std::future::pending::<()>().await;
            }
        }
    };

    tokio::select! {
        _ = sigint => tracing::info!("Received SIGINT"),
        _ = sigterm => tracing::info!("Received SIGTERM"),
    }
}

/// BUG #1 fix: Handle signal installation errors gracefully
#[cfg(windows)]
async fn shutdown_signal() {
    match tokio::signal::ctrl_c().await {
        Ok(()) => tracing::info!("Received Ctrl+C"),
        Err(e) => {
            tracing::error!("Failed to setup Ctrl+C handler: {}", e);
            std::future::pending::<()>().await;
        }
    }
}

// ============================================================================
// Main Loop
// ============================================================================

/// Serve the local client on `io` until it goes away or `shutdown` fires
/// (a request in flight does not hold it)
async fn run<T, E, A, S>(bridge: Bridge, io: T, shutdown: S) -> Result<()>
where
    T: rmcp::transport::IntoTransport<RoleServer, E, A>,
    E: std::error::Error + Send + Sync + 'static,
    S: std::future::Future<Output = ()>,
{
    let upstream = bridge.upstream.clone();
    let running = bridge
        .serve(io)
        .await
        .context("MCP client did not start a session")?;
    let cancel = running.cancellation_token();
    tokio::select! {
        quit = running.waiting() => tracing::info!("Client session ended: {:?}", quit),
        _ = shutdown => {
            tracing::info!("Shutting down gracefully...");
            cancel.cancel();
        }
    }
    upstream.close().await;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    setup_panic_handler();

    let args = Args::parse();

    setup_logging(&args);

    tracing::info!("ironbase-bridge v{} starting", env!("CARGO_PKG_VERSION"));
    tracing::info!("Server: {}", args.server);
    if args.api_key.is_some() {
        tracing::info!("API key: configured");
    }
    if args.admin_key.is_some() {
        tracing::info!("Admin key: configured (injected into admin_* tool calls)");
    }

    let client = build_client(&args)?;

    wait_for_server(&client, &args.server, args.health_retries).await?;

    let upstream = Arc::new(Upstream::new(
        client,
        args.server.clone(),
        args.api_key.clone(),
    ));
    let bridge = Bridge::new(upstream, args.admin_key.clone()).await;

    run(bridge, rmcp::transport::stdio(), shutdown_signal()).await?;

    tracing::info!("Bridge stopped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmcp::model::{CallToolResult, ContentBlock, Tool as SdkTool};
    use serde_json::{json, Value};
    use std::sync::Mutex;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines};

    /// What the test server saw
    #[derive(Default)]
    struct Seen {
        /// (tool, arguments) of every call
        calls: Vec<(String, Value)>,
        /// The `Authorization` header of every request
        auth: Vec<Option<String>>,
        /// A `slow` call was cancelled
        cancelled: bool,
        /// A `slow` or `hang` call started
        started: bool,
    }

    /// The upstream IronBase server: tools `echo` (its arguments),
    /// `admin_echo`, `fail` (a tool error), `slow` (waits for its
    /// cancellation), `hang` (never answers)
    #[derive(Clone, Default)]
    struct TestServer {
        seen: Arc<Mutex<Seen>>,
    }

    impl TestServer {
        fn note(&self, context: &RequestContext<RoleServer>) {
            let auth = context
                .extensions
                .get::<axum::http::request::Parts>()
                .and_then(|p| p.headers.get("authorization"))
                .and_then(|v| v.to_str().ok())
                .map(String::from);
            self.seen.lock().unwrap().auth.push(auth);
        }
    }

    fn tool(name: &str) -> SdkTool {
        serde_json::from_value(json!({"name": name, "inputSchema": {"type": "object"}})).unwrap()
    }

    impl ServerHandler for TestServer {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(
                ServerCapabilities::builder()
                    .enable_tools()
                    .enable_prompts()
                    .build(),
            )
            .with_server_info(Implementation::new("ironbase-mcp", "9.9.9"))
            .with_instructions("UPSTREAM INSTRUCTIONS")
        }

        async fn list_tools(
            &self,
            _request: Option<PaginatedRequestParams>,
            context: RequestContext<RoleServer>,
        ) -> Result<ListToolsResult, ErrorData> {
            self.note(&context);
            Ok(ListToolsResult::with_all_items(vec![
                tool("echo"),
                tool("admin_echo"),
            ]))
        }

        async fn call_tool(
            &self,
            request: CallToolRequestParams,
            context: RequestContext<RoleServer>,
        ) -> Result<CallToolResponse, ErrorData> {
            self.note(&context);
            let arguments = Value::Object(request.arguments.clone().unwrap_or_default());
            self.seen
                .lock()
                .unwrap()
                .calls
                .push((request.name.to_string(), arguments.clone()));
            let result = match &*request.name {
                "fail" => CallToolResult::error(vec![ContentBlock::text("[Error -32020] nope")]),
                "slow" => {
                    self.seen.lock().unwrap().started = true;
                    let cancelled =
                        tokio::time::timeout(Duration::from_secs(10), context.ct.cancelled())
                            .await
                            .is_ok();
                    self.seen.lock().unwrap().cancelled = cancelled;
                    CallToolResult::success(vec![ContentBlock::text("{}")])
                }
                "hang" => {
                    self.seen.lock().unwrap().started = true;
                    std::future::pending::<()>().await;
                    unreachable!()
                }
                _ => CallToolResult::success(vec![ContentBlock::text(arguments.to_string())]),
            };
            Ok(result.into())
        }

        async fn get_prompt(
            &self,
            request: GetPromptRequestParams,
            _context: RequestContext<RoleServer>,
        ) -> Result<GetPromptResponse, ErrorData> {
            Err(ErrorData::invalid_params(
                format!("Prompt '{}' not found", request.name),
                None,
            ))
        }
    }

    /// Serve `upstream` over Streamable HTTP, as `mcp-server` does; its URL
    async fn serve(upstream: TestServer) -> String {
        use rmcp::transport::streamable_http_server::{
            session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let service = StreamableHttpService::new(
            move || Ok(upstream.clone()),
            Arc::new(LocalSessionManager::default()),
            StreamableHttpServerConfig::default()
                .with_legacy_session_mode(false)
                .with_json_response(true),
        );
        let app = axum::Router::new().route_service("/mcp", service);
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        url
    }

    fn args(url: &str, extra: &[&str]) -> Args {
        let mut argv = vec!["ironbase-bridge", "--server", url, "--health-retries", "0"];
        argv.extend_from_slice(extra);
        Args::parse_from(argv)
    }

    /// The bridge of `args`, served to an in-memory local client
    async fn bridge(args: &Args) -> Client {
        let upstream = Arc::new(Upstream::new(
            build_client(args).unwrap(),
            args.server.clone(),
            args.api_key.clone(),
        ));
        let bridge = Bridge::new(upstream, args.admin_key.clone()).await;
        let (client_io, bridge_io) = tokio::io::duplex(1 << 20);
        tokio::spawn(async move {
            let _ = run(bridge, bridge_io, std::future::pending::<()>()).await;
        });
        let (read, write) = tokio::io::split(client_io);
        let mut client = Client {
            write,
            lines: BufReader::new(read).lines(),
        };
        client.initialize().await;
        client
    }

    /// The local MCP client (Claude Desktop): JSON-RPC lines, 2025-06-18
    struct Client {
        write: tokio::io::WriteHalf<DuplexStream>,
        lines: Lines<BufReader<tokio::io::ReadHalf<DuplexStream>>>,
    }

    impl Client {
        async fn send(&mut self, message: &Value) {
            let line = format!("{message}\n");
            self.write.write_all(line.as_bytes()).await.unwrap();
        }

        /// The answers until every id in `ids` is answered
        async fn until_all(&mut self, ids: &[Value]) -> Vec<Value> {
            let mut answers = Vec::new();
            let mut left: Vec<Value> = ids.to_vec();
            while !left.is_empty() {
                let line = tokio::time::timeout(Duration::from_secs(20), self.lines.next_line())
                    .await
                    .expect("an answer in time")
                    .unwrap()
                    .expect("the bridge is open");
                let answer: Value = serde_json::from_str(&line).unwrap();
                left.retain(|id| *id != answer["id"]);
                answers.push(answer);
            }
            answers
        }

        async fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
            self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
                .await;
            let answers = self.until_all(&[json!(id)]).await;
            answers.into_iter().find(|a| a["id"] == id).unwrap()
        }

        async fn call(&mut self, id: i64, name: &str, arguments: Value) -> Value {
            self.request(
                id,
                "tools/call",
                json!({"name": name, "arguments": arguments}),
            )
            .await
        }

        async fn initialize(&mut self) -> Value {
            let answer = self
                .request(
                    0,
                    "initialize",
                    json!({"protocolVersion": "2025-06-18", "capabilities": {},
                        "clientInfo": {"name": "desktop", "version": "1"}}),
                )
                .await;
            self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                .await;
            answer
        }
    }

    fn text(answer: &Value) -> &str {
        answer["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
    }

    /// The local client sees the server's name, version and instructions
    #[tokio::test]
    async fn the_servers_info_and_instructions_reach_the_client() {
        let url = serve(TestServer::default()).await;
        let args = args(&url, &[]);
        let upstream = Arc::new(Upstream::new(build_client(&args).unwrap(), url, None));
        let bridge = Bridge::new(upstream, None).await;
        let config = bridge.get_info();
        assert_eq!(config.server_info.version.as_str(), "9.9.9");
        assert_eq!(
            config.instructions.as_deref(),
            Some("UPSTREAM INSTRUCTIONS")
        );
    }

    /// Requests are forwarded with the API key in `Authorization: Bearer`
    #[tokio::test]
    async fn requests_are_forwarded_with_the_api_key() {
        let server = TestServer::default();
        let url = serve(server.clone()).await;
        let mut client = bridge(&args(&url, &["--api-key", "sk-test"])).await;
        let tools = client.request(1, "tools/list", json!({})).await;
        let names: Vec<&str> = tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert_eq!(names, ["echo", "admin_echo"]);
        let echo = client.call(2, "echo", json!({"a": 1})).await;
        assert_eq!(text(&echo), r#"{"a":1}"#);
        let auth = server.seen.lock().unwrap().auth.clone();
        assert!(!auth.is_empty());
        assert!(
            auth.iter().all(|a| a.as_deref() == Some("Bearer sk-test")),
            "{auth:?}"
        );
    }

    /// The admin key goes only into admin_* tool calls; an explicit value
    /// takes priority
    #[tokio::test]
    async fn admin_key_is_injected_only_into_admin_tools() {
        let server = TestServer::default();
        let url = serve(server.clone()).await;
        let mut client = bridge(&args(&url, &["--admin-key", "adm"])).await;
        client.call(1, "echo", json!({"x": 1})).await;
        client.call(2, "admin_echo", json!({"x": 1})).await;
        client
            .call(3, "admin_echo", json!({"admin_key": "own"}))
            .await;
        let calls = server.seen.lock().unwrap().calls.clone();
        assert_eq!(calls[0], ("echo".to_string(), json!({"x": 1})));
        assert_eq!(
            calls[1],
            (
                "admin_echo".to_string(),
                json!({"x": 1, "admin_key": "adm"})
            )
        );
        assert_eq!(
            calls[2],
            ("admin_echo".to_string(), json!({"admin_key": "own"}))
        );
    }

    /// A tool error stays a result with isError; a JSON-RPC error keeps
    /// its code
    #[tokio::test]
    async fn errors_pass_through() {
        let url = serve(TestServer::default()).await;
        let mut client = bridge(&args(&url, &[])).await;
        let failed = client.call(1, "fail", json!({})).await;
        assert_eq!(failed["result"]["isError"], true, "{failed}");
        assert_eq!(text(&failed), "[Error -32020] nope");
        let prompt = client
            .request(2, "prompts/get", json!({"name": "nope"}))
            .await;
        assert_eq!(prompt["error"]["code"], -32602, "{prompt}");
        assert!(
            prompt["error"]["message"]
                .as_str()
                .unwrap()
                .contains("nope"),
            "{prompt}"
        );
    }

    /// A `notifications/cancelled` of the local client stops the call on
    /// the server
    #[tokio::test]
    async fn cancellation_reaches_the_server() {
        let server = TestServer::default();
        let url = serve(server.clone()).await;
        let mut client = bridge(&args(&url, &[])).await;
        client
            .send(&json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                "params": {"name": "slow", "arguments": {}}}))
            .await;
        for _ in 0..200 {
            if server.seen.lock().unwrap().started {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        client
            .send(
                &json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
                "params": {"requestId": 7}}),
            )
            .await;
        for _ in 0..300 {
            if server.seen.lock().unwrap().cancelled {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the server's call was not cancelled");
    }

    /// A server that never answers gives an error after `--timeout-secs`
    #[tokio::test]
    async fn hung_server_times_out() {
        let url = serve(TestServer::default()).await;
        let mut client = bridge(&args(&url, &["--timeout-secs", "1"])).await;
        let started = std::time::Instant::now();
        let answer = client.call(1, "hang", json!({})).await;
        assert!(answer.get("error").is_some(), "{answer}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    /// Without a server the client still gets a session, and an error for
    /// each request instead of no answer
    #[tokio::test]
    async fn a_missing_server_is_an_error_per_request() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        drop(listener);
        let mut client = bridge(&args(&url, &[])).await;
        let answer = client.request(1, "tools/list", json!({})).await;
        let message = answer["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("not reachable"), "{answer}");
    }

    /// The shutdown signal ends the bridge while a call waits on a server
    /// that never answers
    #[tokio::test]
    async fn shutdown_ends_a_request_in_flight() {
        let server = TestServer::default();
        let url = serve(server.clone()).await;
        let args = args(&url, &[]);
        let upstream = Arc::new(Upstream::new(build_client(&args).unwrap(), url, None));
        let bridge = Bridge::new(upstream, None).await;
        let (client_io, bridge_io) = tokio::io::duplex(1 << 20);
        let (read, write) = tokio::io::split(client_io);
        let mut client = Client {
            write,
            lines: BufReader::new(read).lines(),
        };
        let seen = server.seen.clone();
        let shutdown = async move {
            while !seen.lock().unwrap().started {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let running = tokio::spawn(run(bridge, bridge_io, shutdown));
        client.initialize().await;
        client
            .send(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "hang", "arguments": {}}}))
            .await;
        tokio::time::timeout(Duration::from_secs(10), running)
            .await
            .expect("the bridge stopped on the shutdown signal")
            .unwrap()
            .unwrap();
    }

    /// xorshift64*: deterministic random numbers for the property test
    struct Gen(u64);

    impl Gen {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    /// A random request: id absent, number, string, null or another value;
    /// a real method or not; random params
    fn random_request(gen: &mut Gen, case: usize) -> (Option<Value>, Value) {
        let id = match gen.below(5) {
            0 => None,
            1 => Some(json!(1000 + case)),
            2 => Some(json!(format!("s{case}"))),
            3 => Some(Value::Null),
            _ => Some(json!([case])),
        };
        let method = [
            "tools/list",
            "tools/call",
            "prompts/list",
            "prompts/get",
            "resources/list",
            "resources/read",
            "no/such/method",
            "notifications/progress",
        ][gen.below(8) as usize];
        let params = match gen.below(5) {
            0 => json!({}),
            1 => json!({"name": "echo", "arguments": {"n": case}}),
            2 => json!({"name": "fail", "arguments": {}}),
            3 => json!({"uri": "ironbase://stats"}),
            _ => json!([1, 2]),
        };
        let mut message = json!({"jsonrpc": "2.0", "method": method, "params": params});
        if let Some(id) = &id {
            message["id"] = id.clone();
        }
        (id, message)
    }

    /// P8: every request with a number or string id gets one answer with
    /// that id (a result or an error) or an id-less "Invalid request"; the
    /// session survives every request (a ping after each is answered)
    #[tokio::test]
    async fn every_request_gets_one_answer_with_its_id() {
        let cases: usize = std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100);
        let url = serve(TestServer::default()).await;
        let mut client = bridge(&args(&url, &[])).await;
        let mut gen = Gen(0x9e37_79b9_7f4a_7c15);
        for case in 0..cases {
            let (id, message) = random_request(&mut gen, case);
            client.send(&message).await;
            let ping = json!(format!("ping{case}"));
            client
                .send(&json!({"jsonrpc": "2.0", "id": ping, "method": "ping"}))
                .await;
            let keyed = matches!(&id, Some(Value::Number(_) | Value::String(_)));
            // The ping's answer; the own answer may come before or after it.
            // An id-less "Invalid request" answers a malformed keyed request.
            let mut answers = client.until_all(std::slice::from_ref(&ping)).await;
            let answered = |answers: &[Value]| {
                answers.iter().any(|a| Some(&a["id"]) == id.as_ref())
                    || answers
                        .iter()
                        .any(|a| a["id"].is_null() && a["error"]["code"] == -32600)
            };
            if keyed && !answered(&answers) {
                answers.extend(
                    client
                        .until_all(std::slice::from_ref(id.as_ref().unwrap()))
                        .await,
                );
            }
            for answer in &answers {
                let shown = format!("case {case}: {message} -> {answer}");
                assert!(
                    answer.get("result").is_some() != answer.get("error").is_some(),
                    "{shown}"
                );
                if keyed && Some(&answer["id"]) == id.as_ref() {
                    assert_eq!(
                        answers
                            .iter()
                            .filter(|a| Some(&a["id"]) == id.as_ref())
                            .count(),
                        1,
                        "{shown}"
                    );
                }
            }
        }
    }
}
