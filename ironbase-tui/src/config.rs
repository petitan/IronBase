//! Configuration management

use crate::theme::ThemeName;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// MCP Transport mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TransportMode {
    /// HTTP transport (connect to external MCP server)
    #[default]
    Http,
    /// Stdio transport (spawn MCP server as child process)
    Stdio,
}

/// Application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Current theme
    #[serde(default)]
    pub theme: ThemeName,

    /// Last opened database path
    pub last_db_path: Option<PathBuf>,

    // === MCP Settings ===
    /// Transport mode (http or stdio)
    #[serde(default)]
    pub transport: TransportMode,

    /// MCP server HTTP URL (for Http transport)
    #[serde(default = "default_mcp_url")]
    pub mcp_url: String,

    /// MCP server binary path (for Stdio transport)
    pub mcp_server_path: Option<PathBuf>,

    /// MCP server API key (for Http transport authentication)
    pub mcp_api_key: Option<String>,

    /// Accept self-signed/invalid TLS certificates (for HTTPS)
    #[serde(default)]
    pub mcp_insecure: bool,

    /// UI language (`"hu"` / `"en"`); unset: the system's (`LANG`). An
    /// unknown value counts as unset (and is logged), not as a broken file.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::i18n::Language::deserialize_lenient"
    )]
    pub language: Option<crate::i18n::Language>,
}

fn default_mcp_url() -> String {
    "http://127.0.0.1:8080".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: ThemeName::Claude,
            last_db_path: None,
            transport: TransportMode::Http,
            mcp_url: default_mcp_url(),
            mcp_server_path: None,
            mcp_api_key: None,
            mcp_insecure: false,
            language: None,
        }
    }
}

