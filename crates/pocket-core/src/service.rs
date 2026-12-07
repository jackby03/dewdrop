//! Application service: the operations shared by the desktop app, the local API
//! and the CLI.
//!
//! Everything here is synchronous on purpose. The GUI and the HTTP server run
//! these calls on worker threads, so cancellation, progress reporting and error
//! handling stay in the caller's hands.

use std::path::Path;

use crate::ai::{self, AiApplyReport, AiClient, AiModel, AiPlan, AiRequest};
use crate::browser_bookmarks::{self, Profile};
use crate::collections::{Collection, CollectionPatch, CollectionTree};
use crate::config::AppConfig;
use crate::error::{Error, Result};
use crate::extract::{Fetcher, HttpFetcher, extract_from_html};
use crate::highlights::{Highlight, HighlightEntry, HighlightPatch};
use crate::import_export::{self, ExportSummary, ImportSummary};
use crate::index::{IndexStats, SearchHit, SearchIndex, SearchQuery};
use crate::library::{Library, LibraryStats, StoredArticle, TagCount, fallback_title};
use crate::migrate::{self, MigrationReport};
use crate::model::{Article, ArticleKind, Status};
use crate::raindrop;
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
    /// Description from the page metadata or the extension.
    pub description: Option<String>,
    /// Destination collection; `None` keeps the current one (or Unsorted).
    pub collection_id: Option<String>,
    /// Kind override; inferred from the URL when missing.
    pub kind: Option<ArticleKind>,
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

