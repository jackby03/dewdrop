//! Search index.
//!
//! The index is a **derived cache**: it is built from `article.json` and
//! `content.md`, lives only in memory, and is rebuilt whenever the library
//! fingerprint changes. There is no database to corrupt or migrate, and the
//! files on disk stay the single source of truth.
//!
//! Matching is a simple AND over every query term against a lowercased
//! haystack, with field-weighted ranking done in Rust. That is plenty for a
//! personal library (tens of thousands of articles) and keeps the binary free
//! of native dependencies.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::Result;
use crate::index_cache::{CachedDocument, FileStamps, IndexCache};
use crate::library::Library;
use crate::model::{Article, ArticleKind, Status};
use crate::text;

/// A date boundary in a search query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateBound {
    /// RFC 3339 timestamp in UTC.
    pub value: String,
    /// Whether the boundary itself matches.
    pub inclusive: bool,
}

impl DateBound {
    /// Whether `candidate` (RFC 3339) satisfies this lower bound.
    #[must_use]
    pub fn accepts_after(&self, candidate: &str) -> bool {
        if self.inclusive {
            candidate >= self.value.as_str()
        } else {
            candidate > self.value.as_str()
        }
    }

    /// Whether `candidate` (RFC 3339) satisfies this upper bound.
    #[must_use]
    pub fn accepts_before(&self, candidate: &str) -> bool {
        if self.inclusive {
            candidate <= self.value.as_str()
        } else {
            candidate < self.value.as_str()
        }
    }
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub url: String,
    pub score: i64,
    pub snippet: String,
    /// Description written by the user (not the automatic excerpt).
    pub description: String,
    /// `savedAt` of the article, used as a stable chronological tiebreaker.
    pub saved_at: String,
    pub status: Status,
    pub tags: Vec<String>,
    pub favorite: bool,
    /// Host of the URL, without `www.`.
    pub domain: String,
    /// Folder path, when set (v1 compatibility mirror).
    pub folder: Option<String>,
    /// Collection identifier; `None` means Unsorted.
    pub collection_id: Option<String>,
    /// Resolved collection path (`Seguridad/Hacking`), when known.
    pub collection_path: Option<String>,
    /// Kind of resource, serialized as `type`.
    #[serde(rename = "type")]
    pub kind: ArticleKind,
    /// Whether the bookmark is in the trash.
    pub trashed: bool,
    /// Number of highlights.
    pub highlight_count: usize,
    /// Relative cover path, when stored.
    pub cover: Option<String>,
    /// Relative favicon path, when stored.
    pub favicon: Option<String>,
    pub word_count: u32,
    pub reading_minutes: u32,
}

/// Search filters accepted by the library view and the API.
#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    /// Free text; every term must appear somewhere in the article.
    pub text: String,
    /// Exact phrases that must appear verbatim.
    pub phrases: Vec<String>,
    /// Terms that must not appear anywhere.
    pub exclude: Vec<String>,
    /// All these tags must be present.
    pub tags: Vec<String>,
    /// None of these tags may be present.
    pub exclude_tags: Vec<String>,
    /// Restrict to one status.
    pub status: Option<Status>,
    /// Restrict to favorites (`Some(true)`) or non-favorites (`Some(false)`).
    pub favorite: Option<bool>,
    /// Restrict to a folder path, collection name or id, with descendants.
    pub collection: Option<String>,
    /// Restrict to a folder and its descendants (v1 alias of `collection`).
    pub folder: Option<String>,
    /// Restrict to one host.
    pub domain: Option<String>,
    /// Restrict to one resource kind.
    pub kind: Option<ArticleKind>,
    /// Restrict to bookmarks without a collection.
    pub unfiled: bool,
    /// Exclude archived articles when set.
    pub hide_archived: bool,
    /// Lower and upper bounds on `savedAt` (`created:` in the grammar).
    pub created_after: Option<DateBound>,
    pub created_before: Option<DateBound>,
    /// Lower and upper bounds on `updatedAt`.
    pub updated_after: Option<DateBound>,
    pub updated_before: Option<DateBound>,
    /// `Some(true)` shows only trash, `Some(false)` hides it; `None` hides it.
    pub trash: Option<bool>,
    /// Only bookmarks with at least one highlight.
    pub has_highlight: bool,
    /// Only bookmarks with a highlight containing this text.
    pub highlight_text: Option<String>,
    /// Only broken links.
    pub broken: Option<bool>,
    /// Maximum number of results (defaults to 100).
    pub limit: usize,
}

impl SearchQuery {
    /// Query matching `text` only.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Query with no filters at all (everything, newest first).
    #[must_use]
    pub fn all() -> Self {
        Self::default()
    }
}

/// Counters reported by `pocket info` and the settings screen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexStats {
    pub documents: usize,
    pub rebuilt_at: Option<String>,
    /// The snapshot is loaded and no first build is pending.
    pub ready: bool,
    /// A background reconciliation is running.
    pub indexing: bool,
    /// Documents processed by the current reconciliation.
    pub progress: usize,
    /// Whether the last operation used a persistent snapshot.
    pub cache_loaded: bool,
}

