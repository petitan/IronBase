// MCP IronBase Server - Main entry point
//
// A lightweight MCP server that wraps IronBase document database.
// Supports both stdio (for Claude Desktop) and HTTP modes.
// Can be installed as a system service on Windows (Service), Linux (systemd), and macOS (launchd).

// Use jemalloc on Unix for better memory management
// - Better fragmentation handling for large allocations
// - Optional background threads for faster memory return to OS (when enabled via MALLOC_CONF)
#[cfg(unix)]
use tikv_jemallocator::Jemalloc;

#[cfg(unix)]
#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

use mcp_ironbase::{
    dispatch_tool, get_prompt_content, get_prompts_list, get_resources_list,
    get_tools_list_filtered, http_server, read_resource, service, IronBaseAdapter, VERSION,
};

// ============================================================
// PANIC HANDLER - Ensure graceful shutdown on crash
// ============================================================

/// Install a global panic handler that:
/// 1. Logs the panic to stderr with detailed diagnostics
/// 2. Attempts to flush any pending data
/// 3. Lets the normal panic unwinding continue (to run Drop implementations)
///
/// FIX #2: Don't call exit() - let panic propagate so destructors run.
/// This helps prevent data corruption by ensuring Drop implementations
/// (like database flush) are executed before the process terminates.
fn install_panic_handler() {
    let default_hook = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |panic_info| {
        // Log panic information to stderr
        eprintln!("\n=== IRONBASE MCP SERVER PANIC ===");
        eprintln!("Version: {}", VERSION);
        eprintln!("Time: {:?}", std::time::SystemTime::now());

        // Get panic location
        if let Some(location) = panic_info.location() {
            eprintln!(
                "Location: {}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            );
        }

        // Get panic message
        if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            eprintln!("Message: {}", s);
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            eprintln!("Message: {}", s);
        }

        // Get backtrace if available
        eprintln!("Backtrace:\n{}", std::backtrace::Backtrace::force_capture());
        eprintln!("=================================\n");

        // Force stderr flush BEFORE calling default hook
        let _ = std::io::stderr().flush();

        // Call the default panic hook - this will print to stderr and
        // allow normal panic unwinding to continue, running Drop implementations.
        // Do NOT call exit() here - that would skip destructors and potentially
        // leave the database in an inconsistent state.
        default_hook(panic_info);

        // Note: After default_hook returns, the normal Rust panic behavior continues:
        // - panic=unwind (default): Stack unwinding runs Drop implementations
        // - panic=abort: Process aborts immediately (but that's configured at compile time)
        //
        // We intentionally do NOT call std::process::exit() because:
        // 1. It would skip Drop implementations (database flush, file closes)
        // 2. The default panic behavior already terminates the process
        // 3. Exit code 101 is the standard panic exit code on Unix
    }));
}

// ============================================================
// CLI Definition
// ============================================================

#[derive(Parser)]
#[command(name = "mcp-ironbase-server")]
#[command(author, version = VERSION, about = "MCP server for IronBase document database")]
struct Cli {
    /// Config file path
    #[arg(short, long, env = "MCP_CONFIG", default_value = "config.toml")]
    config: PathBuf,

    /// Server port (overrides config)
    #[arg(short, long, env = "MCP_PORT")]
    port: Option<u16>,

    /// Server host (overrides config)
    #[arg(short = 'H', long, env = "MCP_HOST")]
    host: Option<String>,

    /// Database file path (overrides config)
    #[arg(short, long, env = "IRONBASE_PATH")]
    db: Option<PathBuf>,

    /// Admin key for protected operations
    #[arg(long, env = "IRONBASE_ADMIN_KEY")]
    admin_key: Option<String>,

    /// Run in stdio mode (for Claude Desktop)
    #[arg(long)]
    stdio: bool,

    /// Force re-embedding of all auto-embed collections on startup
    #[arg(long)]
    force_reembed: bool,

