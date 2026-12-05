//! Application service: the operations shared by the desktop app, the local API
//! and the CLI.
//!
//! Everything here is synchronous on purpose. The GUI and the HTTP server run
//! these calls on worker threads, so cancellation, progress reporting and error
//! handling stay in the caller's hands.

use std::path::Path;

use crate::ai::{self, AiApplyReport, AiClient, AiModel, AiPlan, AiRequest};
use crate::browser_bookmarks::{self, Profile};
use crate::config::AppConfig;
use crate::error::{Error, Result};
use crate::extract::{Fetcher, HttpFetcher, extract_from_html};
use crate::import_export::{self, ExportSummary, ImportSummary};
use crate::index::{IndexStats, SearchHit, SearchIndex, SearchQuery};
use crate::library::{Library, LibraryStats, StoredArticle, TagCount, fallback_title};
use crate::model::{Article, Status};
use crate::sync::{GitSync, SyncOutcome, SyncStatus};
use crate::text;

/// Request to save one page.
#[derive(Debug, Clone, Default)]
pub struct SaveRequest {
    /// URL to save. A bare host gets `https://` prepended.
    pub url: String,
    /// Title override (the browser extension sends the tab title).
    pub title: Option<String>,
    /// HTML the caller already had (the extension, or a test fixture). When
    /// present no network request is made.
    pub html: Option<String>,
    /// Text selected by the user, used when the page cannot be extracted.
    pub selection: Option<String>,
    pub tags: Vec<String>,
    pub notes: String,
    pub favorite: bool,
}

impl SaveRequest {
    /// Request for a plain URL.
    #[must_use]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Self::default()
        }
    }
}

/// A host with its bookmark count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainCount {
    pub domain: String,
    pub count: usize,
}

/// A folder path with its bookmark count (subtree included).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderCount {
    pub path: String,
    pub count: usize,
}

/// What happened when a page was saved.
#[derive(Debug, Clone)]
pub struct SaveOutcome {
    pub article: Article,
    pub content: String,
    /// Why extraction failed, when it did. The link is still saved.
    pub extraction_error: Option<String>,
    /// `true` when the scored candidate was not trustworthy and `<body>` was used.
    pub used_fallback: bool,
    /// `true` when the URL was already in the library and was updated instead of
    /// duplicated.
    pub already_existed: bool,
}

/// Metadata changes applied to an existing article.
#[derive(Debug, Clone, Default)]
pub struct ArticlePatch {
    pub title: Option<String>,
    pub status: Option<Status>,
    pub favorite: Option<bool>,
    pub tags: Option<Vec<String>>,
    pub notes: Option<String>,
    pub sync_excluded: Option<bool>,
    /// Folder path. `Some("")` clears it; `None` leaves it unchanged.
    pub folder: Option<String>,
}

impl ArticlePatch {
    /// Patch that only changes the reading status.
    #[must_use]
    pub fn status(status: Status) -> Self {
        Self {
            status: Some(status),
            ..Self::default()
        }
    }
}

/// Facade over the library, the search index and the configuration.
pub struct Service {
    library: Library,
    index: SearchIndex,
    settings: AppConfig,
    fetcher: Box<dyn Fetcher>,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service")
            .field("library", &self.library.root())
            .field("indexed", &self.index.len())
            .finish_non_exhaustive()
    }
}

impl Service {
    /// Open (or create) the library described by `settings` and build the index.
    pub fn open(settings: AppConfig) -> Result<Self> {
        let fetcher: Box<dyn Fetcher> =
            match HttpFetcher::new(&settings.network.user_agent, settings.network.timeout_secs) {
                Ok(fetcher) => Box::new(fetcher),
                Err(err) => Box::new(UnavailableFetcher::new(err.to_string())),
            };
        Self::open_with_fetcher(settings, fetcher)
    }

    /// Open with an injected fetcher (tests, offline fixtures).
    pub fn open_with_fetcher(settings: AppConfig, fetcher: Box<dyn Fetcher>) -> Result<Self> {
        let library = Library::open_or_create(settings.library_path())?;
        let mut index = SearchIndex::new();
        index.rebuild(&library)?;
        Ok(Self {
            library,
            index,
            settings,
            fetcher,
        })
    }

    /// The library handle.
    #[must_use]
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Current configuration.
    #[must_use]
    pub fn settings(&self) -> &AppConfig {
        &self.settings
    }

