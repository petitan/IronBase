//! HTTP Server module for IronBase MCP Server
//!
//! Provides HTTP server functionality that can be started with custom shutdown signals.

mod config;
mod instructions;
mod logging;
mod size;
mod tls;

pub use config::{load_config, Config, EmbeddingTomlConfig};
pub(crate) use instructions::get_server_instructions;
pub(crate) use logging::SyncFileWriter;
pub(crate) use size::format_size;
pub(crate) use tls::load_rustls_config;

use crate::acl::AclManager;
use crate::{shutdown, ApiKeyCache, IronBaseAdapter, VERSION};
use std::sync::Arc;

/// Run HTTP server with default signal-based shutdown
pub async fn run_http_server() {
    run_http_server_internal(None, None).await;
}

/// Run HTTP server with an external shutdown receiver (used by Windows Service)
#[cfg(windows)]
pub async fn run_http_server_with_shutdown(shutdown_rx: std::sync::mpsc::Receiver<()>) {
    run_http_server_internal(Some(shutdown_rx), None).await;
}

/// Run HTTP server for Windows Service with shutdown + ready signal
#[cfg(windows)]
pub async fn run_http_server_for_service(
    shutdown_rx: std::sync::mpsc::Receiver<()>,
    ready_tx: std::sync::mpsc::SyncSender<()>,
) {
    run_http_server_internal(Some(shutdown_rx), Some(ready_tx)).await;
}

/// The HTTP routes: MCP over Streamable HTTP at `/mcp`, and `/health`.
///
/// rmcp owns the protocol. Every request is stateless (2026-07-28 has no
/// sessions; older versions are served the same way): one JSON answer per
/// POST, and a client that goes away cancels its tool. The caller (address
/// and API key) comes from each HTTP request, so the router must be served
/// with `ConnectInfo<SocketAddr>`. The `Host` header is not validated, as
/// before: the listeners and the ACL decide who may connect.
pub(crate) fn mcp_router(
    service: Arc<crate::IronBaseService>,
    tool_timeout: std::time::Duration,
    max_body_size: usize,
) -> axum::Router {
    use axum::{extract::DefaultBodyLimit, http::StatusCode, routing::get, Json};
    use rmcp::transport::streamable_http_server::{
        session::local::LocalSessionManager, StreamableHttpServerConfig, StreamableHttpService,
    };

    async fn health_check() -> (StatusCode, Json<crate::monitoring::HealthCheck>) {
        (StatusCode::OK, Json(crate::monitoring::health_check()))
    }

    let mcp_service = StreamableHttpService::new(
        move || {
            Ok(crate::mcp_server::IronBaseMcp::http(
                service.clone(),
                tool_timeout,
            ))
        },
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .disable_allowed_hosts()
            .with_max_request_body_bytes(max_body_size),
    );
    axum::Router::new()
        .route_service("/mcp", mcp_service)
        .route("/health", get(health_check))
        .layer(DefaultBodyLimit::max(max_body_size))
}