/// A flattened article used for matching and scoring.
#[derive(Debug, Clone)]
struct Document {
    id: String,
    url: String,
    title: String,
    saved_at: String,
    updated_at: String,
    status: Status,
    favorite: bool,
    tags: Vec<String>,
    folder: Option<String>,
    collection_id: Option<String>,
    kind: ArticleKind,
    trashed: bool,
    broken: bool,
    highlight_count: usize,
    cover: Option<String>,
    favicon: Option<String>,
    domain: String,
    word_count: u32,
    body: String,
    title_lc: String,
    url_lc: String,
    tags_lc: String,
    notes_lc: String,
    description_lc: String,
    highlights_lc: String,
    description: String,
    body_lc: String,
    haystack: String,
}

impl Document {
    fn from_article(article: &Article, markdown: &str) -> Self {
        Self::from_article_body(article, text::markdown_to_plain(markdown))
    }

    fn from_article_body(article: &Article, body: String) -> Self {
        let tags_lc = article.tags.join(" ").to_lowercase();
        let folder = article.folder.clone();
        let collection_id = article.collection_id.clone();
        let domain = article.domain();
        let notes_lc = article.notes.to_lowercase();
        let description_lc = article.description.to_lowercase();
        let title_lc = article.title.to_lowercase();
        let url_lc = article.url.to_lowercase();
        let body_lc = body.to_lowercase();
        let highlights_lc = article.highlights_text().to_lowercase();
        let folder_lc = folder.clone().unwrap_or_default().to_lowercase();
        let excerpt_lc = article
            .excerpt
            .as_deref()
            .unwrap_or_default()
            .to_lowercase();
        let haystack = format!(
            "{title_lc} {url_lc} {tags_lc} {folder_lc} {domain} {notes_lc} {description_lc} {excerpt_lc} {highlights_lc} {body_lc} {}",
            article
                .site_name
                .as_deref()
                .unwrap_or_default()
                .to_lowercase()
        );
        Self {
            id: article.id.clone(),
            url: article.url.clone(),
            title: article.display_title().to_string(),
            saved_at: article.saved_at.clone(),
            updated_at: article.updated_at.clone(),
            status: article.status,
            favorite: article.favorite,
            tags: article.tags.clone(),
            folder,
            collection_id,
            kind: article.kind,
            trashed: article.is_trashed(),
            broken: article.broken,
            highlight_count: article.highlight_count(),
            cover: article.cover.clone(),
            favicon: article.favicon.clone(),
            domain,
            word_count: article.word_count.unwrap_or(0),
            body,
            title_lc,
            url_lc,
            tags_lc,
            notes_lc,
            description_lc,
            highlights_lc,
            description: article.description.clone(),
            body_lc,
            haystack,
        }
    }
}

/// Mutable state shared with the background reconciliation thread.
#[derive(Debug)]
struct IndexState {
    docs: Vec<Document>,
    stamps: BTreeMap<String, FileStamps>,
    collections: crate::collections::CollectionTree,
    rebuilt_at: Option<String>,
    ready: bool,
    indexing: bool,
    progress: usize,
    cache_loaded: bool,
}

impl Default for IndexState {
    fn default() -> Self {
        Self {
            docs: Vec::new(),
            stamps: BTreeMap::new(),
            collections: crate::collections::CollectionTree::default(),
            rebuilt_at: None,
            ready: true,
            indexing: false,
            progress: 0,
            cache_loaded: false,
        }
    }
}

/// In-memory search index backed by an optional persistent snapshot.
pub struct SearchIndex {
    shared: Arc<RwLock<IndexState>>,
    cache: Option<Arc<IndexCache>>,
    library: Option<Library>,
}

impl std::fmt::Debug for SearchIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.read_state();
        f.debug_struct("SearchIndex")
            .field("documents", &state.docs.len())
            .field("ready", &state.ready)
            .field("indexing", &state.indexing)
            .field("cache", &self.cache)
            .finish()
    }
}

impl Default for SearchIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchIndex {
    /// New empty in-memory index (no cache). Used by tests and offline tools.
    #[must_use]
    pub fn new() -> Self {
        Self {
            shared: Arc::new(RwLock::new(IndexState::default())),
            cache: None,
            library: None,
        }
    }

    /// Open the index for a library: load the snapshot immediately and start a
    /// background reconciliation. A broken cache is ignored and rebuilt.
    #[must_use]
    pub fn open(library: &Library) -> Self {
        let cache = match IndexCache::open(library) {
            Ok(cache) => Some(Arc::new(cache)),
            Err(err) => {
                log::warn!("índice: caché desactivada ({err})");
                None
            }
        };
        let mut state = IndexState {
            collections: crate::collections::CollectionTree::load(library).unwrap_or_default(),
            ready: false,
            ..IndexState::default()
        };
        if let Some(cache) = &cache {
            match cache.load() {
                Ok(snapshot) => {
                    state.ready = snapshot.complete;
                    state.cache_loaded = true;
                    state.rebuilt_at = snapshot.complete.then(crate::time::now_rfc3339);
                    for cached in snapshot.documents {
                        state
                            .stamps
                            .insert(cached.article.id.clone(), cached.stamps);
                        state.docs.push(document_from_cached(cached));
                    }
                }
                Err(err) => {
                    log::warn!("índice: snapshot ilegible, se reconstruye ({err})");
                    let _ = cache.clear();
                }
            }
        }
        let index = Self {
            shared: Arc::new(RwLock::new(state)),
            cache,
            library: Some(library.clone()),
        };
        index.start_background(library.clone());
        index
    }

