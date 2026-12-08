//! Application configuration, stored outside the library.
//!
//! The configuration file holds the API token and the Git remote; it never
//! contains article data and it is never synchronized. Credentials for Git are
//! *not* stored here: Dewdrop delegates to the credential helper of the
//! system Git installation (see `docs/sync.md`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil;

/// Directory name used inside the platform configuration directory.
pub const CONFIG_DIR: &str = "dewdrop";
/// Directory used before the Dewdrop rename; still read so an existing
/// configuration (token, remote, settings) is not lost.
pub const LEGACY_CONFIG_DIR: &str = "open-pocket";
/// Configuration file name.
pub const CONFIG_FILE: &str = "config.json";
/// Minimum accepted API token length.
pub const MIN_TOKEN_LEN: usize = 32;
/// Current configuration schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 3;

/// Read an environment variable, falling back to its pre-rename name.
fn env_with_legacy(name: &str, legacy: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .or_else(|| std::env::var(legacy).ok())
        .filter(|value| !value.trim().is_empty())
}

/// Where the user's library lives by default.
#[must_use]
pub fn default_library_dir() -> PathBuf {
    if let Some(value) = env_with_legacy("DEWDROP_LIBRARY", "OPEN_POCKET_LIBRARY") {
        return PathBuf::from(value);
    }
    let documents = documents_dir();
    let current = documents.join("Dewdrop");
    let legacy = documents.join("Open Pocket");
    // Keep using the pre-rename folder while it is the one holding data.
    if !current.exists() && legacy.exists() {
        legacy
    } else {
        current
    }
}

fn documents_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::data_dir)
        .unwrap_or_else(std::env::temp_dir)
}

/// Default configuration path (`DEWDROP_CONFIG` overrides it).
#[must_use]
pub fn default_config_path() -> PathBuf {
    if let Some(value) = env_with_legacy("DEWDROP_CONFIG", "OPEN_POCKET_CONFIG") {
        return PathBuf::from(value);
    }
    let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    let current = base.join(CONFIG_DIR).join(CONFIG_FILE);
    let legacy = base.join(LEGACY_CONFIG_DIR).join(CONFIG_FILE);
    if !current.exists() && legacy.exists() {
        legacy
    } else {
        current
    }
}

/// Which Git host the user picked. Both are plain Git remotes; the value only
/// drives hints and validation in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SyncProvider {
    #[default]
    Github,
    Gitlab,
    /// Any other Git remote (self-hosted GitLab, Gitea, a bare repo on a NAS...).
    Other,
}

impl SyncProvider {
    /// Label shown in the UI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            SyncProvider::Github => "GitHub",
            SyncProvider::Gitlab => "GitLab",
            SyncProvider::Other => "Otro (Git genérico)",
        }
    }

    /// Guess the provider from a remote URL.
    #[must_use]
    pub fn detect(remote: &str) -> SyncProvider {
        let lower = remote.to_ascii_lowercase();
        if lower.contains("github.com") {
            SyncProvider::Github
        } else if lower.contains("gitlab") {
            SyncProvider::Gitlab
        } else {
            SyncProvider::Other
        }
    }
}

/// Local API configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiConfig {
    /// Start the local API together with the desktop app.
    pub enabled: bool,
    /// Loopback address to bind (validated, never a public interface).
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// Bearer token required by every request.
    pub token: String,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host: "127.0.0.1".to_string(),
            port: 47821,
            token: String::new(),
        }
    }
}

impl ApiConfig {
    /// Base URL the browser extension should point at.
    #[must_use]
    pub fn base_url(&self) -> String {
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!("http://{host}:{}", self.port)
    }
}

