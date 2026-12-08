//! File based library storage.
//!
//! Layout (documented in `docs/data-format.md`):
//!
//! ```text
//! <library>/
//!   library.json                     library metadata
//!   articles/<id>/article.json       metadata, camelCase, versioned
//!   articles/<id>/content.md         readable copy
//!   articles/<id>/original.html      optional untouched snapshot
//!   .dewdrop/                    local state (git ignored)
//! ```
//!
//! Files are the source of truth. Writes are atomic and `article.json` is
//! written last, so a crash can never produce metadata pointing at content that
//! does not exist.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, IoContext, Result};
use crate::fsutil;
use crate::ids;
use crate::model::{Article, LibraryMeta};
use crate::text;
use crate::{LIBRARY_SCHEMA_VERSION, VERSION};

/// Directory holding one subdirectory per article.
pub const ARTICLES_DIR: &str = "articles";
/// Library level metadata file.
pub const LIBRARY_FILE: &str = "library.json";
/// Collection tree.
pub const COLLECTIONS_FILE: &str = "collections.json";
/// Covers and favicons.
pub const ASSETS_DIR: &str = "assets";
/// Covers, one per bookmark (`<id>.<ext>`).
pub const COVERS_DIR: &str = "assets/covers";
/// Favicons, cached by host hash.
pub const FAVICONS_DIR: &str = "assets/favicons";
/// Article metadata file.
pub const META_FILE: &str = "article.json";
/// Readable Markdown copy.
pub const CONTENT_FILE: &str = "content.md";
/// Optional untouched HTML snapshot.
pub const ORIGINAL_HTML_FILE: &str = "original.html";
/// Local, disposable application state (never synchronized).
pub const ARTIFACTS_DIR: &str = ".dewdrop";
/// Folder used before the Dewdrop rename. It is migrated to [`ARTIFACTS_DIR`]
/// on open so caches, backups and the sync state are not lost.
pub const LEGACY_ARTIFACTS_DIR: &str = ".open-pocket";
/// Persistent, disposable search index inside `.dewdrop/`.
pub const INDEX_CACHE_FILE: &str = "index.redb";

/// A library rooted at a directory.
#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

/// Article metadata plus its readable copy.
#[derive(Debug, Clone)]
pub struct StoredArticle {
    pub meta: Article,
    pub content: String,
}

/// Result of walking `articles/`; malformed entries are reported, not fatal.
#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub articles: Vec<Article>,
    pub warnings: Vec<String>,
}

/// Tag with the number of articles carrying it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagCount {
    pub tag: String,
    pub count: usize,
}

/// Aggregated numbers shown in the sidebar.
#[derive(Debug, Clone, Default)]
pub struct LibraryStats {
    pub articles: usize,
    pub unread: usize,
    pub read: usize,
    pub archived: usize,
    pub favorites: usize,
    pub words: u64,
    pub tags: usize,
    pub trashed: usize,
    pub unsorted: usize,
    pub highlights: usize,
    pub collections: usize,
}