    fn read_state(&self) -> std::sync::RwLockReadGuard<'_, IndexState> {
        self.shared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn write_state(&self) -> std::sync::RwLockWriteGuard<'_, IndexState> {
        self.shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn start_background(&self, library: Library) {
        if self.library.is_none() {
            return;
        }
        self.write_state().indexing = true;
        let shared = Arc::clone(&self.shared);
        let cache = self.cache.clone();
        let worker = std::thread::Builder::new()
            .name("open-pocket-index".to_string())
            .spawn(move || {
                match reconcile(&library, &shared, cache.as_deref()) {
                    Ok(_) => {}
                    Err(err) => log::warn!("índice: reconciliación fallida ({err})"),
                }
                drop(cache);
                let mut state = shared
                    .write()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                state.indexing = false;
                state.ready = true;
                state.rebuilt_at = Some(crate::time::now_rfc3339());
            });
        if worker.is_err() {
            let mut state = self.write_state();
            state.indexing = false;
            state.ready = true;
            log::warn!("índice: no se pudo arrancar la reconciliación en segundo plano");
        }
    }

    /// Wait until the snapshot is loaded and any background build finished.
    #[must_use]
    pub fn wait_until_ready(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            {
                let state = self.read_state();
                if state.ready && !state.indexing {
                    return true;
                }
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Wait until a background reconciliation stops (ready or not).
    #[must_use]
    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if !self.read_state().indexing {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Whether the initial snapshot/build is ready.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        let state = self.read_state();
        state.ready && !state.indexing
    }

    /// Number of indexed articles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.read_state().docs.len()
    }

    /// Whether the index holds no documents.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read_state().docs.is_empty()
    }

    /// Counters for diagnostics.
    #[must_use]
    pub fn stats(&self) -> IndexStats {
        let state = self.read_state();
        IndexStats {
            documents: state.docs.len(),
            rebuilt_at: state.rebuilt_at.clone(),
            ready: state.ready,
            indexing: state.indexing,
            progress: state.progress,
            cache_loaded: state.cache_loaded,
        }
    }

    /// Replace the collection tree used to resolve paths, without touching the
    /// documents. Called after a collection rename or a refresh.
    pub fn set_collections(&mut self, collections: crate::collections::CollectionTree) {
        self.write_state().collections = collections;
    }

    /// Drop the index and rebuild it from the library files synchronously. The
    /// cache is rewritten so the next open is hot.
    pub fn rebuild(&mut self, library: &Library) -> Result<usize> {
        let collections = crate::collections::CollectionTree::load(library).unwrap_or_default();
        let (stored, warnings) = library.read_all();
        for warning in &warnings {
            log::warn!("índice: {warning}");
        }
        let mut docs = Vec::with_capacity(stored.len());
        let mut cached = Vec::with_capacity(stored.len());
        for item in &stored {
            let document = Document::from_article(&item.meta, &item.content);
            cached.push(CachedDocument::capture(library, &item.meta, &document.body));
            docs.push(document);
        }
        if let Some(cache) = &self.cache {
            let write = (|| -> Result<()> {
                cache.clear()?;
                for chunk in cached.chunks(500) {
                    cache.put_many(chunk)?;
                }
                cache.write_meta(true)
            })();
            if let Err(err) = write {
                log::warn!("índice: no se pudo reescribir la caché ({err})");
            }
        }
        {
            let mut state = self.write_state();
            state.docs = docs;
            state.stamps = cached
                .iter()
                .map(|document| (document.article.id.clone(), document.stamps))
                .collect();
            state.collections = collections;
            state.rebuilt_at = Some(crate::time::now_rfc3339());
            state.ready = true;
            state.indexing = false;
            state.progress = state.docs.len();
            state.cache_loaded = self.cache.is_some();
        }
        Ok(stored.len())
    }

    /// Force a cold rebuild: delete the cache file and build it again.
    pub fn reindex(&mut self, library: &Library) -> Result<usize> {
        let _ = self.wait_until_idle(Duration::from_secs(120));
        if let Some(cache) = self.cache.take() {
            drop(cache);
        }
        if let Err(err) = IndexCache::delete_file(library) {
            log::warn!("índice: no se pudo borrar index.redb ({err})");
        }
        self.cache = IndexCache::open(library).ok().map(Arc::new);
        self.rebuild(library)
    }

    /// Reconcile changed and deleted files. Returns `true` when the snapshot
    /// was updated. This is synchronous; `open` runs the same work in the
    /// background.
    pub fn ensure_fresh(&mut self, library: &Library) -> Result<bool> {
        let _ = self.wait_until_idle(Duration::from_secs(120));
        let shared = Arc::clone(&self.shared);
        let changed = reconcile(library, &shared, self.cache.as_deref())?;
        let mut state = self.write_state();
        state.indexing = false;
        state.ready = true;
        state.rebuilt_at = Some(crate::time::now_rfc3339());
        Ok(changed)
    }