async fn run_http_server_internal(
    #[allow(unused_variables)] external_shutdown: Option<std::sync::mpsc::Receiver<()>>,
    #[allow(unused_variables)] ready_signal: Option<std::sync::mpsc::SyncSender<()>>,
) {
    use tokio::net::TcpListener;
    use tracing::{info, warn};
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    // Load configuration FIRST (needed for logging config)
    let config = match load_config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to load configuration: {}", e);
            std::process::exit(1);
        }
    };

    // Initialize ironbase-core log level from config (before any core operations)
    // Priority: IRONBASE_LOG_LEVEL env var > config.toml [logging] core_level > default (warn)
    if let Some(ref level_str) = config.core_log_level {
        if let Some(level) = ironbase_core::LogLevel::from_str(level_str) {
            ironbase_core::set_log_level(level);
            eprintln!(
                "ℹ️ [CONFIG] ironbase-core log level set to {} from config.toml",
                level.as_str()
            );
        } else {
            eprintln!(
                "⚠️ [CONFIG] Invalid core_level '{}' in config.toml (valid: error, warn, info, debug, trace)",
                level_str
            );
        }
    }

    // Initialize tracing with dual output (stderr + file)
    // File logs go to ./logs/mcp-server.YYYY-MM-DD.log with daily rotation
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));

    // Check if we're in debug mode (RUST_LOG contains "debug")
    let is_debug_mode = std::env::var("RUST_LOG")
        .map(|v| v.to_lowercase().contains("debug"))
        .unwrap_or(false);

    // Create logs directory - use IRONBASE_LOG_DIR or fallback to DB path's parent/logs
    // Use config.database_path (already loaded) instead of env var - works in Windows Service context
    let log_dir_path = std::env::var("IRONBASE_LOG_DIR").unwrap_or_else(|_| {
        if let Some(parent) = std::path::Path::new(&config.database_path).parent() {
            return parent.join("logs").to_string_lossy().to_string();
        }
        // Final fallback to current directory
        "./logs".to_string()
    });
    let log_dir = std::path::Path::new(&log_dir_path);
    if !log_dir.exists() {
        if let Err(e) = std::fs::create_dir_all(log_dir) {
            eprintln!("Warning: Failed to create log directory: {}", e);
        }
    }

    // Determine sync logging mode:
    // 1. IRONBASE_SYNC_LOG=1 env var (always respected as override)
    // 2. config.toml logging.sync=true when running in debug mode
    let env_sync = std::env::var("IRONBASE_SYNC_LOG")
        .map(|v| v == "1" || v.to_lowercase() == "true")
        .unwrap_or(false);
    let sync_logging = env_sync || (is_debug_mode && config.sync_logging);

    if sync_logging {
        // Sync logging: fsync after every write (slow but crash-safe)
        let today = chrono::Local::now().format("%Y-%m-%d");
        let log_path = format!("{}/mcp-server.{}.log", log_dir_path, today);

        let sync_writer = match SyncFileWriter::new(&log_path) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("Failed to create sync log file: {}", e);
                std::process::exit(1);
            }
        };

        let _ = tracing_subscriber::registry()
            .with(env_filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_writer(std::io::stderr)
                    .with_ansi(true),
            )
            .with(
                tracing_subscriber::fmt::layer()
                    .with_writer(sync_writer)
                    .with_ansi(false),
            )
            .try_init();

        eprintln!(
            "⚠️  SYNC LOGGING ENABLED - fsync after every log write (source: {})",
            if env_sync {
                "IRONBASE_SYNC_LOG env"
            } else {
                "config.toml + debug mode"
            }
        );
    } else {
        // Normal async logging (fast but may lose last logs on crash)
        // Use same filename format as sync mode: mcp-server.YYYY-MM-DD.log
        let today = chrono::Local::now().format("%Y-%m-%d");
        let log_path = format!("{}/mcp-server.{}.log", log_dir_path, today);
        let file = match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            Ok(f) => f,
            Err(e) => {
                eprintln!("Failed to create log file: {}", e);
                std::process::exit(1);
            }
        };
        let (non_blocking_file, _guard) = tracing_appender::non_blocking(file);

        let _ = tracing_subscriber::registry()
            .with(env_filter)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_writer(std::io::stderr)
                    .with_ansi(true),
            )
            .with(
                tracing_subscriber::fmt::layer()
                    .with_writer(non_blocking_file)
                    .with_ansi(false),
            )
            .try_init();

        // Keep the guard alive for the duration of the server
        static LOG_GUARD: std::sync::OnceLock<tracing_appender::non_blocking::WorkerGuard> =
            std::sync::OnceLock::new();
        let _ = LOG_GUARD.set(_guard);
    }

    info!("Starting MCP IronBase Server v{} (HTTP mode)", VERSION);

    // Log initial memory stats
    crate::monitoring::log_memory_stats();

    let host = config.host.clone();
    let port = config.port;
    let max_body_size = config.max_body_size;
    let addr = format!("{}:{}", host, port);

    // FIX #3: Validate TLS config BEFORE creating adapter
    // This ensures we don't open the database only to exit() on TLS error
    let tls_config = if config.tls_enabled {
        let cert_file = match config.tls_cert_file.as_ref() {
            Some(path) => path.clone(),
            None => {
                tracing::error!("TLS enabled but tls.cert_file not set in config");
                std::process::exit(1);
            }
        };
        let key_file = match config.tls_key_file.as_ref() {
            Some(path) => path.clone(),
            None => {
                tracing::error!("TLS enabled but tls.key_file not set in config");
                std::process::exit(1);
            }
        };
        let rustls_config = match load_rustls_config(&cert_file, &key_file) {
            Ok(c) => c,
            Err(e) => {
                tracing::error!("Failed to load TLS config: {}", e);
                std::process::exit(1);
            }
        };
        let socket_addr: std::net::SocketAddr = match addr.parse() {
            Ok(a) => a,
            Err(e) => {
                tracing::error!("Invalid address '{}': {}", addr, e);
                std::process::exit(1);
            }
        };
        Some((rustls_config, socket_addr))
    } else {
        None
    };

    // Initialize IronBase adapter - only after config validation passes
    let adapter = match IronBaseAdapter::new(&config.database_path) {
        Ok(a) => Arc::new(a),
        Err(e) => {
            tracing::error!("Failed to create IronBase adapter: {}", e);
            std::process::exit(1);
        }
    };

    // Warm up collections (initialize index managers)
    // This moves the index rebuild cost from first query to startup
    adapter.warm_up();

    // Create API key cache
    let api_key_cache = ApiKeyCache::new(config.api_key_cache_ttl, config.require_api_key);

    // Pre-load API keys if required
    if config.require_api_key {
        api_key_cache.refresh(&adapter);
        info!(
            "API key authentication enabled (cache TTL: {}s)",
            config.api_key_cache_ttl
        );
    }

    // Create ACL manager
    let acl_manager = AclManager::new(adapter.clone());

    // Create dynamic limits manager (calculates limits based on available memory)
    let limits_manager = crate::LimitsManager::new();

    // Set configured batch size for backfill jobs (before embedding init)
    if let Some(ref embedding_config) = config.embedding {
        if let Some(batch_size) = embedding_config.batch_size {
            crate::tools::defaults::set_configured_batch_size(batch_size);
        }
    }

    // Initialize embedding manager from [embedding] config section.
    // Explicit configuration is required — no implicit defaults.
    let embedding_manager: Option<Arc<crate::EmbeddingManager>> =
        if let Some(ref embedding_config) = config.embedding {
            match crate::create_embedding_from_config(embedding_config) {
                Ok(manager) if manager.has_providers() => {
                    info!(
                        "Embedding manager initialized from [embedding] config: provider={}",
                        embedding_config.provider.as_deref().unwrap_or("?")
                    );
                    Some(Arc::new(manager))
                }
                Ok(_) => {
                    warn!(
                        "Embedding provider '{}' configured but no providers loaded",
                        embedding_config.provider.as_deref().unwrap_or("?")
                    );
                    None
                }
                Err(e) => {
                    warn!("Failed to initialize embedding from config: {}", e);
                    None
                }
            }
        } else {
            info!("No [embedding] section in config, embeddings disabled");
            None
        };

    // Initialize job manager for async operations (embedding backfill, etc.)
    let job_manager = Arc::new(crate::JobManager::new());
    let job_manager_for_shutdown = job_manager.clone();
    let job_manager: Option<Arc<crate::JobManager>> = Some(job_manager);
    info!("Job manager initialized");

    // Check for embedding model/preprocessing changes and start re-embedding if needed
    let force_reembed = std::env::var("IRONBASE_FORCE_REEMBED").is_ok_and(|v| v == "1");
    crate::tools::auto_embed::check_model_changes_and_reembed(
        &adapter,
        &embedding_manager,
        &job_manager,
        force_reembed,
    );

    // Lock working set on Windows to prevent memory paging under pressure.
    // Called after warm-up + embedding manager init so the floor captures all resident data.
    // Always enabled on Windows — no config needed. Graceful fallback if it fails.
    if cfg!(windows) {
        let ws_result = crate::memory_lock::lock_working_set();
        if ws_result.success {
            info!("{}", ws_result.message);
        } else {
            warn!("{}", ws_result.message);
        }
    }

    // Initialize listener configuration in database
    {
        use crate::listener::ListenerManager;
        let listener_manager = ListenerManager::new(adapter.clone());
        if let Err(e) = listener_manager.init_default(
            &host,
            port,
            config.tls_enabled,
            config.tls_cert_file.clone(),
            config.tls_key_file.clone(),
        ) {
            tracing::warn!("Failed to initialize default listener: {}", e);
        }
    }

    // Create server info
    let server_info = crate::ServerInfo {
        protocol: if config.tls_enabled {
            "https".to_string()
        } else {
            "http".to_string()
        },
        host: config.host.clone(),
        port: config.port,
        require_api_key: config.require_api_key,
    };

    // Clone job_manager before it's moved into IronBaseService::new()
    let job_manager_for_compact = job_manager.clone();

    // Create central service layer
    let service = Arc::new(crate::IronBaseService::new(
        adapter.clone(),
        acl_manager,
        api_key_cache,
        server_info,
        config.require_api_key,
        limits_manager.clone(),
        embedding_manager,
        job_manager,
    ));

    // Spawn periodic limits refresh task (every 5 minutes) with shutdown support
    let limits_for_refresh = limits_manager.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        // Create a separate shutdown signal listener for this task
        let shutdown = shutdown::shutdown_signal();
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                _ = interval.tick() => {
                    // IMPORTANT: refresh_if_needed() acquires parking_lot RwLock
                    // which blocks the thread. Must use spawn_blocking to avoid
                    // starving tokio worker threads.
                    let limits_clone = limits_for_refresh.clone();
                    if let Err(e) = tokio::task::spawn_blocking(move || {
                        limits_clone.refresh_if_needed();
                    }).await {
                        tracing::warn!("Limits refresh task panicked: {}", e);
                    }
                }
                _ = &mut shutdown => {
                    tracing::debug!("Limits refresh task received shutdown signal");
                    break;
                }
            }
        }
    });

    // Background maintenance: periodic checkpoint (60 s) and bloat-triggered
    // compaction, scheduled by the core (the same in stdio mode)
    let maintenance = crate::compaction::spawn_server_maintenance(
        adapter.clone(),
        job_manager_for_compact.clone(),
        &config.auto_compact,
    );

    let tool_timeout = std::time::Duration::from_secs(config.tool_timeout_secs);

    let app = mcp_router(service, tool_timeout, max_body_size);

    // Create shutdown future based on source
    #[cfg(windows)]
    let shutdown_future: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> =
        if let Some(rx) = external_shutdown {
            Box::pin(async move {
                // Wait for signal from Windows SCM
                let _ = tokio::task::spawn_blocking(move || rx.recv()).await;
            })
        } else {
            Box::pin(shutdown::shutdown_signal())
        };

    #[cfg(not(windows))]
    let shutdown_future = shutdown::shutdown_signal();

    // Helper closure to close adapter and exit on fatal errors after adapter is created
    // FIX #3: Ensures database is properly closed before exit
    let fatal_exit = |adapter: &Arc<IronBaseAdapter>, msg: &str, e: &dyn std::fmt::Display| {
        tracing::error!("{}: {}", msg, e);
        if let Err(close_err) = adapter.close() {
            tracing::error!("Error closing database during fatal exit: {}", close_err);
        }
        std::process::exit(1);
    };

    // Run server - TLS or plain HTTP based on config
    // FIX #3: TLS config already validated before adapter creation
    if let Some((rustls_config, socket_addr)) = tls_config {
        info!(
            "Server listening on https://{} (TLS enabled, max body size: {})",
            addr,
            format_size(max_body_size)
        );

        // Signal ready to Windows Service SCM (server is accepting connections)
        #[allow(unused_variables)]
        if let Some(tx) = ready_signal {
            let _ = tx.send(());
        }

        // Use Handle for graceful shutdown with axum-server
        let handle = axum_server::Handle::new();
        let shutdown_handle = handle.clone();

        // Spawn a task to wait for shutdown signal
        tokio::spawn(async move {
            shutdown_future.await;
            shutdown_handle.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
        });

        // Use into_make_service_with_connect_info to enable ConnectInfo extraction
        let app_service = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
        if let Err(e) = axum_server::bind_rustls(socket_addr, rustls_config)
            .handle(handle)
            .serve(app_service)
            .await
        {
            tracing::error!("Server error: {}", e);
        }
    } else {
        // Plain HTTP mode with axum::serve
        let listener = match TcpListener::bind(&addr).await {
            Ok(l) => l,
            Err(e) => {
                fatal_exit(&adapter, &format!("Failed to bind to {}", addr), &e);
                unreachable!()
            }
        };

        info!(
            "Server listening on http://{} (max body size: {})",
            addr,
            format_size(max_body_size)
        );

        // Signal ready to Windows Service SCM (server is accepting connections)
        #[allow(unused_variables)]
        if let Some(tx) = ready_signal {
            let _ = tx.send(());
        }

        // Use into_make_service_with_connect_info to enable ConnectInfo extraction
        let app_service = app.into_make_service_with_connect_info::<std::net::SocketAddr>();

        // Drain timeout: if in-flight requests don't complete within 10s
        // after shutdown signal, force-close connections and proceed to close().
        // Without this, a stuck spawn_blocking task blocks axum forever.
        let (drain_tx, drain_rx) = tokio::sync::oneshot::channel::<()>();
        let graceful_shutdown = async move {
            shutdown_future.await;
            let _ = drain_tx.send(());
        };
        let serve_future =
            axum::serve(listener, app_service).with_graceful_shutdown(graceful_shutdown);

        tokio::select! {
            result = serve_future => {
                if let Err(e) = result {
                    tracing::error!("Server error: {}", e);
                }
            }
            _ = async {
                let _ = drain_rx.await;
                info!("Shutdown signal received, draining connections (10s deadline)...");
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            } => {
                warn!("Connection drain timed out after 10s, forcing server close");
            }
        }
    }

    // Graceful shutdown: stop background jobs first
    info!("Shutting down gracefully...");

    // 1. Stop the background maintenance (no checkpoint may race the close)
    if let Some(handle) = maintenance {
        handle.stop();
    }

    // 2. Stop all background jobs and wait for threads to complete
    let completed = job_manager_for_shutdown.shutdown();
    if completed > 0 {
        info!("Stopped {} background job threads", completed);
    }

    // 3. Close database (flush indexes + mark clean shutdown)
    if let Err(e) = adapter.close() {
        tracing::error!("Error closing database: {}", e);
    } else {
        info!("Database closed cleanly - fast restart enabled");
    }
    info!("Server stopped");
}