    /// Run as Windows service (internal use)
    #[arg(long, hide = true)]
    service: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Install as system service
    Install,
    /// Uninstall system service
    Uninstall,
    /// Start the service
    Start,
    /// Stop the service
    Stop,
    /// Check service status
    Status,
}

#[tokio::main]
async fn main() {
    // Install panic handler FIRST - before any other code runs
    install_panic_handler();

    let cli = Cli::parse();

    // Handle subcommands first
    if let Some(cmd) = cli.command {
        match cmd {
            Commands::Install => match service::install() {
                Ok(()) => std::process::exit(0),
                Err(e) => {
                    eprintln!("Error installing service: {}", e);
                    std::process::exit(1);
                }
            },
            Commands::Uninstall => match service::uninstall() {
                Ok(()) => std::process::exit(0),
                Err(e) => {
                    eprintln!("Error uninstalling service: {}", e);
                    std::process::exit(1);
                }
            },
            Commands::Start => match service::start() {
                Ok(()) => std::process::exit(0),
                Err(e) => {
                    eprintln!("Error starting service: {}", e);
                    std::process::exit(1);
                }
            },
            Commands::Stop => match service::stop() {
                Ok(()) => std::process::exit(0),
                Err(e) => {
                    eprintln!("Error stopping service: {}", e);
                    std::process::exit(1);
                }
            },
            Commands::Status => match service::status() {
                Ok(status) => {
                    println!("Service status: {}", status);
                    std::process::exit(0);
                }
                Err(e) => {
                    eprintln!("Error checking status: {}", e);
                    std::process::exit(1);
                }
            },
        }
    }

    // Handle --service flag (Windows SCM)
    if cli.service {
        #[cfg(windows)]
        {
            if let Err(e) = service::windows::run_as_service() {
                eprintln!("Service error: {}", e);
                std::process::exit(1);
            }
            std::process::exit(0);
        }
        #[cfg(not(windows))]
        {
            eprintln!("--service flag is only available on Windows");
            std::process::exit(1);
        }
    }

    // Handle --stdio mode
    if cli.stdio {
        run_stdio_server(&cli);
        return;
    }

    // Set environment variables for HTTP server to pick up
    if let Some(port) = cli.port {
        std::env::set_var("MCP_PORT", port.to_string());
    }
    if let Some(host) = &cli.host {
        std::env::set_var("MCP_HOST", host);
    }
    if let Some(db) = &cli.db {
        std::env::set_var("IRONBASE_PATH", db.to_string_lossy().to_string());
    }
    if let Some(admin_key) = &cli.admin_key {
        std::env::set_var("IRONBASE_ADMIN_KEY", admin_key);
    }
    std::env::set_var("MCP_CONFIG", cli.config.to_string_lossy().to_string());
    if cli.force_reembed {
        std::env::set_var("IRONBASE_FORCE_REEMBED", "1");
    }

    // Default: run HTTP server
    http_server::run_http_server().await;
}

// ============================================================
// PLATFORM-SPECIFIC DEFAULT DATABASE PATH
// ============================================================

