//! Configuration loading and TOML parsing for HTTP server

use super::size::parse_size;
use std::path::{Path, PathBuf};

/// Default max body size: 10 MB (protects against DoS via large requests)
/// Can be overridden via config.toml or IRONBASE_MAX_BODY_SIZE env var
const DEFAULT_MAX_BODY_SIZE: usize = 10 * 1024 * 1024;

/// Default tool timeout: 25 seconds
/// SAFETY: Must be SHORTER than Claude Desktop's client timeout (~30s)
/// Otherwise: client times out → sends new request → server still working on old one → backlog
/// If a query takes longer than 25s, it MUST be optimized with indexes/limits
const DEFAULT_TOOL_TIMEOUT_SECS: u64 = 25;

/// Configuration for HTTP server
#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_path: PathBuf,
    pub max_body_size: usize,
    /// If true, API key is required for all tool calls
    pub require_api_key: bool,
    /// Cache TTL for API keys in seconds
    pub api_key_cache_ttl: u64,
    /// If true, use HTTPS instead of HTTP
    pub tls_enabled: bool,
    /// Path to TLS certificate file
    pub tls_cert_file: Option<String>,
    /// Path to TLS key file
    pub tls_key_file: Option<String>,
    /// Timeout for long-running tool operations in seconds (default: 300)
    pub tool_timeout_secs: u64,
    /// If true, use synchronous (fsync) logging for crash debugging
    pub sync_logging: bool,
    /// Log level for ironbase-core internal logging (error, warn, info, debug, trace)
    pub core_log_level: Option<String>,
    /// Auto-compaction configuration
    pub auto_compact: crate::compaction::AutoCompactConfig,
    /// Embedding provider configuration (required for embedding/RAG features)
    pub embedding: Option<EmbeddingTomlConfig>,
}

/// Resolve the config file path the same way in every server mode (HTTP, stdio).
///
/// Order:
/// 1. `requested` (absolute, or relative to the working directory), if it exists
/// 2. `config.toml` next to the executable, if it exists
/// 3. otherwise `requested` (the caller sees that it does not exist and uses defaults)
pub fn resolve_config_path(requested: &Path) -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    resolve_config_path_in(requested, exe_dir.as_deref())
}

/// [`resolve_config_path`] with the executable's directory given explicitly.
fn resolve_config_path_in(requested: &Path, exe_dir: Option<&Path>) -> PathBuf {
    if requested.exists() {
        return requested.to_path_buf();
    }
    if let Some(exe_dir_config) = exe_dir.map(|dir| dir.join("config.toml")) {
        if exe_dir_config.exists() {
            return exe_dir_config;
        }
    }
    requested.to_path_buf()
}

/// Load configuration from environment or config file
/// Priority: CLI args (via env vars) > config file next to executable > defaults
pub fn load_config() -> Result<Config, Box<dyn std::error::Error>> {
    let config_path = std::env::var("MCP_CONFIG").unwrap_or_else(|_| "config.toml".to_string());
    let config_path = resolve_config_path(Path::new(&config_path));

    let mut config = if config_path.exists() {
        let content = std::fs::read_to_string(&config_path)?;
        // Normalize Windows CRLF to LF for TOML parsing
        let content = content.replace("\r\n", "\n");
        let toml_config: TomlConfig =
            toml::from_str(&content).map_err(|e| format!("Failed to parse config: {}", e))?;

        // Parse max_body_size if provided, otherwise use default
        let max_body_size = match &toml_config.server.max_body_size {
            Some(size_str) => parse_size(size_str)
                .map_err(|e| format!("Invalid max_body_size '{}': {}", size_str, e))?,
            None => DEFAULT_MAX_BODY_SIZE,
        };

        Config {
            host: toml_config.server.host,
            port: toml_config.server.port,
            database_path: PathBuf::from(toml_config.database.path),
            max_body_size,
            require_api_key: toml_config.security.require_api_key,
            api_key_cache_ttl: toml_config.security.api_key_cache_ttl,
            tls_enabled: toml_config.tls.enabled,
            tls_cert_file: toml_config.tls.cert_file,
            tls_key_file: toml_config.tls.key_file,
            tool_timeout_secs: toml_config.server.tool_timeout_secs,
            sync_logging: toml_config.logging.sync,
            core_log_level: toml_config.logging.core_level,
            auto_compact: toml_config.compaction,
            embedding: toml_config.embedding,
        }
    } else {
        // Check for IRONBASE_PATH env var
        let db_path =
            std::env::var("IRONBASE_PATH").unwrap_or_else(|_| "ironbase_data.mlite".to_string());
        Config {
            host: "0.0.0.0".to_string(),
            port: 8080,
            database_path: PathBuf::from(db_path),
            max_body_size: DEFAULT_MAX_BODY_SIZE,
            require_api_key: false,
            api_key_cache_ttl: 60,
            tls_enabled: false,
            tls_cert_file: None,
            tls_key_file: None,
            tool_timeout_secs: DEFAULT_TOOL_TIMEOUT_SECS,
            sync_logging: false,
            core_log_level: None,
            auto_compact: crate::compaction::AutoCompactConfig::default(),
            embedding: None,
        }
    };

    // CLI overrides via environment variables (set by main.rs from CLI args)
    if let Ok(port) = std::env::var("MCP_PORT") {
        if let Ok(p) = port.parse::<u16>() {
            config.port = p;
        }
    }
    if let Ok(host) = std::env::var("MCP_HOST") {
        config.host = host;
    }
    if let Ok(db_path) = std::env::var("IRONBASE_PATH") {
        config.database_path = PathBuf::from(db_path);
    }

    Ok(config)
}