impl Library {
    /// Open an existing library, checking that the directory looks like one.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        let library = Library { root };
        if !library.looks_like_library() {
            return Err(Error::NotALibrary { path: library.root });
        }
        library.migrate_artifacts_dir();
        Ok(library)
    }

    /// Create the directory structure (idempotent) and return the library.
    pub fn create(root: impl Into<PathBuf>) -> Result<Self> {
        let library = Library { root: root.into() };
        library.migrate_artifacts_dir();
        fsutil::ensure_dir(&library.root)?;
        fsutil::ensure_dir(&library.articles_dir())?;
        fsutil::ensure_dir(&library.artifacts_dir())?;
        fsutil::ensure_dir(&library.covers_dir())?;
        fsutil::ensure_dir(&library.favicons_dir())?;
        if !library.meta_path().exists() {
            fsutil::write_json_pretty(&library.meta_path(), &LibraryMeta::default())?;
        }
        if !library.collections_path().exists() {
            crate::collections::CollectionTree::new().save(&library)?;
        }
        library.ensure_gitignore()?;
        Ok(library)
    }

    /// Open the library at `root`, creating it when it does not exist yet.
    pub fn open_or_create(root: impl Into<PathBuf>) -> Result<Self> {
        Library::create(root)
    }

    /// Root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Directory holding the article folders.
    #[must_use]
    pub fn articles_dir(&self) -> PathBuf {
        self.root.join(ARTICLES_DIR)
    }

    /// Directory for local, disposable artifacts.
    #[must_use]
    pub fn artifacts_dir(&self) -> PathBuf {
        self.root.join(ARTIFACTS_DIR)
    }

    /// Move local state from the pre-rename folder. Local artifacts are
    /// disposable, but the folder also holds backups and the sync state, so it
    /// is renamed instead of abandoned.
    fn migrate_artifacts_dir(&self) {
        let legacy = self.root.join(LEGACY_ARTIFACTS_DIR);
        let current = self.artifacts_dir();
        if legacy.is_dir() && !current.exists() {
            let _ = std::fs::rename(&legacy, &current);
        }
    }

    /// Persistent search index cache (redb).
    #[must_use]
    pub fn index_cache_path(&self) -> PathBuf {
        self.artifacts_dir().join(INDEX_CACHE_FILE)
    }

    /// Path of `library.json`.
    #[must_use]
    pub fn meta_path(&self) -> PathBuf {
        self.root.join(LIBRARY_FILE)
    }

    /// Path of `collections.json`.
    #[must_use]
    pub fn collections_path(&self) -> PathBuf {
        self.root.join(COLLECTIONS_FILE)
    }

    /// Root of the assets tree.
    #[must_use]
    pub fn assets_dir(&self) -> PathBuf {
        self.root.join(ASSETS_DIR)
    }

    /// Directory holding bookmark covers.
    #[must_use]
    pub fn covers_dir(&self) -> PathBuf {
        self.root.join(COVERS_DIR)
    }

    /// Directory holding cached favicons.
    #[must_use]
    pub fn favicons_dir(&self) -> PathBuf {
        self.root.join(FAVICONS_DIR)
    }

    /// Directory of one article, validating the identifier first.
    pub fn article_dir(&self, id: &str) -> Result<PathBuf> {
        ids::validate_id(id)?;
        Ok(self.articles_dir().join(id))
    }

    /// Metadata file of one article.
    pub fn article_meta_path(&self, id: &str) -> Result<PathBuf> {
        Ok(self.article_dir(id)?.join(META_FILE))
    }

    /// Readable copy of one article.
    pub fn article_content_path(&self, id: &str) -> Result<PathBuf> {
        Ok(self.article_dir(id)?.join(CONTENT_FILE))
    }

    fn looks_like_library(&self) -> bool {
        self.root.is_dir() && (self.articles_dir().is_dir() || self.meta_path().is_file())
    }

    /// Library metadata document.
    pub fn read_meta(&self) -> Result<LibraryMeta> {
        if self.meta_path().is_file() {
            fsutil::read_json(&self.meta_path())
        } else {
            Ok(LibraryMeta::default())
        }
    }

    /// Whether the article exists on disk.
    pub fn exists(&self, id: &str) -> bool {
        self.article_meta_path(id)
            .map(|p| p.is_file())
            .unwrap_or(false)
    }

    /// Persist metadata, readable copy and (optionally) the HTML snapshot.
    ///
    /// Derived fields (excerpt, word count, reading time, content hash) are
    /// recomputed from `markdown` before writing.
    pub fn save_article(
        &self,
        article: &mut Article,
        markdown: &str,
        original_html: Option<&str>,
    ) -> Result<()> {
        article.validate()?;
        let dir = self.article_dir(&article.id)?;
        fsutil::ensure_dir(&dir)?;

        let content = normalize_markdown(markdown);
        fsutil::write_atomic(&dir.join(CONTENT_FILE), content.as_bytes())?;

        match original_html {
            Some(html) if !html.trim().is_empty() => {
                fsutil::write_atomic(&dir.join(ORIGINAL_HTML_FILE), html.as_bytes())?;
                article.original_html_file = Some(ORIGINAL_HTML_FILE.to_string());
            }
            _ => {
                fsutil::remove_if_exists(&dir.join(ORIGINAL_HTML_FILE))?;
                article.original_html_file = None;
            }
        }

        article.content_file = CONTENT_FILE.to_string();
        article.content_hash = Some(content_hash(&content));
        article.recompute_derived(&content);
        article.touch();
        article.validate()?;
        fsutil::write_json_pretty(&dir.join(META_FILE), article)
    }

    /// Persist only `article.json` (tags, notes, status...).
    pub fn save_metadata(&self, article: &mut Article) -> Result<()> {
        article.validate()?;
        let dir = self.article_dir(&article.id)?;
        if !dir.is_dir() {
            return Err(Error::ArticleNotFound {
                id: article.id.clone(),
            });
        }
        article.touch();
        fsutil::write_json_pretty(&dir.join(META_FILE), article)
    }

    /// Load metadata plus readable copy.
    pub fn load(&self, id: &str) -> Result<StoredArticle> {
        let meta_path = self.article_meta_path(id)?;
        if !meta_path.is_file() {
            return Err(Error::ArticleNotFound { id: id.to_string() });
        }
        let meta: Article = fsutil::read_json(&meta_path)?;
        let content = self.read_content(id)?;
        Ok(StoredArticle { meta, content })
    }

    /// Load only the metadata.
    pub fn load_meta(&self, id: &str) -> Result<Article> {
        let path = self.article_meta_path(id)?;
        if !path.is_file() {
            return Err(Error::ArticleNotFound { id: id.to_string() });
        }
        fsutil::read_json(&path)
    }

    /// Read the Markdown copy (empty string when the file is missing).
    pub fn read_content(&self, id: &str) -> Result<String> {
        let path = self.article_content_path(id)?;
        if !path.is_file() {
            return Ok(String::new());
        }
        std::fs::read_to_string(&path).or_path(&path)
    }

    /// Read the HTML snapshot when it is stored.
    pub fn read_original_html(&self, id: &str) -> Result<Option<String>> {
        let path = self.article_dir(id)?.join(ORIGINAL_HTML_FILE);
        if !path.is_file() {
            return Ok(None);
        }
        Ok(Some(std::fs::read_to_string(&path).or_path(&path)?))
    }

    /// Delete an article directory.
    pub fn delete(&self, id: &str) -> Result<()> {
        let dir = self.article_dir(id)?;
        if !dir.is_dir() {
            return Err(Error::ArticleNotFound { id: id.to_string() });
        }
        fsutil::remove_dir_if_exists(&dir)
    }

    /// Walk the library, returning metadata sorted by `savedAt` (newest first).
    #[must_use]
    pub fn scan(&self) -> ScanResult {
        let mut result = ScanResult::default();
        let dir = self.articles_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return result;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let meta_path = path.join(META_FILE);
            match fsutil::read_json::<Article>(&meta_path) {
                Ok(article) => match article.validate() {
                    Ok(()) => result.articles.push(article),
                    Err(err) => result
                        .warnings
                        .push(format!("{name}: metadatos inválidos ({err})")),
                },
                Err(err) => result
                    .warnings
                    .push(format!("{name}: no se pudo leer article.json ({err})")),
            }
        }

        result
            .articles
            .sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then_with(|| b.id.cmp(&a.id)));
        result
    }

    /// Metadata of every article, newest first.
    pub fn list(&self) -> Vec<Article> {
        self.scan().articles
    }

    /// Every article with its readable copy, used to rebuild the index.
    pub fn read_all(&self) -> (Vec<StoredArticle>, Vec<String>) {
        let scan = self.scan();
        let mut stored = Vec::with_capacity(scan.articles.len());
        let mut warnings = scan.warnings;
        for meta in scan.articles {
            match self.read_content(&meta.id) {
                Ok(content) => stored.push(StoredArticle { meta, content }),
                Err(err) => warnings.push(format!("{}: {err}", meta.id)),
            }
        }
        (stored, warnings)
    }

    /// Tags in use with their counts, sorted by count then alphabetically.
    #[must_use]
    pub fn tags(&self) -> Vec<TagCount> {
        let mut counts: Vec<TagCount> = Vec::new();
        for article in self.list() {
            for tag in article.tags {
                match counts.iter_mut().find(|entry| entry.tag == tag) {
                    Some(entry) => entry.count += 1,
                    None => counts.push(TagCount { tag, count: 1 }),
                }
            }
        }
        counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
        counts
    }

    /// Aggregate counts for the sidebar.
    #[must_use]
    pub fn stats(&self) -> LibraryStats {
        let articles = self.list();
        let tree = crate::collections::CollectionTree::load(self).unwrap_or_default();
        let mut stats = LibraryStats {
            articles: articles.len(),
            collections: tree.len(),
            ..LibraryStats::default()
        };
        let mut tags = std::collections::BTreeSet::new();
        for article in &articles {
            match article.status {
                crate::model::Status::Unread => stats.unread += 1,
                crate::model::Status::Read => stats.read += 1,
                crate::model::Status::Archived => stats.archived += 1,
            }
            if article.favorite {
                stats.favorites += 1;
            }
            if article.is_trashed() {
                stats.trashed += 1;
            }
            let known_collection = article
                .collection_id
                .as_deref()
                .is_some_and(|id| tree.contains(id));
            if !article.is_trashed() && !known_collection {
                stats.unsorted += 1;
            }
            stats.highlights += article.highlight_count();
            stats.words += u64::from(article.word_count.unwrap_or(0));
            tags.extend(article.tags.iter().cloned());
        }
        stats.tags = tags.len();
        stats
    }

    /// Write the `.gitignore` that keeps local artifacts out of a synced repo.
    ///
    /// Article level exclusions are managed by [`crate::sync`].
    pub fn ensure_gitignore(&self) -> Result<()> {
        let path = self.root.join(".gitignore");
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        if existing.contains(ARTIFACTS_DIR) {
            return Ok(());
        }
        // Upgrade the entry written before the rename instead of discarding the
        // rest of the file (it may contain the sync block and user rules).
        if existing.contains(LEGACY_ARTIFACTS_DIR) {
            let upgraded = existing.replace(LEGACY_ARTIFACTS_DIR, ARTIFACTS_DIR);
            return fsutil::write_atomic(&path, upgraded);
        }
        let contents = format!(
            "# Managed by Dewdrop. Local artifacts are never synchronized.\n{ARTIFACTS_DIR}/\n"
        );
        fsutil::write_atomic(&path, contents)
    }

    /// Finder-friendly name of the library.
    #[must_use]
    pub fn display_name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// `library.json` contents for a brand new library.
    #[must_use]
    pub fn describe(&self) -> String {
        format!(
            "{} · esquema v{} · Dewdrop {}",
            self.display_name(),
            LIBRARY_SCHEMA_VERSION,
            VERSION
        )
    }
}