/// Get the default database path for the current platform.
/// - Windows: %LOCALAPPDATA%\IronBase\data\ironbase_data.mlite
/// - Linux: /var/lib/ironbase/ironbase_data.mlite
/// - macOS: /usr/local/var/ironbase/ironbase_data.mlite
///
/// BUG #13 fix: Log warnings when directory creation fails instead of silent ignore
fn get_default_db_path() -> String {
    #[cfg(target_os = "windows")]
    {
        // Try LOCALAPPDATA first (user context), then PROGRAMDATA (service context)
        // LocalSystem service account does NOT have LOCALAPPDATA environment variable!
        let base_path = if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            // User context - use LOCALAPPDATA
            PathBuf::from(local_app_data).join("IronBase").join("data")
        } else if let Ok(program_data) = std::env::var("PROGRAMDATA") {
            // Service context (LocalSystem) - use ProgramData
            PathBuf::from(program_data).join("IronBase")
        } else {
            // Ultimate fallback
            PathBuf::from("C:\\ProgramData\\IronBase")
        };

        // Create directory if it doesn't exist
        if let Err(e) = std::fs::create_dir_all(&base_path) {
            eprintln!(
                "Warning: Failed to create data directory {:?}: {}",
                base_path, e
            );
        }
        return base_path
            .join("ironbase_data.mlite")
            .to_string_lossy()
            .to_string();
    }

    #[cfg(target_os = "macos")]
    {
        let path = PathBuf::from("/usr/local/var/ironbase/ironbase_data.mlite");
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "Warning: Failed to create data directory {:?}: {}",
                    parent, e
                );
            }
        }
        return path.to_string_lossy().to_string();
    }

    #[cfg(target_os = "linux")]
    {
        let path = PathBuf::from("/var/lib/ironbase/ironbase_data.mlite");
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                eprintln!(
                    "Warning: Failed to create data directory {:?}: {}",
                    parent, e
                );
            }
        }
        return path.to_string_lossy().to_string();
    }

    // Fallback for other platforms
    #[allow(unreachable_code)]
    "ironbase_data.mlite".to_string()
}

// ============================================================
// STDIO MODE (for Claude Desktop)
// ============================================================

/// Read the stdio server's config file as a TOML table.
///
/// The path is resolved by `http_server::resolve_config_path`, the same helper
/// HTTP mode uses: `--config` / `MCP_CONFIG` (default `config.toml` in the
/// working directory), else `config.toml` next to the executable.
fn load_stdio_config_table(requested: &std::path::Path) -> Option<toml::Table> {
    read_config_table(&http_server::resolve_config_path(requested))
}

/// Read `path` as a TOML table. A missing file yields `None` silently; an
/// unreadable or unparsable one yields `None` with a warning on stderr, and
/// the stdio server runs on defaults (embedding disabled, default compaction).
fn read_config_table(path: &std::path::Path) -> Option<toml::Table> {
    if !path.exists() {
        return None;
    }
    eprintln!("Config file: {}", path.display());
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!(
                "Warning: Failed to read config {}: {} ([embedding] and [compaction] not loaded)",
                path.display(),
                e
            );
            return None;
        }
    };
    match content.replace("\r\n", "\n").parse::<toml::Table>() {
        Ok(table) => Some(table),
        Err(e) => {
            eprintln!(
                "Warning: Failed to parse config {}: {} ([embedding] and [compaction] not loaded)",
                path.display(),
                e
            );
            None
        }
    }
}

