//! The article metadata document (`article.json`) and small display helpers.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::highlights::Highlight;
use crate::ids;
use crate::text;
use crate::time;
use crate::{ARTICLE_SCHEMA_VERSION, VERSION};

/// Reading state of an article.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash, PartialOrd, Ord,
)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Saved, not read yet.
    #[default]
    Unread,
    /// Read at least once.
    Read,
    /// Kept for later but out of the way.
    Archived,
}

impl Status {
    /// Every status, in the order used by the UI filters.
    pub const ALL: [Status; 3] = [Status::Unread, Status::Read, Status::Archived];

    /// Stable token written to `article.json` and accepted by the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Unread => "unread",
            Status::Read => "read",
            Status::Archived => "archived",
        }
    }

    /// Spanish label for the desktop UI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Status::Unread => "Pendiente",
            Status::Read => "Leído",
            Status::Archived => "Archivado",
        }
    }

    /// Parse a token coming from the API or the CLI; unknown values are rejected
    /// so a typo never silently archives an article.
    #[must_use]
    pub fn parse(value: &str) -> Option<Status> {
        match value.trim().to_ascii_lowercase().as_str() {
            "unread" | "pending" | "pendiente" => Some(Status::Unread),
            "read" | "leido" | "leído" => Some(Status::Read),
            "archived" | "archivado" => Some(Status::Archived),
            _ => None,
        }
    }
}

/// Kind of resource behind a bookmark, mirroring Raindrop's `type` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum ArticleKind {
    /// A plain link (default when nothing else is known).
    #[default]
    Link,
    /// A page whose readable content is worth archiving.
    Article,
    Image,
    Video,
    Document,
    Audio,
}

impl ArticleKind {
    /// Every kind, in the order used by the filters.
    pub const ALL: [ArticleKind; 6] = [
        ArticleKind::Link,
        ArticleKind::Article,
        ArticleKind::Image,
        ArticleKind::Video,
        ArticleKind::Document,
        ArticleKind::Audio,
    ];

    /// Stable token written to `article.json` and accepted by the search
    /// grammar (`type:video`).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ArticleKind::Link => "link",
            ArticleKind::Article => "article",
            ArticleKind::Image => "image",
            ArticleKind::Video => "video",
            ArticleKind::Document => "document",
            ArticleKind::Audio => "audio",
        }
    }

    /// Spanish label for the UI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            ArticleKind::Link => "Enlace",
            ArticleKind::Article => "Artículo",
            ArticleKind::Image => "Imagen",
            ArticleKind::Video => "Vídeo",
            ArticleKind::Document => "Documento",
            ArticleKind::Audio => "Audio",
        }
    }

    /// Parse a token from the API, an import or the search grammar.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "link" | "enlace" => Some(ArticleKind::Link),
            "article" | "articulo" | "artículo" => Some(ArticleKind::Article),
            "image" | "imagen" | "photo" | "foto" => Some(ArticleKind::Image),
            "video" | "vídeo" => Some(ArticleKind::Video),
            "document" | "documento" | "pdf" => Some(ArticleKind::Document),
            "audio" => Some(ArticleKind::Audio),
            _ => None,
        }
    }

    /// Best guess from the URL alone. Content extraction may refine it later.
    #[must_use]
    pub fn infer(url: &str) -> Self {
        let Ok(parsed) = url::Url::parse(url) else {
            return ArticleKind::Link;
        };
        let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
        let path = parsed.path().to_ascii_lowercase();
        let extension = path
            .rsplit_once('.')
            .map(|(_, ext)| ext)
            .unwrap_or_default();
        match extension {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "avif" | "bmp" => {
                return ArticleKind::Image;
            }
            "mp4" | "webm" | "mov" | "mkv" | "avi" | "m3u8" => return ArticleKind::Video,
            "mp3" | "wav" | "ogg" | "m4a" | "flac" | "opus" => return ArticleKind::Audio,
            "pdf" | "doc" | "docx" | "ppt" | "pptx" | "xls" | "xlsx" | "epub" => {
                return ArticleKind::Document;
            }
            _ => {}
        }
        if host.contains("youtube.")
            || host == "youtu.be"
            || host.contains("vimeo.")
            || host.contains("twitch.")
        {
            return ArticleKind::Video;
        }
        ArticleKind::Link
    }
}

