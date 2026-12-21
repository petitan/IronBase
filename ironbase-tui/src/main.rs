//! IronBase TUI - Intelligent Terminal Interface for IronBase NoSQL Database
//!
//! A pane-based, Lazygit-inspired TUI for browsing and querying IronBase databases.
//!
//! Uses MCP (Model Context Protocol) to communicate with IronBase.

use clap::Parser;
use tuti_tui::app::{self, App};
use tuti_tui::config::{Config, TransportMode};
use tuti_tui::db::DbWrapper;
use tuti_tui::i18n::{t, Language, Op};
use tuti_tui::theme::ThemeName;
use tuti_tui::{handlers, logging, ui};

// ============================================================================
// Flexible Boolean Parser for Environment Variables
// ============================================================================

/// Parse boolean from env var - accepts "1", "true", "yes", "on" (case-insensitive)
/// Empty string is treated as false (for unset env vars)
fn parse_bool_flexible(s: &str) -> Result<bool, String> {
    match s.to_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" | "" => Ok(false),
        _ => Err(format!(
            "Invalid boolean value: '{}'. Use true/false/1/0/yes/no/on/off",
            s
        )),
    }
}
use crossterm::event::{
    DisableBracketedPaste, EnableBracketedPaste, Event, EventStream, KeyEventKind,
};
use futures_util::StreamExt;
use ratatui::DefaultTerminal;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

/// A theme by its name, any case (`--theme`)
fn parse_theme(s: &str) -> Result<ThemeName, String> {
    ThemeName::ALL
        .into_iter()
        .find(|theme| theme.name().eq_ignore_ascii_case(s.trim()))
        .ok_or_else(|| {
            let names: Vec<&str> = ThemeName::ALL.iter().map(|t| t.name()).collect();
            format!("Unknown theme: '{}'. Use one of: {}", s, names.join(", "))
        })
}

/// A UI language (`--lang`)
fn parse_language(s: &str) -> Result<Language, String> {
    Language::parse(s).ok_or_else(|| format!("Unknown language: '{}'. Use hu or en", s))
}

#[derive(Parser)]
#[command(name = "tuti-tui")]
#[command(author, version, about = "Intelligent TUI for IronBase NoSQL database")]
#[command(
    after_help = "Precedence: command-line flag > environment variable > config file > default.\n\
Exit status: 0 on a normal exit, 1 on an error, 2 on a usage error or without a terminal."
)]
struct Cli {
    /// Database file path (.mlite) - required for stdio transport
    #[arg()]
    database: Option<PathBuf>,

    /// MCP server URL for HTTP transport (e.g. --url https://localhost:8080/mcp)
    #[arg(long, visible_alias = "http")]
    url: Option<String>,

    /// API key for authentication
    #[arg(long, short = 'k', env = "IRONBASE_API_KEY")]
    api_key: Option<String>,

    /// Accept self-signed/invalid TLS certificates (for HTTPS with self-signed
    /// certs); `--insecure=false` turns off the config's setting
    #[arg(
        long,
        env = "MCP_INSECURE",
        value_parser = parse_bool_flexible,
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "true"
    )]
    insecure: Option<bool>,

    /// MCP server executable path for stdio transport
    #[arg(long)]
    server: Option<PathBuf>,

    /// Log file path (default: state/data dir, ironbase-tui/tuti-tui.log)
    #[arg(long)]
    log_file: Option<PathBuf>,

    /// Config file path (default: config dir, ironbase-tui/config.toml)
    #[arg(long)]
    config: Option<PathBuf>,

    /// Do not write the config file on exit (theme, last database)
    #[arg(long)]
    no_save: bool,

    /// Color theme for this run (Claude, Dark, Light, Ocean); not saved
    #[arg(long, value_parser = parse_theme)]
    theme: Option<ThemeName>,

    /// UI language for this run (hu, en); not saved
    #[arg(long, value_parser = parse_language)]
    lang: Option<Language>,
}

/// The TUI needs an interactive terminal on stdout: refuse to start
/// otherwise (e.g. `tuti-tui | cat`) instead of failing in raw-mode setup
fn require_terminal(stdout_is_terminal: bool) -> Result<(), String> {
    if stdout_is_terminal {
        Ok(())
    } else {
        Err("tuti-tui: a kimenet (stdout) nem terminal - interaktiv terminal szukseges".to_string())
    }
}