fn run_stdio_server(cli: &Cli) {
    // Stderr for logging (stdout is for MCP protocol)
    eprintln!("MCP IronBase Server v{} (stdio mode)", VERSION);

    // Get database path: CLI > env > platform default
    let db_path = cli
        .db
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| std::env::var("IRONBASE_PATH").ok())
        .unwrap_or_else(get_default_db_path);

    eprintln!("Database path: {}", db_path);

    // Initialize adapter
    let adapter = match IronBaseAdapter::new(&db_path) {
        Ok(a) => Arc::new(a),
        Err(e) => {
            eprintln!("Failed to create adapter: {}", e);
            std::process::exit(1);
        }
    };

    // Warm up collections (initialize index managers)
    eprintln!("Warming up collections...");
    let (count, elapsed) = adapter.warm_up();
    eprintln!(
        "Warmed up {} collections in {:.2}s",
        count,
        elapsed.as_secs_f64()
    );

    // Config file: --config / MCP_CONFIG, else config.toml next to the
    // executable — resolved exactly like HTTP mode (`load_config`)
    let toml_table = load_stdio_config_table(&cli.config);

    // Initialize embedding manager from [embedding] config section.
    // Explicit configuration is required — no implicit defaults.
    let embedding_manager: Option<Arc<mcp_ironbase::EmbeddingManager>> = {
        let embedding_config: Option<mcp_ironbase::http_server::EmbeddingTomlConfig> = toml_table
            .as_ref()
            .and_then(|t| t.get("embedding"))
            .and_then(|v| v.clone().try_into().ok());

        if let Some(ref emb_config) = embedding_config {
            if let Some(batch_size) = emb_config.batch_size {
                mcp_ironbase::tools::defaults::set_configured_batch_size(batch_size);
            }
        }

        if let Some(ref emb_config) = embedding_config {
            match mcp_ironbase::create_embedding_from_config(emb_config) {
                Ok(manager) if manager.has_providers() => {
                    eprintln!(
                        "Embedding manager initialized from [embedding] config: provider={}",
                        emb_config.provider.as_deref().unwrap_or("?")
                    );
                    Some(Arc::new(manager))
                }
                Ok(_) => {
                    eprintln!(
                        "Warning: Embedding provider '{}' configured but no providers loaded",
                        emb_config.provider.as_deref().unwrap_or("?")
                    );
                    None
                }
                Err(e) => {
                    eprintln!("Warning: Failed to initialize embedding from config: {}", e);
                    None
                }
            }
        } else {
            eprintln!("No [embedding] section in config, embeddings disabled");
            None
        }
    };

    // Initialize job manager for async operations
    let job_manager_instance = Arc::new(mcp_ironbase::JobManager::new());
    let job_manager_for_shutdown = job_manager_instance.clone();
    let job_manager: Option<Arc<mcp_ironbase::JobManager>> = Some(job_manager_instance);
    eprintln!("Job manager initialized");

    // Check for embedding model/preprocessing changes and start re-embedding if needed
    mcp_ironbase::tools::auto_embed::check_model_changes_and_reembed(
        &adapter,
        &embedding_manager,
        &job_manager,
        cli.force_reembed,
    );

    // Load auto-compact config from config.toml [compaction] section (same pattern as [rag])
    let auto_compact_config: mcp_ironbase::compaction::AutoCompactConfig = toml_table
        .as_ref()
        .and_then(|t| t.get("compaction"))
        .map(|v| v.clone().try_into().unwrap_or_default())
        .unwrap_or_default();

    // Background maintenance: periodic checkpoint (60 s) and bloat-triggered
    // compaction, scheduled by the core (the same in HTTP mode)
    let maintenance = mcp_ironbase::compaction::spawn_server_maintenance(
        adapter.clone(),
        job_manager.clone(),
        &auto_compact_config,
    );

    eprintln!("Ready for requests...");

    // Read from stdin line by line
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    // MCP lifecycle state: track if initialize has been called
    let mut initialized = false;

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("Read error: {}", e);
                continue;
            }
        };

        // Skip empty lines
        if line.trim().is_empty() {
            continue;
        }

        // Parse request
        let request: McpRequest = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let error_response =
                    create_error_response(-32700, &format!("Parse error: {}", e), None);
                // BUG #14 fix: Handle JSON serialization errors gracefully
                let response_str = serde_json::to_string(&error_response).unwrap_or_else(|_| {
                    r#"{"jsonrpc":"2.0","error":{"code":-32700,"message":"Parse error"}}"#
                        .to_string()
                });
                let _ = writeln!(stdout, "{}", response_str);
                let _ = stdout.flush();
                continue;
            }
        };

        // Handle request with lifecycle enforcement
        if let Some(response) = handle_request(
            &request,
            &adapter,
            &embedding_manager,
            &job_manager,
            &mut initialized,
        ) {
            // BUG #14 fix: Handle JSON serialization errors gracefully
            let response_str = serde_json::to_string(&response).unwrap_or_else(|e| {
                eprintln!("Response serialization error: {}", e);
                format!(r#"{{"jsonrpc":"2.0","error":{{"code":-32603,"message":"Serialization error: {}"}}}}"#, e)
            });
            // Write response only for requests, not notifications
            if let Err(e) = writeln!(stdout, "{}", response_str) {
                eprintln!("Write error: {}", e);
            }
            let _ = stdout.flush();
        }
        // Notifications (no id) get no response - this is correct per JSON-RPC spec
    }

    // Graceful shutdown when stdin is closed (EOF)
    eprintln!("Shutting down gracefully...");

    // 1. Stop the background maintenance (no checkpoint may race the close)
    if let Some(handle) = maintenance {
        handle.stop();
    }

    // 2. Stop all background jobs and wait for threads to complete
    let completed = job_manager_for_shutdown.shutdown();
    if completed > 0 {
        eprintln!("Stopped {} background job threads", completed);
    }

    // 3. Close the adapter (flush indexes)
    if let Err(e) = adapter.close() {
        eprintln!("Error closing database: {}", e);
    } else {
        eprintln!("Database closed cleanly");
    }
    eprintln!("Server stopped");
}