/// Optional Git synchronization.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncConfig {
    /// Provider selected by the user (informational).
    pub provider: SyncProvider,
    /// Remote repository URL. No credentials allowed.
    pub remote: Option<String>,
    /// Branch to track.
    pub branch: String,
    /// Run the background synchronization loop.
    pub auto: bool,
    /// Minutes between automatic attempts.
    pub interval_minutes: u32,
    /// Include `original.html` snapshots in the repository.
    pub include_original_html: bool,
    /// Articles excluded from synchronization.
    pub exclude_ids: Vec<String>,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            provider: SyncProvider::Github,
            remote: None,
            branch: "main".to_string(),
            auto: false,
            interval_minutes: 30,
            include_original_html: false,
            exclude_ids: Vec::new(),
        }
    }
}

impl SyncConfig {
    /// Whether a remote is configured.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.remote.as_deref().is_some_and(|r| !r.trim().is_empty())
    }

    /// Remote URL without surrounding whitespace.
    #[must_use]
    pub fn remote_url(&self) -> Option<&str> {
        self.remote
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
    }
}

/// Reading preferences of the desktop UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the operating system.
    #[default]
    System,
    Light,
    Dark,
}

/// Typography and layout of the reader.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReadingConfig {
    /// Base font size in points.
    pub font_size: f32,
    /// Maximum measure in points (keeps lines readable on wide screens).
    pub line_width: f32,
    /// Use a serif face for article text.
    pub serif: bool,
    /// UI color scheme.
    pub theme: Theme,
}

impl Default for ReadingConfig {
    fn default() -> Self {
        Self {
            font_size: 18.0,
            line_width: 680.0,
            serif: false,
            theme: Theme::System,
        }
    }
}

/// Where and how article data is stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageConfig {
    /// Keep the untouched HTML snapshot (`original.html`) next to the Markdown
    /// copy. Off by default: it makes the library much heavier.
    pub keep_original_html: bool,
}

/// Network behaviour for extraction.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NetworkConfig {
    /// User agent sent when fetching pages.
    pub user_agent: String,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Download the page and extract readable text when a bookmark is saved.
    /// Bookmarks do not need it, so it is off by default.
    pub fetch_content: bool,
    /// Skip all network requests (useful for offline testing).
    pub offline: bool,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            user_agent: format!(
                "Mozilla/5.0 (compatible; Dewdrop/{}; +https://github.com/jackby03/dewdrop)",
                crate::VERSION
            ),
            timeout_secs: 20,
            fetch_content: false,
            offline: false,
        }
    }
}

/// Desktop window preferences (panel layout). Purely cosmetic: the API and
/// the library never read them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UiConfig {
    /// Whether the left sidebar is visible.
    pub sidebar_open: bool,
    /// Sidebar width in points.
    pub sidebar_width: f32,
    /// Width of the details panel in points.
    pub details_width: f32,
}

impl UiConfig {
    /// Supported sidebar width.
    pub const SIDEBAR_RANGE: std::ops::RangeInclusive<f32> = 220.0..=360.0;
    /// Supported details width.
    pub const DETAILS_RANGE: std::ops::RangeInclusive<f32> = 320.0..=620.0;

    /// Clamp the widths to the supported range.
    pub fn normalize(&mut self) {
        let default = UiConfig::default();
        if !self.sidebar_width.is_finite() {
            self.sidebar_width = default.sidebar_width;
        }
        if !self.details_width.is_finite() {
            self.details_width = default.details_width;
        }
        self.sidebar_width = self
            .sidebar_width
            .clamp(*Self::SIDEBAR_RANGE.start(), *Self::SIDEBAR_RANGE.end());
        self.details_width = self
            .details_width
            .clamp(*Self::DETAILS_RANGE.start(), *Self::DETAILS_RANGE.end());
    }
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            sidebar_open: true,
            sidebar_width: 260.0,
            details_width: 392.0,
        }
    }
}

/// The whole configuration file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    /// Configuration schema version.
    pub schema_version: u32,
    /// Library root directory.
    pub library_dir: PathBuf,
    pub api: ApiConfig,
    pub sync: SyncConfig,
    pub reading: ReadingConfig,
    pub storage: StorageConfig,
    pub network: NetworkConfig,
    pub ai: crate::ai::AiSettings,
    pub ui: UiConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            library_dir: default_library_dir(),
            api: ApiConfig::default(),
            sync: SyncConfig::default(),
            reading: ReadingConfig::default(),
            storage: StorageConfig::default(),
            network: NetworkConfig::default(),
            ai: crate::ai::AiSettings::default(),
            ui: UiConfig::default(),
        }
    }
}