/// Start file logging. Never fails startup: without a usable log file the
/// TUI runs unlogged, and says so once (before the TUI takes the terminal).
fn init_logging(cli: &Cli) {
    let level = match logging::parse_level(std::env::var(logging::LOG_LEVEL_ENV).ok().as_deref()) {
        Ok(level) => level,
        Err(e) => {
            eprintln!("Log hiba: {} - info szinttel indul", e);
            tracing_subscriber::filter::LevelFilter::INFO
        }
    };
    let result = match cli.log_file.clone().or_else(logging::default_log_path) {
        Some(path) => logging::init(&path, level),
        None => Err(anyhow::anyhow!("No state directory")),
    };
    if let Err(e) = result {
        eprintln!("Log hiba: {} - naplozas nelkul indul", e);
    }
}

/// Apply CLI/env overrides to the effective (runtime) config
fn apply_cli_overrides(config: &mut Config, cli: &Cli) {
    if let Some(url) = &cli.url {
        config.mcp_url = url.clone();
        config.transport = TransportMode::Http;
    }
    if let Some(key) = &cli.api_key {
        config.mcp_api_key = Some(key.clone());
    }
    if let Some(insecure) = cli.insecure {
        config.mcp_insecure = insecure;
    }
    if let Some(server) = &cli.server {
        config.transport = TransportMode::Stdio;
        // Also the server a database switch starts (it took the config's)
        config.mcp_server_path = Some(server.clone());
    }
    if let Some(theme) = cli.theme {
        config.theme = theme;
    }
    if let Some(language) = cli.lang {
        config.language = Some(language);
    }
}

/// The config to write on exit: the persisted one plus what the user changed
/// inside the TUI (theme, last database). CLI/env overrides live only in the
/// effective config (`effective`), so a key, `--insecure`, `--theme` or
/// `--lang` given on the command line never reaches the file.
///
/// The theme is saved only when it was switched in the TUI (it differs from
/// the one the session started with). The remembered database is replaced
/// only by one that was opened: a session that never started (terminal
/// setup failed) or never connected keeps the persisted value.
fn config_to_save(mut persisted: Config, effective: &Config, app: &App) -> Config {
    if app.theme_name != effective.theme {
        persisted.theme = app.theme_name;
    }
    // A local database only: over HTTP the path is the server's, which a
    // later stdio start would open as a local file
    if let (Some(path), TransportMode::Stdio) = (&app.db_path, app.config.transport) {
        persisted.last_db_path = Some(path.clone());
    }
    persisted
}

/// The config file: `--config`, else the default in the config directory
fn config_file(cli: &Cli) -> Option<PathBuf> {
    cli.config.clone().or_else(Config::config_path)
}

/// Write the config on exit: the file as it is now (another session or the
/// user may have changed it since this one started; their values are kept)
/// plus what this session changed in the TUI. A file that no longer loads
/// is not overwritten.
fn save_config(path: &Path, effective: &Config, app: &App) -> anyhow::Result<()> {
    let current = Config::load_from(path)?;
    config_to_save(current, effective, app).save_to(path)
}

/// Where the config is written on exit: nowhere with `--no-save`, after a
/// failed load (the broken file is kept) or without a config directory
fn save_path<'a>(cli: &Cli, path: Option<&'a Path>, load_failed: bool) -> Option<&'a Path> {
    if cli.no_save || load_failed {
        None
    } else {
        path
    }
}

/// The key given on the command line / in the environment: known before
/// the config is read, so it is masked in the log from the first line. (The
/// admin key is registered where it is read: `ApiKeyState::new`.)
fn register_startup_secrets(cli: &Cli) {
    if let Some(key) = &cli.api_key {
        logging::register_secret(key);
    }
}