    /// Reconcile synchronously, without waiting for a previous background pass.
    pub fn reconcile_now(&mut self, library: &Library) -> Result<bool> {
        let shared = Arc::clone(&self.shared);
        reconcile(library, &shared, self.cache.as_deref())
    }

    /// Insert or replace one article.
    pub fn upsert(&mut self, article: &Article, markdown: &str) {
        let document = Document::from_article(article, markdown);
        let cached = self
            .library
            .as_ref()
            .map(|library| CachedDocument::capture(library, article, &document.body));
        {
            let mut state = self.write_state();
            match state.docs.iter_mut().find(|doc| doc.id == document.id) {
                Some(slot) => *slot = document,
                None => state.docs.push(document),
            }
            if let Some(cached) = &cached {
                state
                    .stamps
                    .insert(cached.article.id.clone(), cached.stamps);
            }
            state.rebuilt_at = Some(crate::time::now_rfc3339());
        }
        if let (Some(cache), Some(cached)) = (&self.cache, cached)
            && let Err(err) = cache.put_many_durable(&[cached])
        {
            log::warn!("índice: no se pudo actualizar la caché ({err})");
        }
    }

    /// Remove one article.
    pub fn remove(&mut self, id: &str) {
        self.write_state().docs.retain(|doc| doc.id != id);
        self.write_state().stamps.remove(id);
        if let Some(cache) = &self.cache
            && let Err(err) = cache.remove_many_durable(&[id.to_string()])
        {
            log::warn!("índice: no se pudo borrar de la caché ({err})");
        }
    }