/// Result of deleting a collection subtree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionDeleteReport {
    /// Collections deleted, including descendants.
    pub removed: usize,
    /// Bookmarks moved to Unsorted.
    pub moved_to_unsorted: usize,
    /// Bookmarks moved to Trash.
    pub trashed: usize,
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
    pub description: Option<String>,
    /// Kind of resource; `None` leaves it unchanged.
    pub kind: Option<ArticleKind>,
    pub sync_excluded: Option<bool>,
    /// Collection. `Some(None)` moves to Unsorted; `None` leaves it unchanged.
    pub collection_id: Option<Option<String>>,
    /// v1 compatibility: a folder path is resolved to a collection. `Some("")`
    /// clears it; `None` leaves it unchanged.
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
    collections: CollectionTree,
    migration: Option<MigrationReport>,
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
        let migration = migrate::ensure_v2(&library)?;
        let collections = CollectionTree::load(&library)?;
        let index = SearchIndex::open(&library);
        let migration = migration.migrated.then_some(migration);
        Ok(Self {
            library,
            index,
            collections,
            migration,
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

    /// Collection tree currently loaded.
    #[must_use]
    pub fn collections(&self) -> &CollectionTree {
        &self.collections
    }

    /// Migration performed when the service opened this library, if any.
    #[must_use]
    pub fn migration_report(&self) -> Option<&MigrationReport> {
        self.migration.as_ref()
    }

    /// Collection counters for the sidebar.
    #[must_use]
    pub fn collection_counts(&self) -> Vec<crate::collections::CollectionCount> {
        self.collections.counts(&self.library.list())
    }

    /// Bookmarks in a collection (or Unsorted when `id` is empty), optionally
    /// including its descendants. Trash is always excluded.
    #[must_use]
    pub fn collection_bookmarks(
        &self,
        id: Option<&str>,
        include_descendants: bool,
    ) -> Vec<Article> {
        let ids: std::collections::BTreeSet<String> = match id {
            Some(id) if !id.is_empty() && self.collections.contains(id) => {
                if include_descendants {
                    self.collections.subtree_ids(id).into_iter().collect()
                } else {
                    std::iter::once(id.to_string()).collect()
                }
            }
            _ => std::collections::BTreeSet::new(),
        };
        self.library
            .list()
            .into_iter()
            .filter(|article| !article.is_trashed())
            .filter(|article| match id {
                Some(id) if !id.is_empty() => article
                    .collection_id
                    .as_deref()
                    .is_some_and(|collection| ids.contains(collection)),
                _ => article
                    .collection_id
                    .as_deref()
                    .is_none_or(|collection| !self.collections.contains(collection)),
            })
            .collect()
    }

    /// Persist the configuration to `path`.
    pub fn persist_settings(&self, path: &std::path::Path) -> Result<()> {
        self.settings.validate()?;
        self.settings.save_to(path)
    }

    /// Rebuild the index when the files changed outside the app (Git pull,
    /// manual edit, import). Returns `true` when a rebuild happened.
    pub fn refresh(&mut self) -> Result<bool> {
        let collections = CollectionTree::load(&self.library)?;
        if collections != self.collections {
            self.collections = collections;
            self.index.set_collections(self.collections.clone());
        }
        self.index.ensure_fresh(&self.library)
    }

    /// Force a full rebuild of the search index, deleting `index.redb`.
    pub fn reindex(&mut self) -> Result<usize> {
        self.collections = CollectionTree::load(&self.library)?;
        self.index.set_collections(self.collections.clone());
        self.index.reindex(&self.library)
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
            if article.description.trim().is_empty()
                && let Some(description) = extraction.meta.description.as_deref()
            {
                article.description = description.trim().to_string();
            }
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
        let mut existing_content: Option<String> = None;
        if let Some(existing) = self.find_by_url(&url) {
            already_existed = true;
            existing_content = self.library.read_content(&existing.id).ok();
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
        if let Some(description) = request
            .description
            .as_deref()
            .map(str::trim)
            .filter(|description| !description.is_empty())
        {
            article.description = description.to_string();
        }
        if let Some(collection_id) = request
            .collection_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
        {
            self.require_collection(collection_id)?;
            article.set_collection(Some(collection_id.to_string()));
        }
        if let Some(kind) = request.kind {
            article.kind = kind;
        } else if !already_existed {
            article.kind = if content.chars().count() >= 800 {
                ArticleKind::Article
            } else {
                ArticleKind::infer(&article.url)
            };
        }
        article.trashed_at = None;
        article.favorite = article.favorite || request.favorite;
        if article.description.chars().count() > 10_000 {
            article.description = article.description.chars().take(10_000).collect();
        }

        let snapshot = if self.settings.storage.keep_original_html {
            fetched_html.as_deref()
        } else {
            None
        };
        let has_new_content = !content.trim().is_empty();
        let has_new_html = fetched_html
            .as_deref()
            .is_some_and(|html| !html.trim().is_empty());

        // Re-saving an existing URL without new extraction (offline, a failed
        // fetch, or a metadata-only POST) must not erase content.md or the
        // original snapshot.
        if already_existed && !has_new_content && !has_new_html {
            self.library.save_metadata(&mut article)?;
            content = existing_content.unwrap_or_default();
            self.index.upsert(&article, &content);
            return Ok(SaveOutcome {
                article,
                content,
                extraction_error,
                used_fallback,
                already_existed,
            });
        }
        if already_existed && !has_new_content {
            content = existing_content.unwrap_or_default();
        }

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
        if let Some(description) = patch.description {
            article.description = description;
        }
        if let Some(kind) = patch.kind {
            article.kind = kind;
        }
        if let Some(excluded) = patch.sync_excluded {
            article.sync_excluded = excluded;
        }
        if let Some(collection) = patch.collection_id {
            if let Some(id) = collection.as_deref() {
                self.require_collection(id)?;
            }
            article.set_collection(collection);
        }
        if let Some(folder) = patch.folder {
            // v1 callers still send a folder path; v2 maps it to a collection
            // and leaves the legacy `folder` field untouched.
            if folder.trim().is_empty() {
                article.set_collection(None);
            } else if let Some(normalized) = text::normalize_folder(&folder) {
                let collection = self.collections.ensure_path(&normalized)?;
                self.collections.save(&self.library)?;
                self.index.set_collections(self.collections.clone());
                article.set_collection(Some(collection.id));
            }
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

    /// Delete an article, its cover and its index entry.
    pub fn delete(&mut self, id: &str) -> Result<()> {
        let mut article = self.library.load_meta(id).ok();
        self.library.delete(id)?;
        if let Some(article) = article.as_mut() {
            crate::assets::remove_cover(&self.library, article)?;
        }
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
            if article.is_trashed() {
                continue;
            }
            let folder = article
                .collection_id
                .as_deref()
                .and_then(|id| self.collections.path(id).ok())
                .or_else(|| article.folder.clone());
            let Some(folder) = folder else {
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
            .filter(|article| {
                !article.is_trashed()
                    && article
                        .collection_id
                        .as_deref()
                        .is_none_or(|id| !self.collections.contains(id))
            })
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
            .filter(|article| !article.is_trashed() && article.collection_id.is_none())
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

    // ------------------------------------------------------------------
    // Collections
    // ------------------------------------------------------------------

    fn require_collection(&self, id: &str) -> Result<()> {
        if self.collections.contains(id) {
            Ok(())
        } else {
            Err(Error::CollectionNotFound { id: id.to_string() })
        }
    }

    /// Create a collection at the end of `parent`.
    pub fn create_collection(
        &mut self,
        title: impl Into<String>,
        parent_id: Option<&str>,
    ) -> Result<Collection> {
        if let Some(parent) = parent_id {
            self.require_collection(parent)?;
        }
        let collection = self
            .collections
            .create(title, parent_id.map(str::to_string))?;
        self.collections.save(&self.library)?;
        self.index.set_collections(self.collections.clone());
        Ok(collection)
    }

    /// Rename, recolour, re-view or move a collection.
    pub fn update_collection(&mut self, id: &str, patch: CollectionPatch) -> Result<Collection> {
        let collection = self.collections.update(id, patch)?;
        self.collections.save(&self.library)?;
        self.index.set_collections(self.collections.clone());
        Ok(collection)
    }

    /// Move a collection under another parent (or the root).
    pub fn move_collection(
        &mut self,
        id: &str,
        parent_id: Option<String>,
        sort: Option<i64>,
    ) -> Result<Collection> {
        let collection = self.collections.move_to(id, parent_id, sort)?;
        self.collections.save(&self.library)?;
        self.index.set_collections(self.collections.clone());
        Ok(collection)
    }

    /// Rewrite the order of the children of `parent`.
    pub fn reorder_collections(
        &mut self,
        parent_id: Option<&str>,
        ordered_ids: &[String],
    ) -> Result<()> {
        self.collections.reorder(parent_id, ordered_ids)?;
        self.collections.save(&self.library)?;
        self.index.set_collections(self.collections.clone());
        Ok(())
    }

    /// Delete a collection and its descendants. Bookmarks go to Unsorted by
    /// default, or to Trash when `to_trash` is true.
    pub fn delete_collection(
        &mut self,
        id: &str,
        to_trash: bool,
    ) -> Result<CollectionDeleteReport> {
        self.require_collection(id)?;
        let deleted = self.collections.delete_subtree(id)?;
        let ids: std::collections::BTreeSet<String> = deleted
            .removed
            .iter()
            .map(|collection| collection.id.clone())
            .collect();

        // Move the bookmarks before the tree disappears: a crash leaves an
        // empty collection, never a bookmark pointing at a missing one.
        let mut report = CollectionDeleteReport {
            removed: deleted.removed.len(),
            ..CollectionDeleteReport::default()
        };
        let now = crate::time::now_rfc3339();
        for mut article in self.library.list() {
            if !article
                .collection_id
                .as_deref()
                .is_some_and(|collection| ids.contains(collection))
            {
                continue;
            }
            article.set_collection(None);
            if to_trash {
                article.trashed_at = Some(now.clone());
                report.trashed += 1;
            } else {
                report.moved_to_unsorted += 1;
            }
            if let Err(err) = self.library.save_metadata(&mut article) {
                log::warn!("colección {}: {}", article.id, err);
                continue;
            }
            let content = self.library.read_content(&article.id).unwrap_or_default();
            self.index.upsert(&article, &content);
        }
        self.collections.save(&self.library)?;
        self.index.set_collections(self.collections.clone());
        Ok(report)
    }

    /// Find or create a collection by a slash-separated path.
    pub fn ensure_collection_path(&mut self, path: &str) -> Result<Collection> {
        let collection = self.collections.ensure_path(path)?;
        self.collections.save(&self.library)?;
        self.index.set_collections(self.collections.clone());
        Ok(collection)
    }

    /// Move one bookmark to a collection (`None` = Unsorted).
    pub fn move_to_collection(
        &mut self,
        article_id: &str,
        collection_id: Option<&str>,
    ) -> Result<Article> {
        let collection_id = match collection_id {
            Some(id) if id == crate::collections::UNSORTED_ID || id.trim().is_empty() => None,
            Some(id) if id == crate::collections::TRASH_ID => {
                return self.trash(article_id);
            }
            Some(id) => {
                self.require_collection(id)?;
                Some(id.to_string())
            }
            None => None,
        };
        self.update(
            article_id,
            ArticlePatch {
                collection_id: Some(collection_id),
                ..ArticlePatch::default()
            },
        )
    }

    // ------------------------------------------------------------------
    // Trash
    // ------------------------------------------------------------------

    /// Move a bookmark to the trash.
    pub fn trash(&mut self, id: &str) -> Result<Article> {
        let stored = self.library.load(id)?;
        let mut article = stored.meta;
        article.trashed_at = Some(crate::time::now_rfc3339());
        self.library.save_metadata(&mut article)?;
        self.index.upsert(&article, &stored.content);
        Ok(article)
    }

    /// Restore a bookmark from the trash to its original collection.
    pub fn restore(&mut self, id: &str) -> Result<Article> {
        let stored = self.library.load(id)?;
        let mut article = stored.meta;
        article.trashed_at = None;
        if let Some(collection) = article.collection_id.as_deref()
            && !self.collections.contains(collection)
        {
            article.set_collection(None);
        }
        self.library.save_metadata(&mut article)?;
        self.index.upsert(&article, &stored.content);
        Ok(article)
    }

    /// Permanently delete every trashed bookmark. Returns how many were removed.
    pub fn empty_trash(&mut self) -> Result<usize> {
        let ids: Vec<String> = self
            .library
            .list()
            .into_iter()
            .filter(Article::is_trashed)
            .map(|article| article.id)
            .collect();
        let mut removed = 0usize;
        for id in ids {
            if self.delete(&id).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    // ------------------------------------------------------------------
    // Highlights
    // ------------------------------------------------------------------

    /// Add a highlight to one bookmark.
    pub fn add_highlight(&mut self, article_id: &str, highlight: Highlight) -> Result<Article> {
        let mut article = self.library.load_meta(article_id)?;
        article.add_highlight(highlight)?;
        self.save_article_metadata(&mut article)?;
        Ok(article)
    }

    /// Edit a highlight.
    pub fn update_highlight(
        &mut self,
        article_id: &str,
        highlight_id: &str,
        patch: HighlightPatch,
    ) -> Result<Article> {
        let mut article = self.library.load_meta(article_id)?;
        article.update_highlight(highlight_id, patch)?;
        self.save_article_metadata(&mut article)?;
        Ok(article)
    }

    /// Delete a highlight.
    pub fn delete_highlight(&mut self, article_id: &str, highlight_id: &str) -> Result<Article> {
        let mut article = self.library.load_meta(article_id)?;
        article.remove_highlight(highlight_id)?;
        self.save_article_metadata(&mut article)?;
        Ok(article)
    }

    /// Every highlight, newest first.
    #[must_use]
    pub fn highlights(&self) -> Vec<HighlightEntry> {
        let mut entries: Vec<HighlightEntry> = self
            .library
            .list()
            .iter()
            .filter(|article| !article.is_trashed())
            .flat_map(|article| {
                article
                    .highlights
                    .iter()
                    .map(move |highlight| HighlightEntry::new(article, highlight))
            })
            .collect();
        entries.sort_by(|a, b| b.highlight.created_at.cmp(&a.highlight.created_at));
        entries
    }

    /// Search the global highlights page by bookmark title, text or note.
    #[must_use]
    pub fn search_highlights(&self, query: &str) -> Vec<HighlightEntry> {
        let needle = query.trim().to_lowercase();
        self.highlights()
            .into_iter()
            .filter(|entry| {
                needle.is_empty() || entry.search_text().to_lowercase().contains(&needle)
            })
            .collect()
    }

    fn save_article_metadata(&mut self, article: &mut Article) -> Result<()> {
        let content = self.library.read_content(&article.id)?;
        self.library.save_metadata(article)?;
        self.index.upsert(article, &content);
        Ok(())
    }

    // ------------------------------------------------------------------
    // Assets
    // ------------------------------------------------------------------

    /// Store a cover that the user or the extension supplied.
    pub fn set_cover(&mut self, article_id: &str, bytes: &[u8]) -> Result<Article> {
        let mut article = self.library.load_meta(article_id)?;
        crate::assets::save_cover(&self.library, &mut article, bytes)?;
        self.save_article_metadata(&mut article)?;
        Ok(article)
    }

    /// Remove the stored cover.
    pub fn clear_cover(&mut self, article_id: &str) -> Result<Article> {
        let mut article = self.library.load_meta(article_id)?;
        crate::assets::remove_cover(&self.library, &mut article)?;
        self.save_article_metadata(&mut article)?;
        Ok(article)
    }

    /// Image URLs declared by a page, for the "generate cover" action.
    #[must_use]
    pub fn cover_candidates(&self, html: &str, page_url: &str) -> Vec<String> {
        crate::assets::cover_candidates(html, page_url)
    }

    /// Icon URLs declared by a page, for the "fetch favicon" action.
    #[must_use]
    pub fn favicon_candidates(&self, html: &str, page_url: &str) -> Vec<String> {
        crate::assets::favicon_candidates(html, page_url)
    }

    /// Download a cover that the user explicitly requested and store it.
    pub fn set_cover_from_url(&mut self, article_id: &str, url: &str) -> Result<Article> {
        let bytes = crate::assets::download_image(
            url,
            crate::assets::MAX_COVER_BYTES,
            &self.settings.network.user_agent,
        )?;
        self.set_cover(article_id, &bytes)
    }

    /// Download a favicon that the user explicitly requested and cache it.
    pub fn set_favicon_from_url(&mut self, article_id: &str, url: &str) -> Result<Article> {
        let bytes = crate::assets::download_image(
            url,
            crate::assets::MAX_FAVICON_BYTES,
            &self.settings.network.user_agent,
        )?;
        self.set_favicon(article_id, &bytes)
    }

    /// Cache a favicon for the bookmark's host.
    pub fn set_favicon(&mut self, article_id: &str, bytes: &[u8]) -> Result<Article> {
        let mut article = self.library.load_meta(article_id)?;
        let host = article.domain();
        if host.is_empty() {
            return Err(Error::InvalidArgument(
                "el marcador no tiene dominio para el favicon".to_string(),
            ));
        }
        let path = crate::assets::save_favicon(&self.library, &host, bytes)?;
        article.favicon = Some(path);
        self.save_article_metadata(&mut article)?;
        Ok(article)
    }

    // ------------------------------------------------------------------
    // Search, imports and exports
    // ------------------------------------------------------------------

    /// Parse a Raindrop-style expression and run it against the index.
    pub fn search_text(&self, expression: &str) -> Result<Vec<SearchHit>> {
        let query = SearchQuery::parse(expression)?;
        Ok(self.index.search(&query))
    }

    /// Import a Raindrop HTML/CSV/JSON/TXT file. A full Open Pocket JSON bundle
    /// is routed to the bundle importer so `content.md` is preserved too.
    pub fn import_raindrop(&mut self, path: &Path, overwrite: bool) -> Result<ImportSummary> {
        if is_bundle_file(path) {
            let summary = import_export::import_json(&self.library, path, overwrite)?;
            self.refresh()?;
            return Ok(summary);
        }
        let (_, document) = raindrop::read_path(path)?;
        let summary = raindrop::import(&self.library, &document, overwrite)?;
        self.refresh()?;
        Ok(summary)
    }

    /// Counters for the import confirmation dialog.
    pub fn preview_raindrop(&self, path: &Path) -> Result<raindrop::ImportPreview> {
        let (_, document) = raindrop::read_path(path)?;
        Ok(raindrop::preview(&self.library, &document))
    }

    /// Export the Raindrop JSON shape (`items` + `collections`).
    pub fn export_raindrop_json(&self, path: &Path) -> Result<ExportSummary> {
        raindrop::export_json(&self.library, path)
    }

    /// Export the Raindrop CSV columns.
    pub fn export_raindrop_csv(&self, path: &Path) -> Result<ExportSummary> {
        raindrop::export_csv(&self.library, path)
    }

    /// Export one URL per line.
    pub fn export_raindrop_txt(&self, path: &Path) -> Result<ExportSummary> {
        raindrop::export_txt(&self.library, path)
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

    /// Create a full on-disk backup of the library (`library.json`, `collections.json`,
    /// `articles/`, and `assets/`).
    pub fn backup_library(&self, destination: Option<&Path>) -> Result<ExportSummary> {
        import_export::backup_library(&self.library, destination)
    }

    /// Restore a full library backup created by [`Service::backup_library`].
    pub fn restore_backup(&mut self, source: &Path) -> Result<ImportSummary> {
        let summary = import_export::restore_backup(&self.library, source)?;
        self.refresh()?;
        Ok(summary)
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

/// Whether a JSON file is an Open Pocket bundle (not a Raindrop API export).
fn is_bundle_file(path: &Path) -> bool {
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_none_or(|extension| !extension.eq_ignore_ascii_case("json"))
    {
        return false;
    }
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .is_some_and(|value| {
            value
                .get("articles")
                .is_some_and(serde_json::Value::is_array)
                && value.get("schemaVersion").is_some()
        })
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
    fn resaving_without_new_content_preserves_the_readable_copy() {
        let (_dir, mut service) = service_with_page("https://example.com/keep", PAGE);
        let first = service
            .save(SaveRequest::new("https://example.com/keep"))
            .unwrap();
        assert!(first.content.contains("Contenido suficientemente largo"));

        service.settings_mut().network.fetch_content = false;
        let second = service
            .save(SaveRequest {
                tags: vec!["nueva".into()],
                ..SaveRequest::new("https://example.com/keep")
            })
            .unwrap();
        assert!(second.already_existed);
        assert_eq!(second.content, first.content);
        let stored = service.get(&first.article.id).unwrap();
        assert_eq!(stored.content, first.content);
        assert_eq!(stored.meta.tags, vec!["nueva"]);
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
        assert!(moved.folder.is_none(), "v2 no escribe el espejo folder");
        assert_eq!(
            service
                .collections()
                .path(moved.collection_id.as_deref().unwrap())
                .unwrap(),
            "Trabajo/Clientes"
        );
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
        let stored = service.get(&first.article.id).unwrap().meta;
        assert!(stored.folder.is_none());
        assert_eq!(
            service
                .collections()
                .path(stored.collection_id.as_deref().unwrap())
                .unwrap(),
            "rust"
        );
        assert_eq!(service.unfiled_count(), 0);
    }

    #[test]
    fn collections_move_bookmarks_and_delete_safely() {
        let (_dir, mut service) = service_with_page("https://example.com/col", PAGE);
        let saved = service
            .save(SaveRequest::new("https://example.com/col"))
            .unwrap();
        let root = service.create_collection("Seguridad", None).unwrap();
        let child = service
            .create_collection("Hacking", Some(&root.id))
            .unwrap();
        assert_eq!(
            service.collections().path(&child.id).unwrap(),
            "Seguridad/Hacking"
        );

        let moved = service
            .move_to_collection(&saved.article.id, Some(&child.id))
            .unwrap();
        assert_eq!(moved.collection_id.as_deref(), Some(child.id.as_str()));
        assert_eq!(service.collection_bookmarks(Some(&root.id), true).len(), 1);
        assert_eq!(service.unfiled_count(), 0);

        let report = service.delete_collection(&root.id, false).unwrap();
        assert_eq!(report.removed, 2);
        assert_eq!(report.moved_to_unsorted, 1);
        let article = service.get(&saved.article.id).unwrap().meta;
        assert!(article.collection_id.is_none());
        assert!(service.collections().is_empty());
    }

    #[test]
    fn trash_restore_and_highlights_round_trip() {
        let (_dir, mut service) = service_with_page("https://example.com/hl", PAGE);
        let saved = service
            .save(SaveRequest::new("https://example.com/hl"))
            .unwrap();
        let highlight = crate::highlights::Highlight::new(
            "un fragmento",
            "nota",
            crate::highlights::HighlightColor::Blue,
        );
        let id = highlight.id.clone();
        let article = service.add_highlight(&saved.article.id, highlight).unwrap();
        assert_eq!(article.highlight_count(), 1);
        assert_eq!(service.highlights().len(), 1);
        assert_eq!(service.search_highlights("fragmento").len(), 1);

        service
            .update_highlight(
                &saved.article.id,
                &id,
                crate::highlights::HighlightPatch {
                    note: Some("otra".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(service.highlights()[0].highlight.note, "otra");

        let trashed = service.trash(&saved.article.id).unwrap();
        assert!(trashed.is_trashed());
        assert_eq!(service.empty_trash().unwrap(), 1);
        assert!(service.get(&saved.article.id).is_err());
    }

    #[test]
    fn raindrop_import_and_export_wrappers_work() {
        let (dir, mut service) = service_with_page("https://example.com/rd", PAGE);
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../shared/fixtures/raindrop-export.json");
        let preview = service.preview_raindrop(&fixture).unwrap();
        assert_eq!(preview.bookmarks, 4);
        assert_eq!(preview.new_bookmarks, 4);
        assert_eq!(preview.collections, 4);
        let summary = service.import_raindrop(&fixture, false).unwrap();
        assert_eq!(summary.imported, 4);
        assert_eq!(summary.highlights, 1);
        assert_eq!(service.collections().len(), 4);
        assert_eq!(service.list().len(), 4);

        let json = dir.path().join("out.json");
        service.export_raindrop_json(&json).unwrap();
        assert!(json.is_file());
        let csv = dir.path().join("out.csv");
        service.export_raindrop_csv(&csv).unwrap();
        assert!(std::fs::read_to_string(&csv).unwrap().contains("Rust"));
        let txt = dir.path().join("out.txt");
        service.export_raindrop_txt(&txt).unwrap();
        assert_eq!(
            std::fs::read_to_string(&txt).unwrap().lines().count(),
            3,
            "the trashed bookmark is not exported"
        );
    }

    #[test]
    fn search_text_uses_the_grammar() {
        let (_dir, mut service) = service_with_page("https://example.com/grammar", PAGE);
        let saved = service
            .save(SaveRequest {
                tags: vec!["rust".into()],
                ..SaveRequest::new("https://example.com/grammar")
            })
            .unwrap();
        let root = service.create_collection("Desarrollo", None).unwrap();
        service
            .move_to_collection(&saved.article.id, Some(&root.id))
            .unwrap();
        assert_eq!(service.search_text("#rust").unwrap().len(), 1);
        assert_eq!(
            service.search_text("collection:Desarrollo").unwrap().len(),
            1
        );
        assert_eq!(service.search_text("is:unsorted").unwrap().len(), 0);
        assert!(service.search_text("type:nope").is_err());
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