    /// Mutable configuration. Call [`Service::persist_settings`] to write it.
    pub fn settings_mut(&mut self) -> &mut AppConfig {
        &mut self.settings
    }

    /// Replace the whole configuration (used by the settings screen).
    pub fn replace_settings(&mut self, settings: AppConfig) {
        self.settings = settings;
    }

    /// Search index handle.
    #[must_use]
    pub fn index(&self) -> &SearchIndex {
        &self.index
    }

    /// Persist the configuration to `path`.
    pub fn persist_settings(&self, path: &std::path::Path) -> Result<()> {
        self.settings.validate()?;
        self.settings.save_to(path)
    }

    /// Rebuild the index when the files changed outside the app (Git pull,
    /// manual edit, import). Returns `true` when a rebuild happened.
    pub fn refresh(&mut self) -> Result<bool> {
        self.index.ensure_fresh(&self.library)
    }

    /// Force a full rebuild of the search index.
    pub fn reindex(&mut self) -> Result<usize> {
        self.index.rebuild(&self.library)
    }

    /// Save a page: fetch (when needed), extract, write the article and index it.
    pub fn save(&mut self, request: SaveRequest) -> Result<SaveOutcome> {
        let url = normalize_url(&request.url)?;
        let mut fetched_html: Option<String> = None;
        let mut extraction_error: Option<String> = None;

        let mut extraction = None;
        if let Some(html) = request
            .html
            .as_deref()
            .filter(|html| !html.trim().is_empty())
        {
            fetched_html = Some(html.to_string());
            extraction = Some(extract_from_html(html, &url));
        } else if request.selection.is_none()
            && !self.settings.network.offline
            && self.settings.network.fetch_content
        {
            match self.fetcher.fetch(&url) {
                Ok(page) => match page.ensure_html() {
                    Ok(()) => {
                        fetched_html = Some(page.html.clone());
                        extraction = Some(extract_from_html(&page.html, &page.url));
                    }
                    Err(err) => extraction_error = Some(err.to_string()),
                },
                Err(err) => extraction_error = Some(err.to_string()),
            }
        } else if self.settings.network.offline && self.settings.network.fetch_content {
            extraction_error = Some("modo sin conexión activo".to_string());
        }

        let mut article = Article::new(url.clone(), String::new());
        let mut content = String::new();
        let mut used_fallback = false;

        if let Some(extraction) = &extraction {
            used_fallback = extraction.used_fallback;
            content = extraction.markdown.clone();
            let extracted_title = extraction.title();
            if !extracted_title.is_empty() {
                article.title = extracted_title;
            }
            article.author = extraction.meta.author.clone();
            article.site_name = extraction.meta.site_name.clone();
            article.published_at = extraction.meta.published_at.clone();
            article.lang = extraction.meta.lang.clone();
        }

        if let Some(selection) = request.selection.as_deref().map(str::trim)
            && !selection.is_empty()
            && content.trim().is_empty()
        {
            content = format!("{}\n", selection.replace('\n', "  \n"));
        }

        if let Some(title) = request
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            article.title = title.to_string();
        }
        if article.title.trim().is_empty() {
            article.title = first_heading(&content).unwrap_or_else(|| fallback_title(&url));
        }

        let mut already_existed = false;
        if let Some(existing) = self.find_by_url(&url) {
            already_existed = true;
            article = existing;
            article.saved_at = crate::time::now_rfc3339();
        }

        article.set_tags(
            article
                .tags
                .iter()
                .cloned()
                .chain(request.tags.iter().cloned())
                .collect::<Vec<_>>(),
        );
        if !request.notes.trim().is_empty() {
            article.notes = request.notes;
        }
        article.favorite = article.favorite || request.favorite;

        let snapshot = if self.settings.storage.keep_original_html {
            fetched_html.as_deref()
        } else {
            None
        };

        self.library
            .save_article(&mut article, &content, snapshot)?;
        self.index.upsert(&article, &content);