/// The keys of the persisted and of the effective config (the latter falls
/// back to the environment)
fn register_config_secrets(persisted: &Config, effective: &Config) {
    for key in [persisted.mcp_api_key.clone(), effective.get_mcp_api_key()]
        .into_iter()
        .flatten()
    {
        logging::register_secret(&key);
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if let Err(e) = require_terminal(std::io::stdout().is_terminal()) {
        eprintln!("{}", e);
        std::process::exit(2);
    }

    init_logging(&cli);
    register_startup_secrets(&cli);

    // Load the persisted config. A broken file is reported and never
    // overwritten on exit.
    let config_path = config_file(&cli);
    let loaded = match &config_path {
        Some(path) => Config::load_from(path),
        None => Ok(Config::default()),
    };
    let (persisted_config, config_error) = match loaded {
        Ok(config) => {
            tracing::info!("Config loaded");
            (config, None)
        }
        Err(e) => {
            tracing::warn!(
                error = %logging::sanitize_for_log(&e.to_string()),
                "Config load failed, using defaults"
            );
            eprintln!(
                "Config hiba: {} - alapertelmezett beallitasokkal indul, a fajl nem lesz felulirva",
                e
            );
            (Config::default(), Some(e))
        }
    };

    // Effective runtime config: CLI/env overrides apply to this copy only and
    // are never written back to the config file
    let mut config = persisted_config.clone();
    apply_cli_overrides(&mut config, &cli);
    register_config_secrets(&persisted_config, &config);

    // Never the full URL: it can carry credentials
    match config.transport {
        TransportMode::Http => tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            transport = "http",
            host = %logging::url_host(&config.mcp_url),
            "tuti-tui starting"
        ),
        TransportMode::Stdio => tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            transport = "stdio",
            "tuti-tui starting"
        ),
    }

    // Get db_path for later use
    let db_path = cli.database.clone().or_else(|| config.last_db_path.clone());

    // UI language: the flag's, else the config's, else the system's
    tuti_tui::i18n::set_language(
        config
            .language
            .unwrap_or_else(tuti_tui::i18n::Language::system),
    );

    // Initialize app
    let mut app = App::new(config.clone());

    // Setup terminal FIRST - before DB connection (so we can show splash).
    // Raw mode + alternate screen, no mouse capture; also installs a panic
    // hook that restores the terminal. From here to `try_restore` nothing
    // returns early: every error lands in `result`.
    let result = match ratatui::try_init() {
        Ok(mut terminal) => {
            // A paste arrives as one event, not as keys (an Enter in it would
            // otherwise run the focused action)
            let _ = crossterm::execute!(std::io::stdout(), EnableBracketedPaste);
            // ratatui's panic hook restores raw mode and the screen, not this
            let restore_terminal = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let _ = crossterm::execute!(std::io::stdout(), DisableBracketedPaste);
                restore_terminal(info);
            }));
            let result = run_session(&mut terminal, &mut app, &config, db_path).await;
            let _ = terminal.show_cursor();
            result
        }
        Err(e) => Err(e.into()),
    };

    // Restore terminal - also after a failed setup (raw mode can be on)
    // and after an error in the session
    let _ = crossterm::execute!(std::io::stdout(), DisableBracketedPaste);
    let restored = ratatui::try_restore();
    if let Err(e) = &result {
        tracing::error!(error = %logging::sanitize_for_log(&e.to_string()), "TUI session failed");
    }
    if let Err(e) = &restored {
        tracing::error!(
            error = %logging::sanitize_for_log(&e.to_string()),
            "Terminal restore failed"
        );
    }

    // Save config (only what the user changed inside the TUI)
    if let Some(e) = &config_error {
        eprintln!("Config hiba: {} - a beallitasok nem lettek elmentve", e);
    }
    match save_path(&cli, config_path.as_deref(), config_error.is_some()) {
        Some(path) => match save_config(path, &config, &app) {
            Ok(()) => tracing::info!("Config saved"),
            Err(e) => tracing::warn!(
                error = %logging::sanitize_for_log(&e.to_string()),
                "Config save failed"
            ),
        },
        None => tracing::info!("Config not saved"),
    }

    // An open transaction ends with the session: rolled back, so the
    // server's write lock does not outlive it
    app.end_transaction_on_exit().await;

    // Close MCP connection
    // In stdio mode this waits for the server's graceful shutdown (flush), which
    // can take a while on a large database: say so instead of sitting silent.
    if let Some(ref db) = app.db {
        let close = db.close();
        tokio::pin!(close);
        tokio::select! {
            _ = &mut close => {}
            _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                eprintln!("Varakozas a szerver leallasara...");
                let _ = close.await;
            }
        }
    }

    tracing::info!("tuti-tui shutdown");

    result.and(restored.map_err(Into::into))
}