// ============================================================================
// TOML Configuration Structs (internal)
// ============================================================================

#[derive(Debug, serde::Deserialize)]
struct TomlConfig {
    server: ServerConfig,
    database: DatabaseConfig,
    #[serde(default)]
    security: SecurityConfig,
    #[serde(default)]
    tls: TlsConfig,
    #[serde(default)]
    logging: LoggingConfig,
    #[serde(default)]
    compaction: crate::compaction::AutoCompactConfig,
    #[serde(default)]
    embedding: Option<EmbeddingTomlConfig>,
}

#[derive(Debug, serde::Deserialize)]
struct ServerConfig {
    host: String,
    port: u16,
    /// Max body size in human-readable format: "1GB", "500MB", "10KB"
    #[serde(default)]
    max_body_size: Option<String>,
    /// Timeout for long-running tool operations in seconds (default: 300)
    #[serde(default = "default_tool_timeout")]
    tool_timeout_secs: u64,
}

fn default_tool_timeout() -> u64 {
    DEFAULT_TOOL_TIMEOUT_SECS
}

#[derive(Debug, serde::Deserialize)]
struct DatabaseConfig {
    path: String,
}

#[derive(Debug, serde::Deserialize, Default)]
struct SecurityConfig {
    /// If true, API key is required for all tool calls
    #[serde(default)]
    require_api_key: bool,
    /// Cache TTL for API keys in seconds (default: 60)
    #[serde(default = "default_cache_ttl")]
    api_key_cache_ttl: u64,
}

fn default_cache_ttl() -> u64 {
    60
}

#[derive(Debug, serde::Deserialize, Default)]
struct TlsConfig {
    /// If true, server uses HTTPS instead of HTTP
    #[serde(default)]
    enabled: bool,
    /// Path to TLS certificate file (PEM format)
    #[serde(default)]
    cert_file: Option<String>,
    /// Path to TLS private key file (PEM format)
    #[serde(default)]
    key_file: Option<String>,
}

#[derive(Debug, serde::Deserialize, Default)]
struct LoggingConfig {
    /// If true, use synchronous (fsync) logging for crash debugging
    /// WARNING: This significantly impacts performance but guarantees log writes before crash
    #[serde(default)]
    sync: bool,
    /// Log level for ironbase-core internal logging (error, warn, info, debug, trace)
    /// Default: warn (production), override with IRONBASE_LOG_LEVEL env var
    #[serde(default)]
    core_level: Option<String>,
}

/// Embedding provider configuration from [embedding] TOML section
///
/// Supports: "ollama", "vllm", "openai". `provider` is required — no implicit default.
#[derive(Debug, Clone, serde::Deserialize, Default)]
pub struct EmbeddingTomlConfig {
    /// Provider type: "ollama" | "vllm" | "openai". Required.
    #[serde(default)]
    pub provider: Option<String>,
    /// Base URL for HTTP-based providers (e.g., "http://localhost:11434")
    #[serde(default)]
    pub base_url: Option<String>,
    /// Model name (e.g., "bge-m3", "nomic-embed-text")
    #[serde(default)]
    pub model: Option<String>,
    /// Batch size for backfill jobs (default: 32 for HTTP)
    #[serde(default)]
    pub batch_size: Option<usize>,
    /// Request timeout in seconds (default: 120)
    #[serde(default = "default_embedding_timeout")]
    pub timeout_secs: u64,
    /// Max retries for transient errors (default: 3)
    #[serde(default = "default_embedding_max_retries")]
    pub max_retries: usize,
    /// Base delay for exponential backoff in ms (default: 500)
    #[serde(default = "default_retry_base_delay")]
    pub retry_base_delay_ms: u64,
    /// API key (for OpenAI/cloud providers)
    #[serde(default)]
    pub api_key: Option<String>,
}

fn default_embedding_timeout() -> u64 {
    120
}

fn default_embedding_max_retries() -> usize {
    3
}