impl AppConfig {
    /// Default configuration path for this platform.
    #[must_use]
    pub fn default_path() -> PathBuf {
        default_config_path()
    }

    /// Load the configuration, creating it (with a fresh token) when missing.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.is_file() {
            let mut config: AppConfig = fsutil::read_json(path)?;
            if config.apply_migrations() {
                config.normalize();
                config.save_to(path)?;
            }
            Ok(config)
        } else {
            let mut config = AppConfig::default();
            config.normalize();
            config.save_to(path)?;
            Ok(config)
        }
    }

    /// Load a configuration file without creating anything.
    pub fn load(path: &Path) -> Result<Self> {
        let mut config: AppConfig = fsutil::read_json(path)?;
        config.normalize();
        Ok(config)
    }

    /// Persist the configuration atomically with user-only permissions.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let mut json = serde_json::to_string_pretty(self).map_err(|source| Error::Json {
            path: path.to_path_buf(),
            source,
        })?;
        json.push('\n');
        if let Some(parent) = path.parent() {
            fsutil::ensure_dir(parent)?;
        }

        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;

            use crate::error::IoContext;

            let tmp = path.with_extension("json.tmp");
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)
                .or_path(&tmp)?;
            file.write_all(json.as_bytes()).or_path(&tmp)?;
            file.sync_all().ok();
            std::fs::rename(&tmp, path).or_path(path)?;
        }
        #[cfg(not(unix))]
        {
            fsutil::write_atomic(path, json)?;
        }
        Ok(())
    }

    /// Ensure the token exists and the values are usable.
    pub fn normalize(&mut self) {
        if self.api.token.len() < MIN_TOKEN_LEN {
            self.api.token = generate_token();
        }
        if self.api.host.trim().is_empty() {
            self.api.host = "127.0.0.1".to_string();
        }
        if self.api.port < 1024 {
            self.api.port = 47821;
        }
        if self.sync.branch.trim().is_empty() {
            self.sync.branch = "main".to_string();
        }
        if self.sync.interval_minutes == 0 {
            self.sync.interval_minutes = 30;
        }
        self.ai.normalize();
        self.ui.normalize();
        if let Some(remote) = self.sync.remote.as_deref() {
            self.sync.remote = Some(normalize_remote(remote));
            if let Some(remote) = self.sync.remote.as_deref() {
                self.sync.provider = SyncProvider::detect(remote);
            }
        }
        self.schema_version = CONFIG_SCHEMA_VERSION;
    }

    fn apply_migrations(&mut self) -> bool {
        let mut changed = false;
        if self.schema_version < CONFIG_SCHEMA_VERSION {
            self.schema_version = CONFIG_SCHEMA_VERSION;
            changed = true;
        }
        if self.api.token.len() < MIN_TOKEN_LEN {
            self.api.token = generate_token();
            changed = true;
        }
        changed
    }

    /// Validate the values that protect the user (bind address, remote URL).
    pub fn validate(&self) -> Result<()> {
        if !is_loopback_host(&self.api.host) {
            return Err(Error::Config(format!(
                "la API local sólo puede escuchar en loopback, no en «{}»",
                self.api.host
            )));
        }
        if self.api.token.len() < MIN_TOKEN_LEN {
            return Err(Error::Config("token de API demasiado corto".into()));
        }
        if !(1024..=65535).contains(&self.api.port) {
            return Err(Error::Config("puerto de API fuera de rango".into()));
        }
        if let Some(remote) = self.sync.remote_url() {
            validate_remote(remote)?;
        }
        for id in &self.sync.exclude_ids {
            crate::ids::validate_id(id)?;
        }
        if !self.ai.base_url.is_empty() {
            let parsed = url::Url::parse(&self.ai.base_url)
                .map_err(|err| Error::Config(format!("dirección de IA inválida: {err}")))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err(Error::Config(
                    "la dirección de IA debe ser http o https".into(),
                ));
            }
        }
        if !(12.0..=32.0).contains(&self.reading.font_size) {
            return Err(Error::Config(
                "el tamaño de letra debe estar entre 12 y 32".into(),
            ));
        }
        if !(420.0..=1400.0).contains(&self.reading.line_width) {
            return Err(Error::Config(
                "el ancho de línea debe estar entre 420 y 1400".into(),
            ));
        }
        Ok(())
    }

    /// Replace the API token with a fresh random one.
    pub fn rotate_token(&mut self) -> String {
        self.api.token = generate_token();
        self.api.token.clone()
    }

    /// Directory of the library, honouring `~/` expansion.
    #[must_use]
    pub fn library_path(&self) -> PathBuf {
        expand_home(&self.library_dir)
    }
}