/// Ensure the Markdown copy ends with exactly one trailing newline.
#[must_use]
pub fn normalize_markdown(markdown: &str) -> String {
    let trimmed = markdown.trim_end();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}\n")
    }
}

/// SHA-256 hex digest of the readable copy.
#[must_use]
pub fn content_hash(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Build a reasonable title when extraction could not find one.
#[must_use]
pub fn fallback_title(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .map(|parsed| {
            parsed
                .path_segments()
                .and_then(|mut segments| segments.next_back())
                .filter(|segment| !segment.is_empty())
                .map_or_else(
                    || parsed.host_str().unwrap_or(url).to_string(),
                    |segment| segment.replace(['-', '_'], " "),
                )
        })
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| url.to_string())
}

/// Short plain-text preview of a Markdown body.
#[must_use]
pub fn preview(markdown: &str, max_chars: usize) -> String {
    text::excerpt(&text::markdown_to_plain(markdown), max_chars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn temp_library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        (dir, library)
    }

    #[test]
    fn create_is_idempotent_and_writes_metadata() {
        let (_tmp, library) = temp_library();
        assert!(library.meta_path().is_file());
        assert!(library.articles_dir().is_dir());
        assert!(library.root().join(".gitignore").is_file());
        let again = Library::create(library.root().to_path_buf()).unwrap();
        assert_eq!(again.root(), library.root());
        let meta = library.read_meta().unwrap();
        assert_eq!(meta.schema_version, LIBRARY_SCHEMA_VERSION);
        assert!(meta.generator.unwrap().starts_with("dewdrop/"));
    }

    #[test]
    fn open_rejects_plain_directories() {
        let dir = tempfile::tempdir().unwrap();
        let err = Library::open(dir.path()).unwrap_err();
        assert_eq!(err.code(), "not_a_library");
        assert_eq!(
            Library::open_or_create(dir.path()).unwrap().root(),
            dir.path()
        );
    }

    #[test]
    fn save_load_update_delete_round_trip() {
        let (_tmp, library) = temp_library();
        let mut article = Article::new("https://example.com/hola", "Título");
        let id = article.id.clone();
        library
            .save_article(&mut article, "# Título\n\nCuerpo.", Some("<html></html>"))
            .unwrap();

        assert_eq!(
            article.original_html_file.as_deref(),
            Some(ORIGINAL_HTML_FILE)
        );
        assert_eq!(article.word_count, Some(2));
        assert!(library.exists(&id));

        let stored = library.load(&id).unwrap();
        assert_eq!(stored.content, "# Título\n\nCuerpo.\n");
        assert_eq!(stored.meta.title, "Título"); // title is metadata, not derived
        assert!(library.read_original_html(&id).unwrap().is_some());

        let mut meta = stored.meta.clone();
        meta.status = crate::model::Status::Read;
        meta.set_tags(vec!["Rust".into()]);
        meta.notes = "mis notas".into();
        let before = meta.updated_at.clone();
        library.save_metadata(&mut meta).unwrap();

        let reloaded = library.load(&id).unwrap();
        assert_eq!(reloaded.meta.status, crate::model::Status::Read);
        assert_eq!(reloaded.meta.tags, vec!["rust"]);
        assert_eq!(reloaded.content, stored.content, "content must not change");
        assert!(reloaded.meta.updated_at >= before);

        library.delete(&id).unwrap();
        assert!(!library.exists(&id));
        assert_eq!(library.load(&id).unwrap_err().code(), "not_found");
        assert_eq!(library.delete(&id).unwrap_err().code(), "not_found");
    }

    #[test]
    fn saving_without_html_removes_previous_snapshot() {
        let (_tmp, library) = temp_library();
        let mut article = Article::new("https://example.com/a", "A");
        library
            .save_article(&mut article, "cuerpo", Some("<html>a</html>"))
            .unwrap();
        library.save_article(&mut article, "cuerpo", None).unwrap();
        assert!(article.original_html_file.is_none());
        assert!(library.read_original_html(&article.id).unwrap().is_none());
    }

    #[test]
    fn scan_sorts_newest_first_and_reports_broken_entries() {
        let (_tmp, library) = temp_library();
        let mut old = Article::new("https://example.com/old", "Old");
        old.saved_at = "2020-01-01T00:00:00Z".into();
        let mut new = Article::new("https://example.com/new", "New");
        new.saved_at = "2026-01-01T00:00:00Z".into();
        library.save_article(&mut old, "a", None).unwrap();
        library.save_article(&mut new, "b", None).unwrap();

        let broken = library.articles_dir().join("broken-id");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join(META_FILE), "{not json").unwrap();

        let scan = library.scan();
        assert_eq!(scan.articles.len(), 2);
        assert_eq!(scan.articles[0].title, "New");
        assert_eq!(scan.warnings.len(), 1);
        assert!(scan.warnings[0].contains("broken-id"));
    }

    #[test]
    fn tags_and_stats_are_aggregated() {
        let (_tmp, library) = temp_library();
        let mut a = Article::new("https://example.com/a", "A");
        a.set_tags(vec!["rust".into(), "lectura".into()]);
        a.word_count = Some(200);
        a.favorite = true;
        let mut b = Article::new("https://example.com/b", "B");
        b.set_tags(vec!["rust".into()]);
        b.status = crate::model::Status::Archived;
        library.save_article(&mut a, "texto", None).unwrap();
        library.save_article(&mut b, "texto", None).unwrap();

        let tags = library.tags();
        assert_eq!(
            tags[0],
            TagCount {
                tag: "rust".into(),
                count: 2
            }
        );
        assert_eq!(
            tags[1],
            TagCount {
                tag: "lectura".into(),
                count: 1
            }
        );

        let stats = library.stats();
        assert_eq!(stats.articles, 2);
        assert_eq!(stats.unread, 1);
        assert_eq!(stats.archived, 1);
        assert_eq!(stats.favorites, 1);
        assert_eq!(stats.tags, 2);
    }

    #[test]
    fn rejects_unsafe_ids() {
        let (_tmp, library) = temp_library();
        let mut article = Article::new("https://example.com", "x");
        article.id = "../escape".into();
        assert!(matches!(
            library.save_article(&mut article, "x", None),
            Err(Error::InvalidId { .. })
        ));
        assert!(library.article_dir("a/b").is_err());
    }

    #[test]
    fn content_hash_is_stable_and_sensitive() {
        assert_eq!(content_hash("hola"), content_hash("hola"));
        assert_ne!(content_hash("hola"), content_hash("hola "));
        assert_eq!(content_hash("hola").len(), 64);
    }

    #[test]
    fn normalize_markdown_trims_and_terminates() {
        assert_eq!(normalize_markdown("  hola\n\n"), "  hola\n");
        assert_eq!(normalize_markdown(""), "");
        assert_eq!(normalize_markdown("a\r\n"), "a\n");
    }

    #[test]
    fn fallback_titles_are_humanized() {
        assert_eq!(
            fallback_title("https://example.com/mi-articulo"),
            "mi articulo"
        );
        assert_eq!(fallback_title("https://example.com/"), "example.com");
        assert_eq!(fallback_title("no-url"), "no-url");
    }

    #[test]
    fn read_all_collects_content() {
        let (_tmp, library) = temp_library();
        let mut article = Article::new("https://example.com/a", "A");
        library
            .save_article(&mut article, "cuerpo uno", None)
            .unwrap();
        let (stored, warnings) = library.read_all();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].content, "cuerpo uno\n");
        assert!(warnings.is_empty());
    }
}