fn default_retry_base_delay() -> u64 {
    500
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_config_path_prefers_existing_requested_path() {
        let dir = tempfile::tempdir().unwrap();
        let requested = dir.path().join("custom.toml");
        std::fs::write(&requested, "").unwrap();
        let exe_dir = tempfile::tempdir().unwrap();
        std::fs::write(exe_dir.path().join("config.toml"), "").unwrap();

        assert_eq!(
            resolve_config_path_in(&requested, Some(exe_dir.path())),
            requested
        );
    }

    #[test]
    fn resolve_config_path_falls_back_to_config_next_to_executable() {
        let dir = tempfile::tempdir().unwrap();
        let requested = dir.path().join("missing.toml");
        let exe_dir = tempfile::tempdir().unwrap();
        let exe_config = exe_dir.path().join("config.toml");
        std::fs::write(&exe_config, "").unwrap();

        assert_eq!(
            resolve_config_path_in(&requested, Some(exe_dir.path())),
            exe_config
        );
    }

    #[test]
    fn resolve_config_path_keeps_requested_path_when_nothing_exists() {
        let dir = tempfile::tempdir().unwrap();
        let requested = dir.path().join("missing.toml");
        let exe_dir = tempfile::tempdir().unwrap();

        assert_eq!(
            resolve_config_path_in(&requested, Some(exe_dir.path())),
            requested
        );
        assert_eq!(resolve_config_path_in(&requested, None), requested);
    }

    /// Parse `content` into `TomlConfig`, failing on any key the server would
    /// silently ignore. The server itself stays lenient (unknown keys in
    /// existing configs must not stop it from starting); templates must not.
    fn parse_strict(content: &str) -> Result<TomlConfig, String> {
        let mut ignored = Vec::new();
        let config: TomlConfig =
            serde_ignored::deserialize(toml::Deserializer::new(content), |path| {
                ignored.push(path.to_string())
            })
            .map_err(|e| e.to_string())?;
        if !ignored.is_empty() {
            return Err(format!("keys not read by the server: {:?}", ignored));
        }
        Ok(config)
    }

    /// Uncomment the commented-out settings so that they are checked against
    /// the schema too. A comment counts as a setting when its text, on its
    /// own, is a TOML key/value or table header (any key spelling, spacing or
    /// indentation); prose comments are not valid TOML and stay comments.
    fn uncomment_settings(content: &str) -> String {
        content
            .lines()
            .map(|line| {
                let Some(text) = line.trim_start().strip_prefix('#') else {
                    return line.to_string();
                };
                let text = text.trim();
                match text.parse::<toml::Table>() {
                    Ok(table) if !table.is_empty() => text.to_string(),
                    _ => line.to_string(),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn uncomment_settings_finds_every_setting_spelling() {
        let content = "# prose: not a setting\n  #  [embedding]\n#provider=\"ollama\"\n\
                       #   \"quoted-key\" = 1\n# Default: 25\n";
        let out = uncomment_settings(content);
        assert_eq!(
            out,
            "# prose: not a setting\n[embedding]\nprovider=\"ollama\"\n\
             \"quoted-key\" = 1\n# Default: 25"
        );
    }

    const EXAMPLE: &str = include_str!("../../config.example.toml");
    const WINDOWS_DEFAULT: &str = include_str!("../../wix/config.default.toml");

    #[test]
    fn config_example_matches_schema() {
        let config = parse_strict(EXAMPLE).expect("config.example.toml");
        assert!(config.embedding.is_none(), "[embedding] is opt-in");
        if let Some(size) = &config.server.max_body_size {
            parse_size(size).expect("max_body_size");
        }

        let full = parse_strict(&uncomment_settings(EXAMPLE))
            .expect("config.example.toml with every setting uncommented");
        let embedding = full.embedding.expect("[embedding] section");
        assert!(embedding.provider.is_some());
        assert!(full.tls.cert_file.is_some() && full.tls.key_file.is_some());
        assert!(full.logging.core_level.is_some());
    }

    #[test]
    fn windows_default_config_matches_schema() {
        let config = parse_strict(WINDOWS_DEFAULT).expect("wix/config.default.toml");
        if let Some(size) = &config.server.max_body_size {
            parse_size(size).expect("max_body_size");
        }
        parse_strict(&uncomment_settings(WINDOWS_DEFAULT))
            .expect("wix/config.default.toml with every setting uncommented");
    }

    #[test]
    fn parse_strict_rejects_unknown_keys() {
        // The keys of the old "MCP DOCJL" example: the server ignores them.
        let old = "[server]\nhost = \"127.0.0.1\"\nport = 8080\n\
                   [database]\npath = \"x.mlite\"\nrequire_auth = true\n\
                   [[api_keys]]\nkey = \"k\"\n";
        let err = parse_strict(old).unwrap_err();
        assert!(err.contains("database.require_auth"), "{err}");
        assert!(err.contains("api_keys"), "{err}");
    }

    #[test]
    fn lenient_parse_still_accepts_unknown_keys() {
        // Existing configs (old example, old Windows default) keep working.
        let old = "[server]\nhost = \"127.0.0.1\"\nport = 8080\n\
                   [database]\npath = \"x.mlite\"\nrequire_auth = false\n\
                   [logging]\nlevel = \"info\"\n";
        let config: TomlConfig = toml::from_str(old).expect("lenient parse");
        assert!(!config.security.require_api_key);
    }
}