/// Everything that runs while the TUI owns the terminal: splash, connect,
/// event loop. The caller restores the terminal whatever this returns.
async fn run_session(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    config: &Config,
    db_path: Option<PathBuf>,
) -> anyhow::Result<()> {
    // Set page_size based on terminal size BEFORE loading documents
    let size = terminal.size()?;
    app.update_page_size(size.height);

    // Show splash screen immediately
    terminal.draw(|f| ui::render_ui(f, app))?;

    // Connect to database (with splash screen visible)
    match config.transport {
        TransportMode::Http => {
            // HTTP transport - connect to external MCP server (a failure
            // opens the connection screen)
            app.open_http_connection_async().await;
        }
        TransportMode::Stdio => {
            // Stdio transport - spawn MCP server
            if let Some(ref path) = db_path {
                let server_path = config.get_mcp_server_path();
                match DbWrapper::connect_stdio(&server_path, path).await {
                    Ok(db) => {
                        app.db = Some(db);
                        app.db_path = Some(path.clone());
                        // Stdio transport is always localhost
                        app.connection_type = app::ConnectionType::Localhost;
                        if let Err(e) = app.refresh_collections_async().await {
                            app.set_error(t().failed(Op::LoadCollections, &e));
                        }
                    }
                    Err(e) => {
                        app.set_error(t().failed(Op::Connect, &e));
                    }
                }
            } else {
                app.set_error(t().stdio_needs_db_path());
            }
        }
    }

    // Run app
    run_app(terminal, app).await
}

