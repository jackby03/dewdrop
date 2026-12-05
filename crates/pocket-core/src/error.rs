use std::path::{Path, PathBuf};

/// Result alias used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Errors surfaced to the CLI, the API and the desktop app.
///
/// Every variant carries enough context to be shown to a human without a
/// backtrace, and exposes a stable [`Error::code`] for machine consumption.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("error de entrada/salida en {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON inválido en {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("el artículo «{id}» no existe en la biblioteca")]
    ArticleNotFound { id: String },

    #[error("la colección «{id}» no existe")]
    CollectionNotFound { id: String },

    #[error("la colección «{id}» no puede ser su propia antecesora")]
    CollectionCycle { id: String },

    #[error("el highlight «{id}» no existe")]
    HighlightNotFound { id: String },

    #[error("la ruta {path} no es una biblioteca de Open Pocket")]
    NotALibrary { path: PathBuf },

    #[error("identificador de artículo inválido: «{id}»")]
    InvalidId { id: String },

    #[error("URL inválida: «{input}» ({reason})")]
    InvalidUrl { input: String, reason: String },

    #[error("argumento inválido: {0}")]
    InvalidArgument(String),

    #[error("no se pudo extraer el contenido: {0}")]
    Extract(String),

    #[error("error de red: {0}")]
    Network(String),

    #[error("Git no está disponible: {0}")]
    GitUnavailable(String),

    #[error("el comando `{command}` falló ({status}): {stderr}")]
    Git {
        command: String,
        status: String,
        stderr: String,
    },

    #[error("hay conflictos de sincronización en: {paths}")]
    SyncConflict { paths: String },

    #[error("error del índice de búsqueda: {0}")]
    Index(String),

    #[error("error de configuración: {0}")]
    Config(String),

    #[error("operación no soportada: {0}")]
    Unsupported(String),
}

impl Error {
    /// Stable, machine readable error code used by the local API.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io { .. } => "io",
            Error::Json { .. } => "invalid_json",
            Error::ArticleNotFound { .. } => "not_found",
            Error::CollectionNotFound { .. } => "collection_not_found",
            Error::CollectionCycle { .. } => "collection_cycle",
            Error::HighlightNotFound { .. } => "highlight_not_found",
            Error::NotALibrary { .. } => "not_a_library",
            Error::InvalidId { .. } => "invalid_id",
            Error::InvalidUrl { .. } => "invalid_url",
            Error::InvalidArgument(_) => "invalid_argument",
            Error::Extract(_) => "extract_failed",
            Error::Network(_) => "network",
            Error::GitUnavailable(_) => "git_unavailable",
            Error::Git { .. } => "git_failed",
            Error::SyncConflict { .. } => "sync_conflict",
            Error::Index(_) => "index_failed",
            Error::Config(_) => "config",
            Error::Unsupported(_) => "unsupported",
        }
    }

    /// Attach a path to a raw I/O error.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    /// Attach a path to a JSON decoding/encoding error.
    pub fn json(path: impl Into<PathBuf>, source: serde_json::Error) -> Self {
        Error::Json {
            path: path.into(),
            source,
        }
    }
}

/// Convenience extension trait to add path context to `io::Result`.
pub trait IoContext<T> {
    fn or_path(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn or_path(self, path: impl Into<PathBuf>) -> Result<T> {
        let path = path.into();
        self.map_err(|source| Error::Io { path, source })
    }
}

/// Read a file into a `String`, adding path context on failure.
pub fn read_to_string(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}