    /// Execute a search. Results are ordered by relevance when there is text,
    /// and by `savedAt` (newest first) otherwise.
    #[must_use]
    pub fn search(&self, query: &SearchQuery) -> Vec<SearchHit> {
        let state = self.read_state();
        let docs = &state.docs;
        let collections = &state.collections;
        let terms: Vec<String> = query
            .text
            .split_whitespace()
            .map(|term| term.trim().to_lowercase())
            .filter(|term| !term.is_empty())
            .collect();
        let wanted_tags: Vec<String> = query
            .tags
            .iter()
            .filter_map(|tag| text::normalize_tag(tag))
            .collect();
        let excluded_tags: Vec<String> = query
            .exclude_tags
            .iter()
            .filter_map(|tag| text::normalize_tag(tag))
            .collect();
        let phrases_lc: Vec<String> = query
            .phrases
            .iter()
            .map(|phrase| phrase.trim().to_lowercase())
            .filter(|phrase| !phrase.is_empty())
            .collect();
        let excluded_lc: Vec<String> = query
            .exclude
            .iter()
            .map(|term| term.trim().to_lowercase())
            .filter(|term| !term.is_empty())
            .collect();
        let collection = query
            .collection
            .as_deref()
            .or(query.folder.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let limit = if query.limit == 0 { 100 } else { query.limit };

        let mut hits: Vec<SearchHit> = docs
            .iter()
            .filter(|doc| terms.iter().all(|term| doc.haystack.contains(term)))
            .filter(|doc| {
                phrases_lc
                    .iter()
                    .all(|phrase| doc.haystack.contains(phrase))
            })
            .filter(|doc| excluded_lc.iter().all(|term| !doc.haystack.contains(term)))
            .filter(|doc| wanted_tags.iter().all(|tag| doc.tags.contains(tag)))
            .filter(|doc| excluded_tags.iter().all(|tag| !doc.tags.contains(tag)))
            .filter(|doc| query.status.is_none_or(|status| doc.status == status))
            .filter(|doc| {
                query
                    .favorite
                    .is_none_or(|favorite| doc.favorite == favorite)
            })
            .filter(|doc| {
                collection.is_none_or(|wanted| collection_matches(collections, doc, wanted))
            })
            .filter(|doc| {
                !query.unfiled
                    || doc.collection_id.is_none()
                    || !collections.contains(doc.collection_id.as_deref().unwrap_or_default())
            })
            .filter(|doc| match &query.domain {
                Some(domain) => doc.domain.eq_ignore_ascii_case(domain),
                None => true,
            })
            .filter(|doc| query.kind.is_none_or(|kind| doc.kind == kind))
            .filter(|doc| match query.trash {
                Some(true) => doc.trashed,
                Some(false) | None => !doc.trashed,
            })
            .filter(|doc| !query.has_highlight || doc.highlight_count > 0)
            .filter(|doc| {
                query
                    .highlight_text
                    .as_deref()
                    .is_none_or(|needle| doc.highlights_lc.contains(&needle.to_lowercase()))
            })
            .filter(|doc| query.broken.is_none_or(|broken| doc.broken == broken))
            .filter(|doc| {
                query
                    .created_after
                    .as_ref()
                    .is_none_or(|bound| bound.accepts_after(&doc.saved_at))
            })
            .filter(|doc| {
                query
                    .created_before
                    .as_ref()
                    .is_none_or(|bound| bound.accepts_before(&doc.saved_at))
            })
            .filter(|doc| {
                query
                    .updated_after
                    .as_ref()
                    .is_none_or(|bound| bound.accepts_after(&doc.updated_at))
            })
            .filter(|doc| {
                query
                    .updated_before
                    .as_ref()
                    .is_none_or(|bound| bound.accepts_before(&doc.updated_at))
            })
            .filter(|doc| !(query.hide_archived && doc.status == Status::Archived))
            .map(|doc| {
                let snippet_terms: Vec<String> =
                    terms.iter().chain(phrases_lc.iter()).cloned().collect();
                SearchHit {
                    id: doc.id.clone(),
                    title: doc.title.clone(),
                    url: doc.url.clone(),
                    score: score(&snippet_terms, doc),
                    snippet: if snippet_terms.is_empty() {
                        text::excerpt(&doc.body, 220)
                    } else {
                        text::snippet(&doc.body, &snippet_terms, 120)
                    },
                    description: doc.description.clone(),
                    saved_at: doc.saved_at.clone(),
                    status: doc.status,
                    tags: doc.tags.clone(),
                    favorite: doc.favorite,
                    domain: doc.domain.clone(),
                    folder: doc.folder.clone(),
                    collection_id: effective_collection_id(collections, doc),
                    collection_path: document_collection_path(collections, doc),
                    kind: doc.kind,
                    trashed: doc.trashed,
                    highlight_count: doc.highlight_count,
                    cover: doc.cover.clone(),
                    favicon: doc.favicon.clone(),
                    word_count: doc.word_count,
                    reading_minutes: text::reading_minutes(doc.word_count),
                }
            })
            .collect();

        if terms.is_empty() && phrases_lc.is_empty() {
            hits.sort_by(|a, b| b.saved_at.cmp(&a.saved_at));
        } else {
            hits.sort_by(|a, b| {
                b.score
                    .cmp(&a.score)
                    .then_with(|| b.saved_at.cmp(&a.saved_at))
            });
        }
        hits.truncate(limit);
        hits
    }

    /// Total words across the index, used by the statistics footer.
    #[must_use]
    pub fn total_words(&self) -> u64 {
        self.read_state()
            .docs
            .iter()
            .map(|doc| u64::from(doc.word_count))
            .sum()
    }

    /// Newest `updatedAt` seen, to show "last change" without touching the disk.
    #[must_use]
    pub fn last_update(&self) -> Option<String> {
        self.read_state()
            .docs
            .iter()
            .map(|doc| doc.updated_at.clone())
            .max()
    }
}

/// Rebuild a cached document, recomputing the derived excerpt and counters from
/// the current body. This keeps a `content.md` edited outside the app visible
/// even when `article.json` was not rewritten.
fn document_from_cached(cached: CachedDocument) -> Document {
    let mut article = cached.article;
    let words = text::word_count(&cached.body);
    article.excerpt = Some(text::excerpt(&cached.body, 240));
    article.word_count = Some(words);
    article.reading_minutes = Some(text::reading_minutes(words));
    Document::from_article_body(&article, cached.body)
}

/// Resolve the collection path for a document, falling back to the v1 `folder`
/// mirror when the collection file is stale or missing.
fn document_collection_path(
    collections: &crate::collections::CollectionTree,
    doc: &Document,
) -> Option<String> {
    match doc.collection_id.as_deref() {
        Some(id) => collections.path(id).ok(),
        None => doc.folder.clone(),
    }
}

fn effective_collection_id(
    collections: &crate::collections::CollectionTree,
    doc: &Document,
) -> Option<String> {
    doc.collection_id
        .as_deref()
        .filter(|id| collections.contains(id))
        .map(str::to_string)
}

fn collection_matches(
    collections: &crate::collections::CollectionTree,
    doc: &Document,
    wanted: &str,
) -> bool {
    let wanted = wanted.trim().trim_matches('/').to_lowercase();
    if wanted.is_empty() {
        return true;
    }
    // A collection id resolves to its path, so the filter includes the
    // collection itself and every descendant.
    if collections.contains(&wanted)
        && let Ok(path) = collections.path(&wanted)
    {
        let path = path.to_lowercase();
        if let Some(folder) = document_collection_path(collections, doc) {
            let folder = folder.to_lowercase();
            return folder == path || folder.starts_with(&format!("{path}/"));
        }
    }
    if doc
        .collection_id
        .as_deref()
        .is_some_and(|id| collections.contains(id) && id.eq_ignore_ascii_case(&wanted))
    {
        return true;
    }
    let Some(folder) = document_collection_path(collections, doc) else {
        return false;
    };
    let folder = folder.to_lowercase();
    folder == wanted
        || folder.starts_with(&format!("{wanted}/"))
        || folder.ends_with(&format!("/{wanted}"))
        || folder.contains(&format!("/{wanted}/"))
}

const RECONCILE_BATCH: usize = 250;

/// One cheap pass over `articles/*/article.json` reading only metadata.
fn scan_stamps(library: &Library) -> Result<BTreeMap<String, FileStamps>> {
    let mut stamps = BTreeMap::new();
    let dir = library.articles_dir();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(stamps),
        Err(err) => return Err(crate::error::Error::io(&dir, err)),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if id.starts_with('.') {
            continue;
        }
        let file = FileStamps::capture(library, id);
        if file.article_size > 0 {
            stamps.insert(id.to_string(), file);
        }
    }
    Ok(stamps)
}