impl Config {
    /// Get config file path
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|p| p.join("ironbase-tui").join("config.toml"))
    }

    /// Get default MCP server path (relative to workspace)
    pub fn default_mcp_server_path() -> PathBuf {
        // Try to find the MCP server binary
        let candidates = [
            PathBuf::from("./mcp-server/target/release/mcp-ironbase-server"),
            PathBuf::from("../mcp-server/target/release/mcp-ironbase-server"),
            PathBuf::from("/usr/local/bin/mcp-ironbase-server"),
        ];

        for path in candidates {
            if path.exists() {
                return path;
            }
        }

        // Fallback to default path
        PathBuf::from("./mcp-server/target/release/mcp-ironbase-server")
    }

    /// Load config from file. A missing file is the default config; an
    /// unreadable or invalid file is an error, and the caller must not save
    /// over it (that would replace the user's file with defaults).
    pub fn try_load() -> anyhow::Result<Self> {
        match Self::config_path() {
            Some(path) => Self::load_from(&path),
            None => Ok(Self::default()),
        }
    }

    /// Load the config file at `path` (as [`Self::try_load`])
    pub fn load_from(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("{}: {}", path.display(), e))?;
        // The Display of a TOML error quotes the offending source line, which can
        // be the API key line: report the position and the message only.
        toml::from_str(&content).map_err(|e| {
            let line = e.span().map(|span| {
                content[..span.start.min(content.len())]
                    .lines()
                    .count()
                    .max(1)
            });
            match line {
                Some(line) => {
                    anyhow::anyhow!("{}: line {}: {}", path.display(), line, e.message())
                }
                None => anyhow::anyhow!("{}: {}", path.display(), e.message()),
            }
        })
    }

    /// Save config to file
    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path().ok_or_else(|| anyhow::anyhow!("No config directory"))?;
        self.save_to(&path)
    }

    /// Save to the config file at `path`. The content goes to a temp file
    /// next to it, renamed over it only when complete (a failed write leaves
    /// the old file as it was). On Unix the file is owner-only (0600), as it
    /// can hold API keys; elsewhere it gets the directory's permissions.
    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        // A bare file name has an empty parent: the current directory
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self)?;
        let name = path
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("{}: not a file path", path.display()))?;
        let temp = path.with_file_name(format!(
            ".{}.{}.tmp",
            name.to_string_lossy(),
            std::process::id()
        ));
        let written = Self::write_owner_only(&temp, content.as_bytes())
            .and_then(|()| std::fs::rename(&temp, path));
        if written.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        Ok(written?)
    }

    /// Write a new file, owner-only on Unix from the start
    fn write_owner_only(path: &Path, content: &[u8]) -> std::io::Result<()> {
        use std::io::Write;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path)?;
        #[cfg(unix)]
        {
            // A leftover temp file of a crashed save keeps its old mode
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(content)?;
        file.sync_all()
    }

    /// Get MCP API key from config or environment
    pub fn get_mcp_api_key(&self) -> Option<String> {
        self.mcp_api_key
            .clone()
            .or_else(|| std::env::var("IRONBASE_API_KEY").ok())
    }

    /// Get MCP server path (from config or default)
    pub fn get_mcp_server_path(&self) -> PathBuf {
        self.mcp_server_path
            .clone()
            .unwrap_or_else(Self::default_mcp_server_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The save goes through a temp file renamed over the target: a failed
    /// write leaves the old file whole (it was truncated first, so a full
    /// disk emptied it), and a good one leaves no temp file behind
    #[test]
    fn test_failed_save_keeps_the_old_file() {
        let path = temp_config_path("atomic");
        let old = Config {
            mcp_url: "http://old:1".to_string(),
            ..Config::default()
        };
        old.save_to(&path).unwrap();
        let dir = path.parent().unwrap();
        assert_eq!(
            std::fs::read_dir(dir).unwrap().count(),
            1,
            "no temp file left"
        );

        // The temp file cannot be created: a directory in its place
        let temp = dir.join(format!(".config.toml.{}.tmp", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let new = Config {
            mcp_url: "http://new:2".to_string(),
            ..Config::default()
        };
        assert!(new.save_to(&path).is_err());
        assert_eq!(Config::load_from(&path).unwrap().mcp_url, "http://old:1");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `--config tuti.toml`: a bare file name is saved in the current
    /// directory
    #[test]
    fn test_save_to_a_bare_file_name() {
        let name = format!("tuti-tui-bare-{}.toml", std::process::id());
        let path = Path::new(&name);
        Config::default().save_to(path).unwrap();
        assert!(path.exists());
        let _ = std::fs::remove_file(path);
    }

    fn temp_config_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tuti-tui-config-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config.toml")
    }

    #[test]
    fn test_missing_config_file_is_default() {
        let path = temp_config_path("missing");
        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.mcp_url, default_mcp_url());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A broken file must be an error, not silently the default config
    /// (the exit-save would then overwrite the user's file)
    #[test]
    fn test_invalid_config_file_is_an_error() {
        let path = temp_config_path("invalid");
        std::fs::write(&path, "theme = [this is not toml").unwrap();
        let err = Config::load_from(&path).unwrap_err();
        assert!(err.to_string().contains("config.toml"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_config_error_does_not_quote_the_api_key_line() {
        let path = temp_config_path("secret-line");
        // Broken on the key line itself: the error must name the line, not show it
        std::fs::write(
            &path,
            "mcp_url = \"http://127.0.0.1:8080\"\nmcp_api_key = \"sk-very-secret-value\n",
        )
        .unwrap();
        let err = Config::load_from(&path).unwrap_err().to_string();
        assert!(!err.contains("sk-very-secret-value"), "{err}");
        assert!(err.contains("line 2"), "{err}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_save_and_load_round_trip() {
        let path = temp_config_path("roundtrip");
        let config = Config {
            mcp_url: "https://db.example:9000/mcp".to_string(),
            last_db_path: Some(PathBuf::from("/data/x.mlite")),
            ..Config::default()
        };
        config.save_to(&path).unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded.mcp_url, config.mcp_url);
        assert_eq!(loaded.last_db_path, config.last_db_path);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// `language` is optional: an older file without it loads (the system
    /// language is used), an unset one is not written, a set one round-trips
    #[test]
    fn test_language_is_optional_and_round_trips() {
        use crate::i18n::Language;
        let path = temp_config_path("language");
        std::fs::write(&path, "mcp_url = \"http://127.0.0.1:8080\"\n").unwrap();
        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.language, None);
        config.save_to(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("language"));

        let config = Config {
            language: Some(Language::En),
            ..Config::default()
        };
        config.save_to(&path).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("language = \"en\""));
        assert_eq!(
            Config::load_from(&path).unwrap().language,
            Some(Language::En)
        );

        // Any letter case; an unknown value is unset, the rest of the file loads
        std::fs::write(&path, "mcp_url = \"http://x:1\"\nlanguage = \"HU\"\n").unwrap();
        assert_eq!(
            Config::load_from(&path).unwrap().language,
            Some(Language::Hu)
        );
        std::fs::write(&path, "mcp_url = \"http://x:1\"\nlanguage = \"de\"\n").unwrap();
        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.language, None);
        assert_eq!(config.mcp_url, "http://x:1");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// `anthropic_api_key` and `recipes_dir` were removed from `Config`; a
    /// file written by an older version still has them and must still load
    #[test]
    fn test_config_with_removed_keys_still_loads() {
        let path = temp_config_path("oldkeys");
        std::fs::write(
            &path,
            r#"theme = "Claude"
last_db_path = "/data/x.mlite"
anthropic_api_key = "sk-old"
recipes_dir = "/home/user/recipes"
transport = "stdio"
mcp_url = "https://db.example:9000/mcp"
mcp_insecure = true
"#,
        )
        .unwrap();
        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.last_db_path, Some(PathBuf::from("/data/x.mlite")));
        assert_eq!(config.transport, TransportMode::Stdio);
        assert_eq!(config.mcp_url, "https://db.example:9000/mcp");
        assert!(config.mcp_insecure);

        // Saving drops the removed keys
        config.save_to(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("anthropic_api_key"));
        assert!(!saved.contains("recipes_dir"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn test_config_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp_config_path("mode");

        // New file
        Config::default().save_to(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        // Existing world-readable file is narrowed
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        Config::default().save_to(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