async fn run_app(terminal: &mut DefaultTerminal, app: &mut App) -> anyhow::Result<()> {
    // Initial page_size update based on terminal size
    let size = terminal.size()?;
    app.update_page_size(size.height);

    let mut events = EventStream::new();
    // Redraws while nothing happens: status expiry, the busy indicator
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(100));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        // Clear expired status messages
        app.clear_status_if_expired();

        terminal.draw(|f| ui::render_ui(f, app))?;

        tokio::select! {
            event = events.next() => match event {
                Some(Ok(Event::Key(key))) => {
                    // Windows sends both Press and Release events - only handle Press
                    if key.kind == KeyEventKind::Press {
                        // Modal keys first, global keys otherwise
                        handlers::handle_key(app, key).await;
                    }
                }
                Some(Ok(Event::Paste(text))) => handlers::handle_paste(app, &text),
                Some(Ok(Event::Resize(_, height))) => {
                    // Update page_size when terminal is resized
                    if app.update_page_size(height) {
                        // Refresh documents with new page size
                        app.reload_documents();
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.into()),
                // The terminal's input closed
                None => return Ok(()),
            },
            finished = app.tasks.next_finished() => app.apply_finished(finished),
            _ = tick.tick() => {}
        }

        if app.should_quit {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CLI/env overrides are runtime-only: a key or `--insecure` given on the
    /// command line used to be written to config.toml on exit
    #[test]
    fn test_cli_overrides_are_not_persisted() {
        let cli = Cli::parse_from([
            "tuti-tui",
            "--api-key",
            "sk-test",
            "--insecure",
            "--url",
            "https://db.example:9000/mcp",
        ]);
        let persisted = Config::default();
        let mut effective = persisted.clone();
        apply_cli_overrides(&mut effective, &cli);
        assert_eq!(effective.mcp_api_key.as_deref(), Some("sk-test"));
        assert!(effective.mcp_insecure);
        assert_eq!(effective.mcp_url, "https://db.example:9000/mcp");

        let effective_copy = effective.clone();
        let mut app = App::new(effective);
        app.next_theme();
        app.db_path = Some(PathBuf::from("/data/x.mlite"));

        let saved = config_to_save(persisted.clone(), &effective_copy, &app);
        assert_eq!(saved.mcp_api_key, None);
        assert!(!saved.mcp_insecure);
        assert_eq!(saved.mcp_url, persisted.mcp_url);
        assert_eq!(saved.transport, persisted.transport);
        // What the user changed inside the TUI is saved
        assert_eq!(saved.theme, app.theme_name);
        assert_ne!(saved.theme, persisted.theme);
        // Over HTTP the path is the server's: not remembered as a local file
        assert_eq!(effective_copy.transport, TransportMode::Http);
        assert_eq!(saved.last_db_path, persisted.last_db_path);
    }

    /// A local (stdio) database is remembered for the next start, also after
    /// the session switched to it from HTTP
    #[test]
    fn test_only_a_local_database_path_is_remembered() {
        let persisted = Config::default();
        let mut app = App::new(persisted.clone());
        app.config.transport = TransportMode::Stdio;
        app.db_path = Some(PathBuf::from("/data/local.mlite"));
        let saved = config_to_save(persisted.clone(), &persisted, &app);
        assert_eq!(saved.last_db_path, Some(PathBuf::from("/data/local.mlite")));

        app.config.transport = TransportMode::Http;
        let saved = config_to_save(persisted.clone(), &persisted, &app);
        assert_eq!(saved.last_db_path, None);
    }

    /// A session that never started (terminal setup failed) or never
    /// connected has no database path: the remembered one used to be erased
    #[test]
    fn test_last_db_path_survives_a_session_without_database() {
        let persisted = Config {
            last_db_path: Some(PathBuf::from("/data/remembered.mlite")),
            ..Config::default()
        };
        let app = App::new(persisted.clone());
        assert_eq!(app.db_path, None);

        let saved = config_to_save(persisted.clone(), &persisted, &app);
        assert_eq!(saved.last_db_path, persisted.last_db_path);
        assert_eq!(saved.theme, persisted.theme);
    }

    /// The API key and the config keys are masked in logged text
    #[test]
    fn test_startup_secrets_are_registered() {
        let cli = Cli::parse_from(["tuti-tui", "--api-key", "sk-cli-5b77e2"]);
        register_startup_secrets(&cli);
        let persisted = Config {
            mcp_api_key: Some("sk-file-91ac04".to_string()),
            ..Config::default()
        };
        let mut effective = persisted.clone();
        apply_cli_overrides(&mut effective, &cli);
        register_config_secrets(&persisted, &effective);

        assert_eq!(
            logging::sanitize_for_log("denied: sk-cli-5b77e2 / sk-file-91ac04"),
            "denied: [REDACTED] / [REDACTED]"
        );
    }

    /// `--theme`, `--lang` and `--insecure=false` override the config for
    /// this run only: the file keeps its own values (a theme given on the
    /// command line used to be saved on exit)
    #[test]
    fn test_flags_override_the_config_for_this_run_only() {
        let cli = Cli::parse_from([
            "tuti-tui",
            "--theme",
            "ocean",
            "--lang",
            "en",
            "--insecure=false",
        ]);
        let persisted = Config {
            theme: ThemeName::Dark,
            language: Some(Language::Hu),
            mcp_insecure: true,
            ..Config::default()
        };
        let mut effective = persisted.clone();
        apply_cli_overrides(&mut effective, &cli);
        assert_eq!(effective.theme, ThemeName::Ocean);
        assert_eq!(effective.language, Some(Language::En));
        assert!(!effective.mcp_insecure);

        let app = App::new(effective.clone());
        assert_eq!(app.theme_name, ThemeName::Ocean);
        let saved = config_to_save(persisted.clone(), &effective, &app);
        assert_eq!(saved.theme, ThemeName::Dark);
        assert_eq!(saved.language, Some(Language::Hu));
        assert!(saved.mcp_insecure);
    }

    /// `--server` is the server of the whole run: also the one a database
    /// switch starts (it started the config's), and never saved
    #[test]
    fn test_server_flag_is_the_runs_server() {
        let cli = Cli::parse_from(["tuti-tui", "--server", "/opt/mcp", "data.mlite"]);
        let persisted = Config {
            mcp_server_path: Some(PathBuf::from("/usr/local/bin/old")),
            ..Config::default()
        };
        let mut effective = persisted.clone();
        apply_cli_overrides(&mut effective, &cli);
        assert_eq!(effective.transport, TransportMode::Stdio);
        assert_eq!(effective.get_mcp_server_path(), PathBuf::from("/opt/mcp"));
        let app = App::new(effective.clone());
        assert_eq!(app.config.get_mcp_server_path(), PathBuf::from("/opt/mcp"));
        let saved = config_to_save(persisted.clone(), &effective, &app);
        assert_eq!(saved.mcp_server_path, persisted.mcp_server_path);
    }

    /// A bare `--insecure` is on and leaves the database argument alone;
    /// without the flag the config decides
    #[test]
    fn test_insecure_flag_forms() {
        let cli = Cli::parse_from(["tuti-tui", "--insecure", "data.mlite"]);
        assert_eq!(cli.insecure, Some(true));
        assert_eq!(cli.database, Some(PathBuf::from("data.mlite")));
        if std::env::var_os("MCP_INSECURE").is_none() {
            assert_eq!(Cli::parse_from(["tuti-tui"]).insecure, None);
        }
        assert_eq!(
            Cli::parse_from(["tuti-tui", "--insecure=no"]).insecure,
            Some(false)
        );
    }

    #[test]
    fn test_theme_and_language_flags_parse() {
        assert_eq!(parse_theme("LIGHT"), Ok(ThemeName::Light));
        assert!(parse_theme("neon")
            .unwrap_err()
            .contains("Claude, Dark, Light, Ocean"));
        assert_eq!(parse_language("HU"), Ok(Language::Hu));
        assert!(parse_language("de").is_err());
        assert!(Cli::try_parse_from(["tuti-tui", "--theme", "neon"]).is_err());
    }

    /// `--config` picks the file; `--no-save` and a failed load write
    /// nothing
    #[test]
    fn test_config_save_path() {
        let cli = Cli::parse_from(["tuti-tui", "--config", "/tmp/my.toml"]);
        assert_eq!(config_file(&cli), Some(PathBuf::from("/tmp/my.toml")));
        assert_eq!(
            config_file(&Cli::parse_from(["tuti-tui"])),
            Config::config_path()
        );
        let path = Path::new("/tmp/my.toml");
        assert_eq!(save_path(&cli, Some(path), false), Some(path));
        assert_eq!(save_path(&cli, Some(path), true), None);
        assert_eq!(save_path(&cli, None, false), None);
        let no_save = Cli::parse_from(["tuti-tui", "--no-save"]);
        assert_eq!(save_path(&no_save, Some(path), false), None);
    }

    /// The exit save starts from the file as it is now: a value another
    /// session (or the user) wrote meanwhile is kept, and this session's
    /// theme switch is added (the start-up snapshot overwrote it)
    #[test]
    fn test_save_keeps_changes_made_to_the_file_meanwhile() {
        let dir = std::env::temp_dir().join(format!("tuti-tui-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let start = Config::default();
        start.save_to(&path).unwrap();

        let mut app = App::new(start.clone());
        Config {
            mcp_url: "http://other-session:9000".to_string(),
            ..Config::default()
        }
        .save_to(&path)
        .unwrap();
        app.next_theme();
        save_config(&path, &start, &app).unwrap();

        let saved = Config::load_from(&path).unwrap();
        assert_eq!(saved.mcp_url, "http://other-session:9000");
        assert_eq!(saved.theme, app.theme_name);

        // A file broken meanwhile is not overwritten
        std::fs::write(&path, "theme = [").unwrap();
        assert!(save_config(&path, &start, &app).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = [");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The help names the binary (it said `ironbase-tui`)
    #[test]
    fn test_command_name() {
        use clap::CommandFactory;
        assert_eq!(Cli::command().get_name(), "tuti-tui");
    }

    #[test]
    fn test_require_terminal() {
        assert_eq!(require_terminal(true), Ok(()));
        let err = require_terminal(false).unwrap_err();
        assert!(err.contains("stdout"));
        assert_eq!(err.lines().count(), 1);
    }

    #[test]
    fn test_log_file_flag() {
        let cli = Cli::parse_from(["tuti-tui", "--log-file", "/tmp/x.log"]);
        assert_eq!(cli.log_file, Some(PathBuf::from("/tmp/x.log")));
        assert_eq!(Cli::parse_from(["tuti-tui"]).log_file, None);
    }
}