fn load_cached(library: &Library, id: &str, stamps: FileStamps) -> Result<CachedDocument> {
    let stored = library.load(id)?;
    let body = text::markdown_to_plain(&stored.content);
    Ok(CachedDocument {
        article: stored.meta,
        body,
        stamps,
    })
}

/// Reconcile the snapshot with the filesystem.
///
/// Only `article.json`/`content.md` of new or changed bookmarks are read; the
/// rest is compared through `(mtime, size)`.
fn reconcile(
    library: &Library,
    shared: &Arc<RwLock<IndexState>>,
    cache: Option<&IndexCache>,
) -> Result<bool> {
    let disk = scan_stamps(library)?;
    let collections = crate::collections::CollectionTree::load(library).unwrap_or_default();
    let (old_stamps, known) = {
        let state = shared
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (
            state.stamps.clone(),
            state
                .docs
                .iter()
                .map(|doc| doc.id.clone())
                .collect::<BTreeSet<_>>(),
        )
    };

    let mut changed = false;
    let stale: Vec<String> = old_stamps
        .keys()
        .filter(|id| !disk.contains_key(*id))
        .cloned()
        .collect();
    if !stale.is_empty() {
        changed |= remove_stale(shared, cache, &stale, &old_stamps)?;
    }

    let mut pending = Vec::with_capacity(RECONCILE_BATCH);
    for (id, stamps) in &disk {
        if old_stamps.get(id) == Some(stamps) && known.contains(id) {
            continue;
        }
        match load_cached(library, id, *stamps) {
            Ok(document) => pending.push(document),
            Err(err) => log::warn!("índice: no se pudo leer {id} ({err})"),
        }
        if pending.len() >= RECONCILE_BATCH {
            changed |= apply_changed(shared, cache, &mut pending, &old_stamps)?;
        }
    }
    changed |= apply_changed(shared, cache, &mut pending, &old_stamps)?;

    {
        let mut state = shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.collections != collections {
            state.collections = collections;
            changed = true;
        }
    }
    if let Some(cache) = cache {
        cache.write_meta(true)?;
    }
    Ok(changed)
}

fn apply_changed(
    shared: &Arc<RwLock<IndexState>>,
    cache: Option<&IndexCache>,
    batch: &mut Vec<CachedDocument>,
    old_stamps: &BTreeMap<String, FileStamps>,
) -> Result<bool> {
    if batch.is_empty() {
        return Ok(false);
    }
    let mut applied = Vec::with_capacity(batch.len());
    {
        let mut state = shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for cached in batch.drain(..) {
            // If a foreground write replaced the entry after the scan, keep it.
            if state.stamps.get(&cached.article.id) != old_stamps.get(&cached.article.id)
                && old_stamps.contains_key(&cached.article.id)
            {
                continue;
            }
            let id = cached.article.id.clone();
            let document = document_from_cached(cached.clone());
            match state.docs.iter_mut().find(|doc| doc.id == id) {
                Some(slot) => *slot = document,
                None => state.docs.push(document),
            }
            state.stamps.insert(id, cached.stamps);
            state.progress = state.progress.saturating_add(1);
            applied.push(cached);
        }
    }
    if let Some(cache) = cache {
        cache.put_many(&applied)?;
    }
    Ok(!applied.is_empty())
}

fn remove_stale(
    shared: &Arc<RwLock<IndexState>>,
    cache: Option<&IndexCache>,
    stale: &[String],
    old_stamps: &BTreeMap<String, FileStamps>,
) -> Result<bool> {
    let mut removed = Vec::new();
    {
        let mut state = shared
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for id in stale {
            if state.stamps.get(id) != old_stamps.get(id) {
                continue;
            }
            state.docs.retain(|doc| &doc.id != id);
            state.stamps.remove(id);
            removed.push(id.clone());
        }
    }
    if let Some(cache) = cache {
        cache.remove_many(&removed)?;
    }
    Ok(!removed.is_empty())
}

/// Field-weighted relevance, computed over the lowercased copies.
fn score(terms: &[String], doc: &Document) -> i64 {
    if terms.is_empty() {
        return 0;
    }
    let mut total = 0i64;
    for term in terms {
        total += count_occurrences(&doc.title_lc, term) * 6;
        total += count_occurrences(&doc.tags_lc, term) * 4;
        total += count_occurrences(&doc.notes_lc, term) * 3;
        total += count_occurrences(&doc.description_lc, term) * 3;
        total += count_occurrences(&doc.highlights_lc, term) * 3;
        total += count_occurrences(&doc.url_lc, term) * 2;
        total += count_occurrences(&doc.body_lc, term);
    }
    total
}

fn count_occurrences(haystack: &str, needle: &str) -> i64 {
    if needle.is_empty() {
        return 0;
    }
    i64::try_from(haystack.matches(needle).count()).unwrap_or(i64::MAX)
}

