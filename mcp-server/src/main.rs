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
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use mcp_ironbase::{http_server, service, IronBaseAdapter, VERSION};
use rmcp::ServiceExt;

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
        run_stdio_server(&cli).await;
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

async fn run_stdio_server(cli: &Cli) {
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

    // Initialize embedding manager from [embedding] config section.
    // Explicit configuration is required — no implicit defaults.
    let embedding_manager: Option<Arc<mcp_ironbase::EmbeddingManager>> = {
        let config_path = std::env::var("MCP_CONFIG").unwrap_or_else(|_| "config.toml".to_string());
        let config_file = std::path::Path::new(&config_path);
        let toml_table: Option<toml::Table> = if config_file.exists() {
            std::fs::read_to_string(config_file)
                .ok()
                .and_then(|c| c.replace("\r\n", "\n").parse().ok())
        } else {
            None
        };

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
    let auto_compact_config: mcp_ironbase::compaction::AutoCompactConfig = {
        let config_path = std::env::var("MCP_CONFIG").unwrap_or_else(|_| "config.toml".to_string());
        let config_file = std::path::Path::new(&config_path);
        if config_file.exists() {
            if let Ok(content) = std::fs::read_to_string(config_file) {
                if let Ok(toml_val) = content.replace("\r\n", "\n").parse::<toml::Table>() {
                    if let Some(compaction_val) = toml_val.get("compaction") {
                        compaction_val.clone().try_into().unwrap_or_default()
                    } else {
                        Default::default()
                    }
                } else {
                    Default::default()
                }
            } else {
                Default::default()
            }
        } else {
            Default::default()
        }
    };

    // Background maintenance: periodic checkpoint (60 s) and bloat-triggered
    // compaction, scheduled by the core (the same in HTTP mode)
    let maintenance = mcp_ironbase::compaction::spawn_server_maintenance(
        adapter.clone(),
        job_manager.clone(),
        &auto_compact_config,
    );

    eprintln!("Ready for requests...");

    // The MCP session on stdin/stdout: rmcp owns the protocol (framing,
    // lifecycle, version negotiation, cancellation) until stdin closes
    let server = mcp_ironbase::mcp_server::IronBaseMcp::stdio(
        adapter.clone(),
        embedding_manager,
        job_manager,
        !mcp_ironbase::mcp_server::IronBaseMcp::stdio_restricts_admin_tools(),
    );
    match server.serve(rmcp::transport::stdio()).await {
        Ok(session) => {
            if let Err(e) = session.waiting().await {
                eprintln!("MCP session ended with an error: {}", e);
            }
        }
        Err(e) => eprintln!("MCP session failed to start: {}", e),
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