        Ok(SaveOutcome {
            article,
            content,
            extraction_error,
            used_fallback,
            already_existed,
        })
    }

    /// Load one article with its readable copy.
    pub fn get(&self, id: &str) -> Result<StoredArticle> {
        self.library.load(id)
    }

    /// Apply metadata changes and refresh the index entry.
    pub fn update(&mut self, id: &str, patch: ArticlePatch) -> Result<Article> {
        let stored = self.library.load(id)?;
        let mut article = stored.meta;

        if let Some(title) = patch.title {
            article.title = title.trim().to_string();
        }
        if let Some(status) = patch.status {
            article.status = status;
        }
        if let Some(favorite) = patch.favorite {
            article.favorite = favorite;
        }
        if let Some(tags) = patch.tags {
            article.set_tags(tags);
        }
        if let Some(notes) = patch.notes {
            article.notes = notes;
        }
        if let Some(excluded) = patch.sync_excluded {
            article.sync_excluded = excluded;
        }
        if let Some(folder) = patch.folder {
            article.set_folder(&folder);
        }

        self.library.save_metadata(&mut article)?;
        self.index.upsert(&article, &stored.content);
        Ok(article)
    }

    /// Mark an article as read (or change its status back).
    pub fn set_status(&mut self, id: &str, status: Status) -> Result<Article> {
        self.update(id, ArticlePatch::status(status))
    }

    /// Toggle the favorite flag.
    pub fn toggle_favorite(&mut self, id: &str) -> Result<Article> {
        let article = self.library.load_meta(id)?;
        self.update(
            id,
            ArticlePatch {
                favorite: Some(!article.favorite),
                ..ArticlePatch::default()
            },
        )
    }

    /// Delete an article and drop it from the index.
    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.library.delete(id)?;
        self.index.remove(id);
        Ok(())
    }

    /// Search the in-memory index.
    #[must_use]
    pub fn search(&self, query: &SearchQuery) -> Vec<SearchHit> {
        self.index.search(query)
    }

    /// Every article, newest first.
    #[must_use]
    pub fn list(&self) -> Vec<Article> {
        self.library.list()
    }

    /// Library counters.
    #[must_use]
    pub fn library_stats(&self) -> LibraryStats {
        self.library.stats()
    }

    /// Index counters.
    #[must_use]
    pub fn index_stats(&self) -> IndexStats {
        self.index.stats()
    }

    /// Tags in use with their counts.
    #[must_use]
    pub fn tags(&self) -> Vec<TagCount> {
        self.library.tags()
    }

    /// Folders in use, with the number of bookmarks in each one (descendants
    /// included, so a parent folder shows the whole subtree).
    #[must_use]
    pub fn folders(&self) -> Vec<FolderCount> {
        let mut paths: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for article in self.library.list() {
            let Some(folder) = article.folder else {
                continue;
            };
            let mut prefix = String::new();
            for part in folder.split('/') {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part);
                *paths.entry(prefix.clone()).or_insert(0) += 1;
            }
        }
        let mut folders: Vec<FolderCount> = paths
            .into_iter()
            .map(|(path, count)| FolderCount { path, count })
            .collect();
        folders.sort_by(|a, b| a.path.cmp(&b.path));
        folders
    }

    /// Bookmarks without a folder.
    #[must_use]
    pub fn unfiled_count(&self) -> usize {
        self.library
            .list()
            .iter()
            .filter(|article| article.folder.is_none())
            .count()
    }

    /// Hosts with more than one bookmark, most frequent first.
    #[must_use]
    pub fn domains(&self, limit: usize) -> Vec<DomainCount> {
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for article in self.library.list() {
            let domain = article.domain();
            if !domain.is_empty() {
                *counts.entry(domain).or_insert(0) += 1;
            }
        }
        let mut domains: Vec<DomainCount> = counts
            .into_iter()
            .map(|(domain, count)| DomainCount { domain, count })
            .collect();
        domains.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.domain.cmp(&b.domain)));
        domains.truncate(limit);
        domains
    }

    /// Number of different hosts in the library.
    #[must_use]
    pub fn domain_count(&self) -> usize {
        let mut hosts = std::collections::BTreeSet::new();
        for article in self.library.list() {
            let domain = article.domain();
            if !domain.is_empty() {
                hosts.insert(domain);
            }
        }
        hosts.len()
    }

    /// Bookmarks without a folder whose first tag can become one.
    #[must_use]
    pub fn tag_folder_candidates(&self) -> Vec<(String, String)> {
        self.library
            .list()
            .into_iter()
            .filter(|article| article.folder.is_none())
            .filter_map(|article| {
                let tag = article.tags.first()?;
                let folder = crate::text::normalize_folder(tag)?;
                Some((article.id, folder))
            })
            .collect()
    }

    /// Turn the first tag of every unfiled bookmark into its folder.
    /// Returns how many bookmarks were moved.
    pub fn folder_from_tags(&mut self) -> Result<usize> {
        let candidates = self.tag_folder_candidates();
        let mut moved = 0usize;
        for (id, folder) in candidates {
            let patch = ArticlePatch {
                folder: Some(folder),
                ..ArticlePatch::default()
            };
            if self.update(&id, patch).is_ok() {
                moved += 1;
            }
        }
        Ok(moved)
    }

    /// Deterministic organisation proposal (no AI required).
    #[must_use]
    pub fn organize_plan(&self) -> crate::organize::OrganizePlan {
        crate::organize::plan(&self.library)
    }

    /// Apply the deterministic plan, optionally deleting exact duplicates.
    pub fn organize_apply(
        &mut self,
        delete_duplicates: bool,
    ) -> Result<crate::organize::OrganizeApplied> {
        let plan = crate::organize::plan(&self.library);
        let applied = crate::organize::apply(&self.library, &plan, delete_duplicates)?;
        self.refresh()?;
        Ok(applied)
    }

    /// Duplicate and repeated-site report.
    #[must_use]
    pub fn duplicate_report(&self, max_domains: usize) -> ai::DuplicateReport {
        ai::duplicate_report(&self.library, max_domains)
    }

    /// Delete several bookmarks; returns how many were removed.
    pub fn delete_many(&mut self, ids: &[String]) -> Result<usize> {
        let mut removed = 0usize;
        for id in ids {
            if self.delete(id).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Current AI settings.
    #[must_use]
    pub fn ai_settings(&self) -> &crate::ai::AiSettings {
        &self.settings.ai
    }

    /// Models offered by the configured AI service.
    pub fn ai_models(&self) -> Result<Vec<AiModel>> {
        AiClient::new(self.settings.ai.clone())?.list_models()
    }

    /// Ask the assistant to organise the library. Nothing is written yet.
    pub fn ai_organize(&self, limit: usize, only_unorganised: bool) -> Result<AiPlan> {
        let request = AiRequest::from_library(&self.library, limit, only_unorganised);
        AiClient::new(self.settings.ai.clone())?.organize(&request.bookmarks)
    }

    /// Apply a reviewed plan and refresh the index.
    pub fn ai_apply(&mut self, plan: &AiPlan) -> Result<AiApplyReport> {
        let report = ai::apply_plan(&self.library, plan)?;
        self.refresh()?;
        Ok(report)
    }

    /// Find an existing article with the same URL.
    #[must_use]
    pub fn find_by_url(&self, url: &str) -> Option<Article> {
        let key = url_key(url)?;
        self.library
            .list()
            .into_iter()
            .find(|article| url_key(&article.url).as_deref() == Some(key.as_str()))
    }

    /// Preview text used by the list when an article has no excerpt yet.
    #[must_use]
    pub fn preview(&self, id: &str) -> String {
        self.library
            .read_content(id)
            .map(|content| crate::library::preview(&content, 200))
            .unwrap_or_default()
    }

    /// Current Git synchronization status (never touches the network).
    #[must_use]
    pub fn sync_status(&self) -> SyncStatus {
        GitSync::new(&self.library, &self.settings.sync).status()
    }

    /// Run a synchronization. The index is refreshed when something moved.
    pub fn sync_now(&mut self) -> Result<SyncOutcome> {
        let mut git = GitSync::new(&self.library, &self.settings.sync);
        let outcome = git.sync()?;
        if outcome.committed || outcome.pulled {
            self.refresh()?;
        }
        Ok(outcome)
    }

    /// Export a single-file JSON backup.
    pub fn export_json(&self, path: &Path, include_html: bool) -> Result<ExportSummary> {
        import_export::export_json(&self.library, path, include_html)
    }

    /// Export a portable copy of the library folder.
    pub fn export_directory(&self, path: &Path, include_html: bool) -> Result<ExportSummary> {
        import_export::export_directory(&self.library, path, include_html)
    }

    /// Export the library as Netscape bookmarks.
    pub fn export_bookmarks(&self, path: &Path) -> Result<ExportSummary> {
        import_export::export_bookmarks_html(&self.library, path)
    }

    /// Import a JSON bundle.
    pub fn import_json(&mut self, path: &Path, overwrite: bool) -> Result<ImportSummary> {
        let summary = import_export::import_json(&self.library, path, overwrite)?;
        self.refresh()?;
        Ok(summary)
    }

    /// Import a directory produced by [`Service::export_directory`].
    pub fn import_directory(&mut self, path: &Path, overwrite: bool) -> Result<ImportSummary> {
        let summary = import_export::import_directory(&self.library, path, overwrite)?;
        self.refresh()?;
        Ok(summary)
    }

    /// Import a Netscape bookmarks file.
    pub fn import_bookmarks(&mut self, path: &Path) -> Result<ImportSummary> {
        let summary = import_export::import_bookmarks_html(&self.library, path)?;
        self.refresh()?;
        Ok(summary)
    }

    /// Browser profiles with bookmarks that Open Pocket can read.
    #[must_use]
    pub fn browser_profiles(&self) -> Vec<Profile> {
        browser_bookmarks::detect_profiles()
    }

    /// Import the bookmarks of one Chromium-based browser profile.
    pub fn import_browser(&mut self, path: &Path) -> Result<ImportSummary> {
        let summary = browser_bookmarks::import_file(&self.library, path)?;
        self.refresh()?;
        Ok(summary)
    }
}

/// Fetcher used when the HTTP client could not be built.
struct UnavailableFetcher {
    reason: String,
}

impl UnavailableFetcher {
    fn new(reason: String) -> Self {
        Self { reason }
    }
}

impl Fetcher for UnavailableFetcher {
    fn fetch(&self, _url: &str) -> Result<crate::extract::FetchedPage> {
        Err(Error::Network(format!(
            "cliente HTTP no disponible: {}",
            self.reason
        )))
    }
}

/// Validate and canonicalize a URL typed by the user or sent by the extension.
pub fn normalize_url(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidUrl {
            input: input.to_string(),
            reason: "la URL está vacía".into(),
        });
    }
    if trimmed.len() > 4096 {
        return Err(Error::InvalidUrl {
            input: "…".into(),
            reason: "la URL es demasiado larga".into(),
        });
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = url::Url::parse(&candidate).map_err(|err| Error::InvalidUrl {
        input: trimmed.to_string(),
        reason: err.to_string(),
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Error::InvalidUrl {
            input: trimmed.to_string(),
            reason: "sólo se admiten http y https".into(),
        });
    }
    if parsed.host_str().is_none() {
        return Err(Error::InvalidUrl {
            input: trimmed.to_string(),
            reason: "falta el dominio".into(),
        });
    }
    Ok(parsed.to_string())
}