/// Metadata stored in `articles/<id>/article.json`.
///
/// Field names are camelCase on disk to match the documented format. Unknown
/// fields written by newer versions are preserved in [`Article::extra`] instead
/// of being dropped.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    /// Format version of this document.
    pub schema_version: u32,
    /// Directory name of the article; immutable.
    pub id: String,
    /// Canonical URL of the saved page.
    pub url: String,
    /// Human readable title; falls back to the URL when extraction failed.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub site_name: Option<String>,
    /// When the page was originally published, if known. RFC 3339 preferred.
    #[serde(default)]
    pub published_at: Option<String>,
    /// When the user saved it. RFC 3339.
    pub saved_at: String,
    /// Last metadata change. RFC 3339.
    pub updated_at: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub favorite: bool,
    /// Identifier of the collection; `None` means Unsorted.
    #[serde(default)]
    pub collection_id: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Folder path (``"Trabajo/Clientes"``), kept as a read-only mirror of the
    /// collection path during the 1.x series so v1 clients keep working.
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub notes: String,
    /// Description written by the user. Independent from the automatic
    /// `excerpt`; the API and the editor write this field.
    #[serde(default)]
    pub description: String,
    /// Description or short plain-text preview used by the library list.
    #[serde(default)]
    pub excerpt: Option<String>,
    /// Kind of resource (`link`, `article`, `image`, `video`, `document`, `audio`).
    #[serde(rename = "type", default)]
    pub kind: ArticleKind,
    /// Relative path of the cover inside the library (`assets/covers/…`).
    #[serde(default)]
    pub cover: Option<String>,
    /// Relative path of the cached favicon (`assets/favicons/…`).
    #[serde(default)]
    pub favicon: Option<String>,
    /// Highlights embedded in the bookmark, newest last.
    #[serde(default)]
    pub highlights: Vec<Highlight>,
    /// When the bookmark was moved to the trash; `None` when active.
    #[serde(default)]
    pub trashed_at: Option<String>,
    /// Set when the last check found the link broken.
    #[serde(default)]
    pub broken: bool,
    /// Optional local reminder, RFC 3339 (future feature; accepted now so it is
    /// preserved across versions).
    #[serde(default)]
    pub reminder: Option<String>,
    #[serde(default)]
    pub word_count: Option<u32>,
    #[serde(default)]
    pub reading_minutes: Option<u32>,
    /// BCP 47 language tag when the page declares one.
    #[serde(default)]
    pub lang: Option<String>,
    /// Relative path of the readable copy inside the article directory.
    #[serde(default = "default_content_file")]
    pub content_file: String,
    /// Relative path of the untouched HTML snapshot, when stored.
    #[serde(default)]
    pub original_html_file: Option<String>,
    /// SHA-256 of `content.md`, used to detect no-op rewrites.
    #[serde(default)]
    pub content_hash: Option<String>,
    /// When true the article is skipped by Git synchronization.
    #[serde(default)]
    pub sync_excluded: bool,
    /// Fields written by future versions are kept verbatim.
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

fn default_content_file() -> String {
    "content.md".to_string()
}

fn valid_asset_path(path: &str) -> bool {
    let path = path.trim();
    path.starts_with("assets/")
        && !path.contains("..")
        && !path.contains('\\')
        && !path.starts_with('/')
        && path.len() <= 240
}

impl Article {
    /// Build a minimal article for a freshly saved URL.
    #[must_use]
    pub fn new(url: impl Into<String>, title: impl Into<String>) -> Self {
        let now = time::now_rfc3339();
        let url = url.into();
        let kind = ArticleKind::infer(&url);
        Self {
            schema_version: ARTICLE_SCHEMA_VERSION,
            id: ids::new_id(&url),
            title: title.into(),
            url,
            author: None,
            site_name: None,
            published_at: None,
            saved_at: now.clone(),
            updated_at: now,
            status: Status::Unread,
            favorite: false,
            collection_id: None,
            tags: Vec::new(),
            folder: None,
            notes: String::new(),
            description: String::new(),
            excerpt: None,
            kind,
            cover: None,
            favicon: None,
            highlights: Vec::new(),
            trashed_at: None,
            broken: false,
            reminder: None,
            word_count: None,
            reading_minutes: None,
            lang: None,
            content_file: default_content_file(),
            original_html_file: None,
            content_hash: None,
            sync_excluded: false,
            extra: Map::new(),
        }
    }

    /// Mark the article as modified now.
    pub fn touch(&mut self) {
        self.updated_at = time::now_rfc3339();
    }