/// Expand a leading `~` using the home directory.
#[must_use]
pub fn expand_home(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw == "~" {
        return dirs::home_dir().unwrap_or_else(|| path.to_path_buf());
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\"))
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    path.to_path_buf()
}

/// Whether a host string is a loopback address we are allowed to bind.
#[must_use]
pub fn is_loopback_host(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    matches!(host, "127.0.0.1" | "::1" | "localhost")
}

/// Turn a relative local path into an absolute one.
///
/// Git resolves relative remotes against the repository, which is confusing when
/// the user types a path in a different directory, so Dewdrop always stores
/// absolute paths in the configuration.
#[must_use]
pub fn normalize_remote(remote: &str) -> String {
    let remote = remote.trim();
    if remote.contains("://") || remote.starts_with("git@") || remote.starts_with("\\\\") {
        return remote.to_string();
    }
    let expanded = expand_home(Path::new(remote));
    std::path::absolute(&expanded).map_or_else(
        |_| expanded.to_string_lossy().into_owned(),
        |path| path.to_string_lossy().into_owned(),
    )
}

/// Reject remotes that would leak credentials into the configuration file or
/// the library.
///
/// Accepted forms: `https://`, `http://`, `ssh://`, `git@host:path` and plain
/// filesystem paths (a bare repository on a local or network drive).
pub fn validate_remote(remote: &str) -> Result<()> {
    let remote = remote.trim();
    if remote.is_empty() {
        return Err(Error::Config("el remoto no puede estar vacío".into()));
    }
    if remote.len() > 4096 {
        return Err(Error::Config("la URL del remoto es demasiado larga".into()));
    }
    if remote.starts_with("git@") || remote.starts_with("ssh://") {
        return Ok(());
    }
    if !remote.contains("://") {
        // Local path: Git resolves it relative to the repository.
        return Ok(());
    }
    let parsed = url::Url::parse(remote)
        .map_err(|err| Error::Config(format!("URL de remoto inválida: {err}")))?;
    if parsed.password().is_some() || !parsed.username().is_empty() {
        return Err(Error::Config(
            "no guardes credenciales en la URL del remoto: usa el gestor de credenciales de Git o una clave SSH"
                .into(),
        ));
    }
    match parsed.scheme() {
        "https" | "http" | "file" => Ok(()),
        other => Err(Error::Config(format!(
            "esquema de remoto no soportado: {other}"
        ))),
    }
}

/// Generate a cryptographically random API token (48 hex characters).
#[must_use]
pub fn generate_token() -> String {
    let mut bytes = [0u8; 24];
    if getrandom::fill(&mut bytes).is_err() {
        // Extremely unlikely; a timestamp based token is still better than none.
        let stamp = crate::time::now().timestamp_nanos_opt().unwrap_or_default();
        for (index, slot) in bytes.iter_mut().enumerate() {
            *slot = ((stamp >> (index % 8 * 8)) & 0xff) as u8;
        }
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_once_normalized() {
        let mut config = AppConfig::default();
        config.normalize();
        config.validate().unwrap();
        assert_eq!(config.api.token.len(), 48);
        assert!(config.api.base_url().starts_with("http://127.0.0.1:"));
    }

    #[test]
    fn tokens_are_unique_and_hex() {
        let a = generate_token();
        let b = generate_token();
        assert_ne!(a, b);
        assert_eq!(a.len(), 48);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn ui_preferences_default_clamp_and_round_trip() {
        // Old files without the section keep the defaults.
        let config: AppConfig = serde_json::from_str(r#"{"schemaVersion":3}"#).unwrap();
        assert_eq!(config.ui, UiConfig::default());

        let mut ui = UiConfig {
            sidebar_open: false,
            sidebar_width: 10.0,
            details_width: 9999.0,
        };
        ui.normalize();
        assert_eq!(ui.sidebar_width, *UiConfig::SIDEBAR_RANGE.start());
        assert_eq!(ui.details_width, *UiConfig::DETAILS_RANGE.end());

        let json = serde_json::to_string(&ui).unwrap();
        let back: UiConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ui);
    }

    #[test]
    fn round_trip_and_migration() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let config = AppConfig::load_or_create(&path).unwrap();
        assert!(path.is_file());
        let loaded = AppConfig::load(&path).unwrap();
        assert_eq!(loaded.api.token, config.api.token);
        assert_eq!(loaded.library_dir, config.library_dir);

        // A file without a token gets one on load.
        let mut raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        raw["api"]["token"] = serde_json::json!("");
        raw["schemaVersion"] = serde_json::json!(1);
        std::fs::write(&path, serde_json::to_string_pretty(&raw).unwrap()).unwrap();
        let repaired = AppConfig::load_or_create(&path).unwrap();
        assert_eq!(repaired.api.token.len(), 48);
        assert_eq!(repaired.schema_version, CONFIG_SCHEMA_VERSION);
    }

    #[test]
    fn rejects_public_bind_addresses() {
        let mut config = AppConfig::default();
        config.normalize();
        for host in ["0.0.0.0", "192.168.1.10", "example.com", "::"] {
            config.api.host = host.to_string();
            assert!(config.validate().is_err(), "{host} must be rejected");
        }
        for host in ["127.0.0.1", "::1", "localhost", "[::1]"] {
            config.api.host = host.to_string();
            config.validate().unwrap();
        }
    }

    #[test]
    fn rejects_credentials_in_remote() {
        assert!(validate_remote("https://user:token@github.com/me/lib.git").is_err());
        assert!(validate_remote("https://github.com/me/lib.git").is_ok());
        assert!(validate_remote("git@github.com:me/lib.git").is_ok());
        assert!(validate_remote("ssh://git@gitlab.com/me/lib.git").is_ok());
        assert!(validate_remote("D:/respaldo/dewdrop.git").is_ok());
        assert!(validate_remote("\\\\nas\\repo").is_ok());
        assert!(validate_remote("ftp://example.com/x").is_err());
        assert!(validate_remote("  ").is_err());
    }

    #[test]
    fn provider_detection() {
        assert_eq!(
            SyncProvider::detect("git@github.com:me/lib.git"),
            SyncProvider::Github
        );
        assert_eq!(
            SyncProvider::detect("https://gitlab.com/me/lib.git"),
            SyncProvider::Gitlab
        );
        assert_eq!(
            SyncProvider::detect("https://git.example.com/me/lib.git"),
            SyncProvider::Other
        );
    }

    #[test]
    fn home_expansion() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_home(Path::new("~/lib")), home.join("lib"));
        assert_eq!(
            expand_home(Path::new("/abs/lib")),
            PathBuf::from("/abs/lib")
        );
    }

    #[test]
    fn base_url_wraps_ipv6() {
        let config = ApiConfig {
            host: "::1".into(),
            port: 47821,
            ..ApiConfig::default()
        };
        assert_eq!(config.base_url(), "http://[::1]:47821");
    }
}