/// Comparison key for URLs: ignores fragment, default ports, `www.`, trailing
/// slashes and case in the host, so the same page is not saved twice.
#[must_use]
pub fn url_key(input: &str) -> Option<String> {
    let parsed = url::Url::parse(input).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host = host.trim_start_matches("www.").to_string();
    let path = parsed.path().trim_end_matches('/');
    let mut key = format!("{}://{host}{path}", parsed.scheme());
    if let Some(query) = parsed.query() {
        key.push('?');
        key.push_str(query);
    }
    Some(key)
}

/// True when the string looks like something that can be saved as a page.
#[must_use]
pub fn looks_like_url(input: &str) -> bool {
    let input = input.trim();
    if input.is_empty() || input.contains(char::is_whitespace) {
        return false;
    }
    input.contains('.') || input.starts_with("localhost")
}

fn first_heading(markdown: &str) -> Option<String> {
    markdown.lines().find_map(|line| {
        line.strip_prefix("# ")
            .map(|heading| heading.trim().to_string())
            .filter(|heading| !heading.is_empty())
    })
}

/// Normalize a free-form tag list typed in the UI (`"rust, lectura  lenta"`).
#[must_use]
pub fn parse_tag_input(input: &str) -> Vec<String> {
    text::normalize_tags(
        input
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::FetchedPage;
    use std::collections::HashMap;

    struct StubFetcher {
        pages: HashMap<String, FetchedPage>,
    }

    impl Fetcher for StubFetcher {
        fn fetch(&self, url: &str) -> Result<FetchedPage> {
            self.pages
                .get(url)
                .cloned()
                .ok_or_else(|| Error::Network("sin ruta en el stub".into()))
        }
    }

    fn settings(dir: &std::path::Path) -> AppConfig {
        AppConfig {
            library_dir: dir.join("library"),
            network: crate::config::NetworkConfig {
                fetch_content: true,
                ..crate::config::NetworkConfig::default()
            },
            ..AppConfig::default()
        }
    }

    fn service_with_page(url: &str, html: &str) -> (tempfile::TempDir, Service) {
        let dir = tempfile::tempdir().unwrap();
        let mut pages = HashMap::new();
        pages.insert(
            url.to_string(),
            FetchedPage {
                url: url.to_string(),
                html: html.to_string(),
                status: 200,
                content_type: Some("text/html; charset=utf-8".into()),
            },
        );
        let service =
            Service::open_with_fetcher(settings(dir.path()), Box::new(StubFetcher { pages }))
                .unwrap();
        (dir, service)
    }

    const PAGE: &str = r#"<html lang="es"><head>
        <title>Artículo de prueba</title>
        <meta name="author" content="Ada">
        <meta property="og:site_name" content="Ejemplo">
        </head><body><article><h1>Artículo de prueba</h1>
        <p>Contenido suficientemente largo para la heurística. </p>
        <p>Segundo párrafo con más texto y detalle para pasar el umbral.</p>
        </article></body></html>"#;

    #[test]
    fn saves_fetched_article_with_metadata() {
        let (_dir, mut service) = service_with_page("https://example.com/hola", PAGE);
        let outcome = service
            .save(SaveRequest::new("https://example.com/hola"))
            .unwrap();
        assert_eq!(outcome.article.title, "Artículo de prueba");
        assert_eq!(outcome.article.author.as_deref(), Some("Ada"));
        assert_eq!(outcome.article.site_name.as_deref(), Some("Ejemplo"));
        assert!(outcome.content.contains("Contenido suficientemente largo"));
        assert!(outcome.extraction_error.is_none());
        assert!(!outcome.already_existed);

        let stored = service.get(&outcome.article.id).unwrap();
        assert_eq!(stored.content, outcome.content);
        assert_eq!(stored.meta.word_count, outcome.article.word_count);
    }

    #[test]
    fn saving_the_same_url_updates_instead_of_duplicating() {
        let (_dir, mut service) = service_with_page("https://example.com/hola", PAGE);
        let first = service
            .save(SaveRequest::new("https://example.com/hola"))
            .unwrap();
        let second = service
            .save(SaveRequest {
                tags: vec!["Rust".into()],
                ..SaveRequest::new("https://example.com/hola")
            })
            .unwrap();
        assert!(second.already_existed);
        assert_eq!(first.article.id, second.article.id);
        assert_eq!(second.article.tags, vec!["rust"]);
        assert_eq!(service.list().len(), 1);
    }

    #[test]
    fn extraction_failure_still_saves_the_link() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open_with_fetcher(
            settings(dir.path()),
            Box::new(StubFetcher {
                pages: HashMap::new(),
            }),
        );
        let mut service = service.unwrap();
        let outcome = service
            .save(SaveRequest::new("https://example.com/caida"))
            .unwrap();
        assert!(outcome.extraction_error.is_some());
        assert_eq!(outcome.article.title, "caida");
        assert!(outcome.content.is_empty());
        assert_eq!(service.list().len(), 1);
    }

    #[test]
    fn html_from_the_extension_skips_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let mut service = Service::open_with_fetcher(
            settings(dir.path()),
            Box::new(StubFetcher {
                pages: HashMap::new(),
            }),
        )
        .unwrap();
        let outcome = service
            .save(SaveRequest {
                url: "https://example.com/desde-extension".into(),
                title: Some("Título de la pestaña".into()),
                html: Some(PAGE.to_string()),
                tags: vec!["lectura".into()],
                ..SaveRequest::default()
            })
            .unwrap();
        assert!(outcome.extraction_error.is_none());
        assert!(outcome.content.contains("Segundo párrafo"));
        assert_eq!(outcome.article.tags, vec!["lectura"]);
    }

    #[test]
    fn selection_is_stored_when_extraction_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let mut service = Service::open_with_fetcher(
            settings(dir.path()),
            Box::new(StubFetcher {
                pages: HashMap::new(),
            }),
        )
        .unwrap();
        let outcome = service
            .save(SaveRequest {
                url: "https://example.com/seleccion".into(),
                selection: Some("Un fragmento elegido a mano".into()),
                ..SaveRequest::default()
            })
            .unwrap();
        assert!(outcome.content.contains("Un fragmento elegido"));
    }

    #[test]
    fn offline_mode_does_not_attempt_network() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = settings(dir.path());
        settings.network.offline = true;
        let mut service = Service::open_with_fetcher(
            settings,
            Box::new(StubFetcher {
                pages: HashMap::new(),
            }),
        )
        .unwrap();
        let outcome = service
            .save(SaveRequest::new("https://example.com/x"))
            .unwrap();
        assert!(outcome.extraction_error.is_some());
    }

    #[test]
    fn moving_a_bookmark_between_folders_persists() {
        let (_dir, mut service) = service_with_page("https://example.com/mover", PAGE);
        let saved = service
            .save(SaveRequest::new("https://example.com/mover"))
            .unwrap();
        let id = saved.article.id.clone();

        let moved = service
            .update(
                &id,
                ArticlePatch {
                    folder: Some("Trabajo/Clientes".into()),
                    ..ArticlePatch::default()
                },
            )
            .unwrap();
        assert_eq!(moved.folder.as_deref(), Some("Trabajo/Clientes"));
        assert_eq!(service.folders().len(), 2);
        assert_eq!(service.unfiled_count(), 0);

        let cleared = service
            .update(
                &id,
                ArticlePatch {
                    folder: Some(String::new()),
                    ..ArticlePatch::default()
                },
            )
            .unwrap();
        assert!(cleared.folder.is_none());
        assert_eq!(service.unfiled_count(), 1);
        assert!(service.folders().is_empty());
    }

    #[test]
    fn updates_patch_metadata_and_index() {
        let (_dir, mut service) = service_with_page("https://example.com/hola", PAGE);
        let saved = service
            .save(SaveRequest::new("https://example.com/hola"))
            .unwrap();

        let updated = service
            .update(
                &saved.article.id,
                ArticlePatch {
                    status: Some(Status::Read),
                    tags: Some(vec!["rust".into(), "lectura".into()]),
                    notes: Some("mis notas".into()),
                    ..ArticlePatch::default()
                },
            )
            .unwrap();
        assert_eq!(updated.status, Status::Read);
        assert_eq!(updated.tags, vec!["rust", "lectura"]);
        assert_eq!(updated.notes, "mis notas");

        let hits = service.search(&SearchQuery::text("notas"));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, saved.article.id);

        service.delete(&saved.article.id).unwrap();
        assert!(service.search(&SearchQuery::text("notas")).is_empty());
        assert_eq!(service.list().len(), 0);
    }

    #[test]
    fn folders_can_be_created_from_tags() {
        let (_dir, mut service) = service_with_page("https://example.com/a", PAGE);
        let first = service
            .save(SaveRequest::new("https://example.com/a"))
            .unwrap();
        service
            .update(
                &first.article.id,
                ArticlePatch {
                    tags: Some(vec!["rust".into(), "lectura".into()]),
                    ..ArticlePatch::default()
                },
            )
            .unwrap();

        assert_eq!(service.tag_folder_candidates().len(), 1);
        let moved = service.folder_from_tags().unwrap();
        assert_eq!(moved, 1);
        assert!(service.tag_folder_candidates().is_empty());
        assert_eq!(
            service
                .get(&first.article.id)
                .unwrap()
                .meta
                .folder
                .as_deref(),
            Some("rust")
        );
        assert_eq!(service.unfiled_count(), 0);
    }

    #[test]
    fn url_normalization_and_keys() {
        assert_eq!(
            normalize_url("example.com/a").unwrap(),
            "https://example.com/a"
        );
        assert_eq!(
            normalize_url("  https://example.com/a  ").unwrap(),
            "https://example.com/a"
        );
        assert!(normalize_url("").is_err());
        assert!(normalize_url("ftp://example.com").is_err());
        assert!(normalize_url("javascript:alert(1)").is_err());

        assert_eq!(
            url_key("https://www.example.com/a/?x=1#top").as_deref(),
            Some("https://example.com/a?x=1")
        );
        assert_eq!(
            url_key("https://example.com/a").as_deref(),
            url_key("https://EXAMPLE.com/a/").as_deref()
        );
    }

    #[test]
    fn tag_input_is_split_and_normalized() {
        assert_eq!(
            parse_tag_input("Rust, lectura lenta ,,  #rust"),
            vec!["rust", "lectura lenta"]
        );
    }

    #[test]
    fn looks_like_url_filters_plain_text() {
        assert!(looks_like_url("example.com/a"));
        assert!(looks_like_url("https://example.com"));
        assert!(looks_like_url("localhost:8080"));
        assert!(!looks_like_url("hola mundo"));
        assert!(!looks_like_url(""));
    }
}