    /// Whether the bookmark is in the trash.
    #[must_use]
    pub fn is_trashed(&self) -> bool {
        self.trashed_at.is_some()
    }

    /// Whether the bookmark lives in Unsorted.
    #[must_use]
    pub fn is_unsorted(&self) -> bool {
        self.collection_id.is_none() && self.trashed_at.is_none()
    }

    /// Move to a collection by id; `None` moves it to Unsorted. The folder
    /// mirror is updated by the service once it knows the collection path.
    pub fn set_collection(&mut self, collection_id: Option<String>) {
        self.collection_id = collection_id.filter(|id| !id.trim().is_empty());
    }

    /// Title to show, never empty.
    #[must_use]
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            self.url.as_str()
        } else {
            self.title.trim()
        }
    }

    /// Host part of the URL (`example.com`), used by the list and the reader.
    #[must_use]
    pub fn domain(&self) -> String {
        url::Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .map(|host| host.trim_start_matches("www.").to_string())
            .unwrap_or_default()
    }

    /// Replace the tag list with a normalized, de-duplicated version.
    pub fn set_tags(&mut self, tags: impl IntoIterator<Item = String>) {
        self.tags = text::normalize_tags(tags);
    }

    /// Add one tag if it is not present already (case-insensitive).
    pub fn add_tag(&mut self, tag: &str) {
        let mut tags = self.tags.clone();
        tags.push(tag.to_string());
        self.set_tags(tags);
    }

    /// Move the bookmark to a folder path; an empty or unusable path clears it.
    pub fn set_folder(&mut self, path: &str) {
        self.folder = text::normalize_folder(path);
    }

    /// Remove a tag (case-insensitive).
    pub fn remove_tag(&mut self, tag: &str) {
        let needle = tag.trim().to_lowercase();
        self.tags.retain(|t| t.to_lowercase() != needle);
    }

    /// Whether the article carries `tag`.
    #[must_use]
    pub fn has_tag(&self, tag: &str) -> bool {
        let needle = tag.trim().to_lowercase();
        self.tags.iter().any(|t| t.to_lowercase() == needle)
    }

    /// Recompute derived fields (excerpt, word count, reading time) from the
    /// readable Markdown copy. `description` is user text and is never touched.
    pub fn recompute_derived(&mut self, markdown: &str) {
        let plain = text::markdown_to_plain(markdown);
        let words = text::word_count(&plain);
        self.word_count = Some(words);
        self.reading_minutes = Some(text::reading_minutes(words));
        self.excerpt = Some(text::excerpt(&plain, 240));
    }

    /// Validate the fields that map to filesystem paths.
    pub fn validate(&self) -> Result<()> {
        ids::validate_id(&self.id)?;
        if self.url.trim().is_empty() {
            return Err(Error::InvalidArgument("la URL no puede estar vacía".into()));
        }
        if let Some(folder) = &self.folder
            && text::normalize_folder(folder).as_deref() != Some(folder.as_str())
        {
            return Err(Error::InvalidArgument(format!(
                "carpeta no normalizada: «{folder}»"
            )));
        }
        if let Some(collection_id) = &self.collection_id
            && !ids::is_short_id("c_", collection_id)
        {
            return Err(Error::InvalidArgument(format!(
                "identificador de colección inválido: «{collection_id}» (formato c_ + 8 hex)"
            )));
        }
        if self.description.chars().count() > 10_000 {
            return Err(Error::InvalidArgument(
                "la descripción supera los 10 000 caracteres".into(),
            ));
        }
        for (label, path) in [("portada", &self.cover), ("favicon", &self.favicon)] {
            if let Some(path) = path
                && !valid_asset_path(path)
            {
                return Err(Error::InvalidArgument(format!(
                    "ruta de {label} inválida: «{path}»"
                )));
            }
        }
        let mut highlight_ids = std::collections::BTreeSet::new();
        for highlight in &self.highlights {
            highlight.validate()?;
            if !highlight_ids.insert(highlight.id.as_str()) {
                return Err(Error::InvalidArgument(format!(
                    "highlight duplicado: «{}»",
                    highlight.id
                )));
            }
        }
        if self.content_file.contains('/') || self.content_file.contains('\\') {
            return Err(Error::InvalidArgument(
                "contentFile debe ser un nombre de fichero simple".into(),
            ));
        }
        if let Some(original) = &self.original_html_file
            && (original.contains('/') || original.contains('\\'))
        {
            return Err(Error::InvalidArgument(
                "originalHtmlFile debe ser un nombre de fichero simple".into(),
            ));
        }
        Ok(())
    }

    /// One-line description for the API and the CLI.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "{} [{}] {}{}",
            self.display_title(),
            self.status.as_str(),
            self.url,
            if self.tags.is_empty() {
                String::new()
            } else {
                format!(" #{}", self.tags.join(" #"))
            }
        )
    }
}