fn handle_request(
    request: &McpRequest,
    adapter: &Arc<IronBaseAdapter>,
    embedding_manager: &Option<Arc<mcp_ironbase::EmbeddingManager>>,
    job_manager: &Option<Arc<mcp_ironbase::JobManager>>,
    initialized: &mut bool,
) -> Option<McpResponse> {
    let has_null_id = matches!(&request.id, Some(v) if v.is_null());
    // Check if this is a notification (no id) - notifications get no response per JSON-RPC spec
    let is_notification = request.id.is_none();

    if has_null_id {
        return Some(create_error_response(
            -32600,
            "Invalid request: id must be omitted for notifications",
            Some(serde_json::Value::Null),
        ));
    }

    // MCP lifecycle enforcement: only allow initialize and ping before initialization
    // Per spec: "The initialization phase MUST be the first interaction"
    if !*initialized
        && request.method != "initialize"
        && request.method != "ping"
        && !request.method.starts_with("notifications/")
    {
        if is_notification {
            return None;
        }
        return Some(create_error_response(
            -32002, // Server not initialized (custom error code)
            "Server not initialized. Call 'initialize' first.",
            request.id.clone(),
        ));
    }

    match request.method.as_str() {
        "initialize" => {
            if is_notification {
                return None;
            }
            *initialized = true;
            eprintln!("Server initialized");
            // BUG #14 fix: Handle serialization error gracefully
            let init_result = serde_json::to_value(InitializeResult {
                protocol_version: "2025-06-18".to_string(),
                capabilities: Capabilities {
                    tools: serde_json::json!({"listChanged": false}),
                    prompts: serde_json::json!({"listChanged": false}),
                    resources: serde_json::json!({"subscribe": false, "listChanged": true}),
                },
                server_info: ServerInfo {
                    name: "ironbase-mcp".to_string(),
                    version: VERSION.to_string(),
                },
            })
            .unwrap_or_else(|e| {
                eprintln!("Initialize result serialization error: {}", e);
                serde_json::json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "serverInfo": {"name": "ironbase-mcp", "version": VERSION}
                })
            });
            Some(create_success_response(init_result, request.id.clone()))
        }

        "initialized" | "notifications/initialized" => {
            // This is a notification - NO RESPONSE per JSON-RPC spec
            eprintln!("Received initialized notification (no response sent)");
            None
        }

        "ping" => {
            // Keep-alive ping - allowed before initialization
            if is_notification {
                return None;
            }
            Some(create_success_response(
                serde_json::json!({}),
                request.id.clone(),
            ))
        }

        "notifications/cancelled" => {
            // This is a notification - NO RESPONSE per JSON-RPC spec
            eprintln!("Received cancelled notification (no response sent)");
            None
        }

        "tools/list" => {
            let restrict_admin = std::env::var("MCP_STDIO_RESTRICT_TOOLS")
                .map(|v| !v.is_empty() && v != "0" && v.to_lowercase() != "false")
                .unwrap_or(false);
            let is_localhost = !restrict_admin;
            if is_notification {
                return None;
            }
            Some(create_success_response(
                get_tools_list_filtered(is_localhost),
                request.id.clone(),
            ))
        }

        "tools/call" => {
            let params: ToolsCallParams = match serde_json::from_value(request.params.clone()) {
                Ok(p) => p,
                Err(e) => {
                    if is_notification {
                        return None;
                    }
                    return Some(create_error_response(
                        -32602,
                        &format!("Invalid params: {}", e),
                        request.id.clone(),
                    ));
                }
            };

            let arguments = params.arguments.unwrap_or_else(|| serde_json::json!({}));

            // Note: stdio mode doesn't support cancellation (None cancel_flag)
            match dispatch_tool(
                &params.name,
                arguments,
                adapter,
                None,
                None,
                None,
                None,
                embedding_manager,
                job_manager,
            ) {
                Ok(result) => {
                    if is_notification {
                        return None;
                    }
                    let response = serde_json::json!({
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&result).unwrap_or_else(|_| "{}".to_string())
                        }]
                    });
                    Some(create_success_response(response, request.id.clone()))
                }
                Err(e) => {
                    if is_notification {
                        return None;
                    }
                    // MCP spec: Tool errors MUST be returned as success with isError: true
                    // JSON-RPC errors are only for protocol-level errors (parse, method not found, etc.)
                    // See: https://modelcontextprotocol.io/specification/2025-06-18/schema
                    let response = serde_json::json!({
                        "content": [{
                            "type": "text",
                            "text": format!("[Error {}] {}", e.code.code(), e)
                        }],
                        "isError": true
                    });
                    Some(create_success_response(response, request.id.clone()))
                }
            }
        }

        "prompts/list" => Some(create_success_response(
            {
                if is_notification {
                    return None;
                }
                get_prompts_list()
            },
            request.id.clone(),
        )),

        "prompts/get" => {
            if is_notification {
                return None;
            }
            let params: PromptsGetParams = match serde_json::from_value(request.params.clone()) {
                Ok(p) => p,
                Err(e) => {
                    return Some(create_error_response(
                        -32602,
                        &format!("Invalid params: {}", e),
                        request.id.clone(),
                    ));
                }
            };

            let arguments = params.arguments.unwrap_or_else(|| serde_json::json!({}));

            match get_prompt_content(&params.name, &arguments) {
                Some(content) => Some(create_success_response(content, request.id.clone())),
                None => Some(create_error_response(
                    -32602,
                    &format!("Prompt '{}' not found", params.name),
                    request.id.clone(),
                )),
            }
        }

        "resources/list" => Some(create_success_response(
            {
                if is_notification {
                    return None;
                }
                get_resources_list(adapter)
            },
            request.id.clone(),
        )),

        "resources/read" => {
            if is_notification {
                return None;
            }
            #[derive(Deserialize)]
            struct ResourcesReadParams {
                uri: String,
            }

            let params: ResourcesReadParams = match serde_json::from_value(request.params.clone()) {
                Ok(p) => p,
                Err(e) => {
                    return Some(create_error_response(
                        -32602,
                        &format!("Invalid params: {}", e),
                        request.id.clone(),
                    ));
                }
            };

            match read_resource(adapter, &params.uri) {
                Ok(content) => Some(create_success_response(content, request.id.clone())),
                Err(e) => Some(create_error_response(-32602, &e, request.id.clone())),
            }
        }

        // Unknown method - but if it's a notification, don't respond
        _ if is_notification => {
            eprintln!(
                "Unknown notification: {} (no response sent)",
                request.method
            );
            None
        }

        _ => Some(create_error_response(
            -32601,
            &format!("Method not found: {}", request.method),
            request.id.clone(),
        )),
    }
}