/// Stable fingerprint of the library contents (`id` + `updatedAt` + status +
/// content hash of every article). Any external edit changes it.
#[must_use]
pub fn fingerprint(library: &Library) -> String {
    use sha2::{Digest, Sha256};

    let scan = library.scan();
    let mut hasher = Sha256::new();
    if let Ok(collections) = std::fs::read(library.collections_path()) {
        hasher.update(collections);
        hasher.update(b"\n");
    }
    for article in &scan.articles {
        hasher.update(article.id.as_bytes());
        hasher.update(b"\0");
        hasher.update(article.updated_at.as_bytes());
        hasher.update(b"\0");
        hasher.update(article.status.as_str().as_bytes());
        hasher.update(b"\0");
        hasher.update(
            article
                .content_hash
                .as_deref()
                .unwrap_or_default()
                .as_bytes(),
        );
        hasher.update(b"\n");
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn fixture() -> (tempfile::TempDir, Library, SearchIndex) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        let mut index = SearchIndex::new();
        index.rebuild(&library).unwrap();
        (dir, library, index)
    }

    fn save(library: &Library, title: &str, body: &str, tags: &[&str], url: &str) -> Article {
        let mut article = Article::new(url, title);
        article.set_tags(
            tags.iter()
                .map(|tag| (*tag).to_string())
                .collect::<Vec<_>>(),
        );
        library.save_article(&mut article, body, None).unwrap();
        article
    }

    #[test]
    fn rebuild_indexes_every_article() {
        let (_tmp, library, mut index) = fixture();
        save(
            &library,
            "Rust y memoria",
            "Préstamos y lifetimes.",
            &["rust"],
            "https://example.com/rust",
        );
        save(
            &library,
            "Café",
            "Cómo preparar café.",
            &["cocina"],
            "https://example.com/cafe",
        );
        assert_eq!(index.rebuild(&library).unwrap(), 2);
        assert_eq!(index.len(), 2);
        assert_eq!(index.stats().documents, 2);
        assert!(index.stats().rebuilt_at.is_some());
    }

    #[test]
    fn search_matches_title_body_notes_url_and_tags() {
        let (_tmp, library, mut index) = fixture();
        let mut article = save(
            &library,
            "Guía de préstamos",
            "Un texto sobre **borrow checker**.",
            &["rust", "programación"],
            "https://example.com/rust/borrow",
        );
        article.notes = "revisar el capítulo de concurrencia".into();
        library.save_metadata(&mut article).unwrap();
        index.rebuild(&library).unwrap();

        assert_eq!(index.search(&SearchQuery::text("préstamos")).len(), 1);
        assert_eq!(index.search(&SearchQuery::text("BORROW")).len(), 1);
        assert_eq!(index.search(&SearchQuery::text("concurrencia")).len(), 1);
        assert_eq!(index.search(&SearchQuery::text("example.com")).len(), 1);
        assert_eq!(index.search(&SearchQuery::text("programación")).len(), 1);
        assert_eq!(index.search(&SearchQuery::text("inexistente")).len(), 0);
    }

    #[test]
    fn multi_term_queries_are_anded() {
        let (_tmp, library, mut index) = fixture();
        save(
            &library,
            "Uno",
            "alfa beta gamma",
            &[],
            "https://example.com/1",
        );
        save(&library, "Dos", "alfa delta", &[], "https://example.com/2");
        index.rebuild(&library).unwrap();
        let hits = index.search(&SearchQuery::text("alfa beta"));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Uno");
    }

    #[test]
    fn filters_by_tag_status_and_favorite() {
        let (_tmp, library, mut index) = fixture();
        let mut pending = Article::new("https://example.com/a", "Pendiente");
        pending.set_tags(vec!["rust".into()]);
        library.save_article(&mut pending, "cuerpo", None).unwrap();

        let mut archived = Article::new("https://example.com/b", "Archivado");
        archived.set_tags(vec!["rust".into()]);
        archived.status = Status::Archived;
        archived.favorite = true;
        library.save_article(&mut archived, "cuerpo", None).unwrap();
        index.rebuild(&library).unwrap();

        let by_tag = SearchQuery {
            tags: vec!["Rust".into()],
            ..SearchQuery::default()
        };
        assert_eq!(index.search(&by_tag).len(), 2);

        let unread = SearchQuery {
            status: Some(Status::Unread),
            ..SearchQuery::default()
        };
        assert_eq!(index.search(&unread).len(), 1);

        let favorites = SearchQuery {
            favorite: Some(true),
            ..SearchQuery::default()
        };
        assert_eq!(index.search(&favorites)[0].title, "Archivado");

        let visible = SearchQuery {
            hide_archived: true,
            ..SearchQuery::default()
        };
        let titles: Vec<String> = index
            .search(&visible)
            .into_iter()
            .map(|hit| hit.title)
            .collect();
        assert_eq!(titles, vec!["Pendiente"]);
    }

    #[test]
    fn ranking_prefers_title_matches() {
        let (_tmp, library, mut index) = fixture();
        save(
            &library,
            "café",
            "texto neutro",
            &[],
            "https://example.com/1",
        );
        save(
            &library,
            "otro",
            "café café café en el cuerpo",
            &[],
            "https://example.com/2",
        );
        index.rebuild(&library).unwrap();
        assert_eq!(index.search(&SearchQuery::text("café"))[0].title, "café");
    }

    #[test]
    fn ensure_fresh_detects_external_changes() {
        let (_tmp, library, mut index) = fixture();
        save(&library, "Primero", "cuerpo", &[], "https://example.com/1");
        assert!(index.ensure_fresh(&library).unwrap());
        assert!(
            !index.ensure_fresh(&library).unwrap(),
            "second call is a no-op"
        );

        save(&library, "Segundo", "cuerpo", &[], "https://example.com/2");
        assert!(index.ensure_fresh(&library).unwrap());
        assert_eq!(index.len(), 2);
    }

    #[test]
    fn upsert_and_remove_keep_index_in_sync() {
        let (_tmp, library, mut index) = fixture();
        let article = save(&library, "Uno", "alfa", &[], "https://example.com/1");
        index.upsert(&article, "alfa");
        assert_eq!(index.search(&SearchQuery::text("alfa")).len(), 1);

        let mut updated = article.clone();
        updated.title = "Renombrado".into();
        index.upsert(&updated, "alfa");
        assert_eq!(index.search(&SearchQuery::text("renombrado")).len(), 1);

        index.remove(&article.id);
        assert!(index.search(&SearchQuery::text("alfa")).is_empty());
        // After a mutation the index reloads itself from the files.
        assert!(index.ensure_fresh(&library).unwrap());
        assert_eq!(index.len(), 1);
    }

    #[test]
    fn snippet_includes_the_match() {
        let (_tmp, library, mut index) = fixture();
        let body =
            "Relleno ".repeat(50) + "la palabra buscada aparece aquí " + &"más relleno ".repeat(50);
        save(&library, "Doc", &body, &[], "https://example.com/doc");
        index.rebuild(&library).unwrap();
        let hits = index.search(&SearchQuery::text("buscada"));
        assert!(hits[0].snippet.contains("buscada"));
        assert!(hits[0].snippet.chars().count() < 400);
    }

    #[test]
    fn empty_query_returns_newest_first() {
        let (_tmp, library, mut index) = fixture();
        let mut old = Article::new("https://example.com/old", "Viejo");
        old.saved_at = "2020-01-01T00:00:00Z".into();
        let mut new = Article::new("https://example.com/new", "Nuevo");
        new.saved_at = "2026-01-01T00:00:00Z".into();
        library.save_article(&mut old, "a", None).unwrap();
        library.save_article(&mut new, "b", None).unwrap();
        index.rebuild(&library).unwrap();

        let hits = index.search(&SearchQuery::all());
        assert_eq!(hits[0].title, "Nuevo");
        assert_eq!(hits[1].title, "Viejo");
    }

    #[test]
    fn collection_id_filter_includes_subcollections() {
        let (_tmp, library, mut index) = fixture();
        let mut tree = crate::collections::CollectionTree::new();
        let root = tree.ensure_path("Seguridad").unwrap();
        let child = tree.ensure_path("Seguridad/Hacking").unwrap();
        tree.save(&library).unwrap();
        let mut article = Article::new("https://example.com/htb", "HTB");
        article.collection_id = Some(child.id.clone());
        library.save_article(&mut article, "cuerpo", None).unwrap();
        index.rebuild(&library).unwrap();

        let by_root = SearchQuery {
            collection: Some(root.id.clone()),
            ..SearchQuery::default()
        };
        let hit = index.search(&by_root);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].collection_id.as_deref(), Some(child.id.as_str()));

        let by_child = SearchQuery {
            collection: Some(child.id.clone()),
            ..SearchQuery::default()
        };
        assert_eq!(index.search(&by_child).len(), 1);

        let by_name = SearchQuery {
            collection: Some("Seguridad".into()),
            ..SearchQuery::default()
        };
        assert_eq!(index.search(&by_name).len(), 1);
    }

    #[test]
    fn an_unknown_collection_is_treated_as_unsorted() {
        let (_tmp, library, mut index) = fixture();
        let mut article = save(
            &library,
            "Huérfano",
            "cuerpo",
            &[],
            "https://example.com/orphan",
        );
        article.collection_id = Some("c_deadbeef".into());
        library.save_metadata(&mut article).unwrap();
        index.rebuild(&library).unwrap();

        let query = SearchQuery {
            unfiled: true,
            ..SearchQuery::default()
        };
        let hits = index.search(&query);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].collection_id.is_none());
        assert!(hits[0].collection_path.is_none());
    }

    #[test]
    fn limits_results() {
        let (_tmp, library, mut index) = fixture();
        for n in 0..5 {
            save(
                &library,
                &format!("Doc {n}"),
                "alfa",
                &[],
                &format!("https://example.com/{n}"),
            );
        }
        index.rebuild(&library).unwrap();
        let query = SearchQuery {
            text: "alfa".into(),
            limit: 2,
            ..SearchQuery::default()
        };
        assert_eq!(index.search(&query).len(), 2);
    }
}