/// Metadata for the library root (`library.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryMeta {
    pub schema_version: u32,
    pub created_at: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub generator: Option<String>,
}

impl Default for LibraryMeta {
    fn default() -> Self {
        Self {
            schema_version: crate::LIBRARY_SCHEMA_VERSION,
            created_at: time::now_rfc3339(),
            name: None,
            generator: Some(format!("open-pocket/{VERSION}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_round_trip_and_aliases() {
        for status in Status::ALL {
            assert_eq!(Status::parse(status.as_str()), Some(status));
        }
        assert_eq!(Status::parse("Pendiente"), Some(Status::Unread));
        assert_eq!(Status::parse("leído"), Some(Status::Read));
        assert_eq!(Status::parse("nope"), None);
        assert_eq!(
            serde_json::to_string(&Status::Archived).unwrap(),
            "\"archived\""
        );
    }

    #[test]
    fn json_uses_camel_case_and_keeps_unknown_fields() {
        let article = Article::new("https://example.com/a", "Hola");
        let mut value = serde_json::to_value(&article).unwrap();
        assert!(value.get("schemaVersion").is_some());
        assert!(value.get("savedAt").is_some());
        assert!(value.get("contentFile").is_some());
        value["futureField"] = serde_json::json!({ "a": 1 });

        let parsed: Article = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.extra["futureField"]["a"], 1);
        assert_eq!(parsed.display_title(), "Hola");
    }

    #[test]
    fn minimal_json_is_accepted() {
        let json = serde_json::json!({
            "schemaVersion": 1,
            "id": "20261204T120000Z-abcdef",
            "url": "https://example.com/x",
            "savedAt": "2026-12-04T12:00:00Z",
            "updatedAt": "2026-12-04T12:00:00Z"
        });
        let article: Article = serde_json::from_value(json).unwrap();
        assert_eq!(article.status, Status::Unread);
        assert_eq!(article.content_file, "content.md");
        assert_eq!(article.display_title(), "https://example.com/x");
    }

    #[test]
    fn tags_are_normalized() {
        let mut article = Article::new("https://example.com", "t");
        article.set_tags(vec![
            " Rust ".into(),
            "#rust".into(),
            "".into(),
            "Lectura".into(),
            "lectura".into(),
        ]);
        assert_eq!(article.tags, vec!["rust", "lectura"]);
        assert!(article.has_tag("RUST"));
        article.add_tag("nuevo");
        assert_eq!(article.tags.len(), 3);
        article.remove_tag("RUST");
        assert_eq!(article.tags, vec!["lectura", "nuevo"]);
    }

    #[test]
    fn derived_fields_are_computed() {
        let mut article = Article::new("https://example.com", "t");
        let md = "# Título\n\nUn párrafo con **énfasis** y un [enlace](https://x.test).\n";
        article.recompute_derived(md);
        assert_eq!(article.word_count, Some(8));
        assert_eq!(article.reading_minutes, Some(1));
        assert!(article.excerpt.unwrap().contains("párrafo"));
    }

    #[test]
    fn folder_is_normalized_and_validated() {
        let mut article = Article::new("https://example.com", "t");
        article.set_folder(" Trabajo // Clientes ");
        assert_eq!(article.folder.as_deref(), Some("Trabajo/Clientes"));
        assert!(article.validate().is_ok());

        article.folder = Some("mal/../ruta".into());
        assert!(article.validate().is_err());
        article.set_folder("");
        assert!(article.folder.is_none());
    }

    #[test]
    fn validation_rejects_path_tricks() {
        let mut article = Article::new("https://example.com", "t");
        article.id = "../escape".into();
        assert!(article.validate().is_err());
        article.id = "ok-id".into();
        article.content_file = "../content.md".into();
        assert!(article.validate().is_err());
    }

    #[test]
    fn domain_strips_www() {
        let mut article = Article::new("https://www.example.com/a", "t");
        assert_eq!(article.domain(), "example.com");
        article.url = "not a url".into();
        assert_eq!(article.domain(), "");
    }
}