/// Create a JSON-RPC 2.0 success response
/// ALWAYS includes jsonrpc: "2.0" and id field per spec
fn create_success_response(
    result: serde_json::Value,
    id: Option<serde_json::Value>,
) -> McpResponse {
    McpResponse::Success {
        jsonrpc: "2.0".to_string(),
        id: id.unwrap_or(serde_json::Value::Null),
        result,
    }
}

/// Create a JSON-RPC 2.0 error response
/// ALWAYS includes jsonrpc: "2.0" and id field per spec
fn create_error_response(code: i32, message: &str, id: Option<serde_json::Value>) -> McpResponse {
    McpResponse::Error {
        jsonrpc: "2.0".to_string(),
        id: id.unwrap_or(serde_json::Value::Null),
        error: McpErrorResponse {
            code,
            message: message.to_string(),
            data: None,
        },
    }
}

// ============================================================
// Shared Types (for stdio mode)
// ============================================================

#[derive(Debug, Deserialize)]
struct McpRequest {
    #[serde(default)]
    #[allow(dead_code)] // Required for JSON-RPC 2.0 deserialization
    jsonrpc: Option<String>,
    #[serde(default)]
    id: Option<serde_json::Value>,
    method: String,
    #[serde(default)]
    params: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct ToolsCallParams {
    name: String,
    #[serde(default)]
    arguments: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct PromptsGetParams {
    name: String,
    #[serde(default)]
    arguments: Option<serde_json::Value>,
}

/// JSON-RPC 2.0 Response
/// CRITICAL: jsonrpc and id fields are REQUIRED per spec - never skip them
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum McpResponse {
    Success {
        jsonrpc: String,       // ALWAYS "2.0" - required by JSON-RPC 2.0 spec
        id: serde_json::Value, // ALWAYS present (null if unknown) - required for requests
        result: serde_json::Value,
    },
    Error {
        jsonrpc: String,       // ALWAYS "2.0" - required by JSON-RPC 2.0 spec
        id: serde_json::Value, // ALWAYS present (null if unknown) - required for requests
        error: McpErrorResponse,
    },
}

#[derive(Debug, Serialize)]
struct McpErrorResponse {
    code: i32,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
struct InitializeResult {
    #[serde(rename = "protocolVersion")]
    protocol_version: String,
    capabilities: Capabilities,
    #[serde(rename = "serverInfo")]
    server_info: ServerInfo,
}

#[derive(Debug, Serialize)]
struct Capabilities {
    tools: serde_json::Value,
    prompts: serde_json::Value,
    resources: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct ServerInfo {
    name: String,
    version: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--stdio --config <path>` must load `[embedding]` and `[compaction]`
    /// from that path (it was ignored: stdio read only `MCP_CONFIG`).
    #[test]
    fn stdio_config_table_uses_cli_config_path() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("custom-config.toml");
        std::fs::write(
            &config_path,
            "[embedding]\r\nprovider = \"ollama\"\r\n\r\n[compaction]\r\nenabled = false\r\n",
        )
        .unwrap();

        let cli = Cli::try_parse_from([
            "mcp-ironbase-server",
            "--stdio",
            "--config",
            config_path.to_str().unwrap(),
        ])
        .unwrap();
        assert!(cli.stdio);

        let table = load_stdio_config_table(&cli.config).expect("config file must be loaded");
        assert_eq!(
            table["embedding"]["provider"].as_str(),
            Some("ollama"),
            "[embedding] must come from the --config file"
        );
        assert_eq!(
            table["compaction"]["enabled"].as_bool(),
            Some(false),
            "[compaction] must come from the --config file"
        );
    }

    #[test]
    fn read_config_table_is_none_for_missing_file() {
        // `read_config_table` takes the resolved path, so the result does not
        // depend on a config.toml next to the test executable
        let dir = tempfile::tempdir().unwrap();
        assert!(read_config_table(&dir.path().join("missing.toml")).is_none());
    }

    #[test]
    fn read_config_table_is_none_for_invalid_toml() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.toml");
        std::fs::write(&path, "[embedding\nprovider = ").unwrap();
        assert!(read_config_table(&path).is_none());
    }
}
