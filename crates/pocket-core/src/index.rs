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

use serde::Serialize;

use crate::error::Result;
use crate::library::Library;
use crate::model::{Article, Status};
use crate::text;
/// One search result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub url: String,
    pub score: i64,
    pub snippet: String,
    /// `savedAt` of the article, used as a stable chronological tiebreaker.
    pub saved_at: String,
    pub status: Status,
    pub tags: Vec<String>,
    pub favorite: bool,
    /// Host of the URL, without `www.`.
    pub domain: String,
    /// Folder path, when set.
    pub folder: Option<String>,
    pub word_count: u32,
    pub reading_minutes: u32,
}

/// Search filters accepted by the library view and the API.
#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    /// Free text; every term must appear somewhere in the article.
    pub text: String,
    /// All these tags must be present.
    pub tags: Vec<String>,
    /// Restrict to one status.
    pub status: Option<Status>,
    /// Restrict to favorites (`Some(true)`) or non-favorites (`Some(false)`).
    pub favorite: Option<bool>,
    /// Restrict to a folder and its descendants.
    pub folder: Option<String>,
    /// Restrict to one host.
    pub domain: Option<String>,
    /// Restrict to bookmarks without a folder.
    pub unfiled: bool,
    /// Exclude archived articles when set.
    pub hide_archived: bool,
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
    domain: String,
    word_count: u32,
    body: String,
    title_lc: String,
    url_lc: String,
    tags_lc: String,
    notes_lc: String,
    body_lc: String,
    haystack: String,
}

impl Document {
    fn from_article(article: &Article, markdown: &str) -> Self {
        let body = text::markdown_to_plain(markdown);
        let tags_lc = article.tags.join(" ").to_lowercase();
        let folder = article.folder.clone();
        let domain = article.domain();
        let notes_lc = article.notes.to_lowercase();
        let title_lc = article.title.to_lowercase();
        let url_lc = article.url.to_lowercase();
        let body_lc = body.to_lowercase();
        let folder_lc = folder.clone().unwrap_or_default().to_lowercase();
        let haystack = format!(
            "{title_lc} {url_lc} {tags_lc} {folder_lc} {domain} {notes_lc} {body_lc} {}",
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
            domain,
            word_count: article.word_count.unwrap_or(0),
            body,
            title_lc,
            url_lc,
            tags_lc,
            notes_lc,
            body_lc,
            haystack,
        }
    }
}

/// In-memory search index.
#[derive(Debug, Default)]
pub struct SearchIndex {
    docs: Vec<Document>,
    fingerprint: Option<String>,
    rebuilt_at: Option<String>,
}

impl SearchIndex {
    /// New empty index.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of indexed articles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.docs.len()
    }

    /// Whether the index holds no documents.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Counters for diagnostics.
    #[must_use]
    pub fn stats(&self) -> IndexStats {
        IndexStats {
            documents: self.docs.len(),
            rebuilt_at: self.rebuilt_at.clone(),
        }
    }

    /// Drop the index and rebuild it from the library files.
    pub fn rebuild(&mut self, library: &Library) -> Result<usize> {
        let (stored, warnings) = library.read_all();
        for warning in &warnings {
            log::warn!("índice: {warning}");
        }
        self.docs = stored
            .iter()
            .map(|item| Document::from_article(&item.meta, &item.content))
            .collect();
        self.fingerprint = Some(fingerprint(library));
        self.rebuilt_at = Some(crate::time::now_rfc3339());
        Ok(self.docs.len())
    }

    /// Rebuild only when the files changed since the last build.
    pub fn ensure_fresh(&mut self, library: &Library) -> Result<bool> {
        let current = fingerprint(library);
        if self.fingerprint.as_deref() == Some(current.as_str()) {
            return Ok(false);
        }
        self.rebuild(library)?;
        Ok(true)
    }

    /// Insert or replace one article.
    pub fn upsert(&mut self, article: &Article, markdown: &str) {
        let document = Document::from_article(article, markdown);
        match self.docs.iter_mut().find(|doc| doc.id == document.id) {
            Some(slot) => *slot = document,
            None => self.docs.push(document),
        }
        self.rebuilt_at = Some(crate::time::now_rfc3339());
        // The fingerprint no longer describes the files exactly; the next
        // `ensure_fresh` call rebuilds and restores it. Cheap and safe.
        self.fingerprint = None;
    }

    /// Remove one article.
    pub fn remove(&mut self, id: &str) {
        self.docs.retain(|doc| doc.id != id);
        self.fingerprint = None;
    }

    /// Execute a search. Results are ordered by relevance when there is text,
    /// and by `savedAt` (newest first) otherwise.
    #[must_use]
    pub fn search(&self, query: &SearchQuery) -> Vec<SearchHit> {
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
        let limit = if query.limit == 0 { 100 } else { query.limit };

        let mut hits: Vec<SearchHit> = self
            .docs
            .iter()
            .filter(|doc| terms.iter().all(|term| doc.haystack.contains(term)))
            .filter(|doc| wanted_tags.iter().all(|tag| doc.tags.contains(tag)))
            .filter(|doc| query.status.is_none_or(|status| doc.status == status))
            .filter(|doc| {
                query
                    .favorite
                    .is_none_or(|favorite| doc.favorite == favorite)
            })
            .filter(|doc| match (&query.folder, &doc.folder) {
                (None, _) => true,
                (Some(wanted), Some(folder)) => {
                    folder == wanted || folder.starts_with(&format!("{wanted}/"))
                }
                (Some(_), None) => false,
            })
            .filter(|doc| !query.unfiled || doc.folder.is_none())
            .filter(|doc| match &query.domain {
                Some(domain) => &doc.domain == domain,
                None => true,
            })
            .filter(|doc| !(query.hide_archived && doc.status == Status::Archived))
            .map(|doc| SearchHit {
                id: doc.id.clone(),
                title: doc.title.clone(),
                url: doc.url.clone(),
                score: score(&terms, doc),
                snippet: if terms.is_empty() {
                    text::excerpt(&doc.body, 220)
                } else {
                    text::snippet(&doc.body, &terms, 120)
                },
                saved_at: doc.saved_at.clone(),
                status: doc.status,
                tags: doc.tags.clone(),
                favorite: doc.favorite,
                domain: doc.domain.clone(),
                folder: doc.folder.clone(),
                word_count: doc.word_count,
                reading_minutes: text::reading_minutes(doc.word_count),
            })
            .collect();

        if terms.is_empty() {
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
        self.docs.iter().map(|doc| u64::from(doc.word_count)).sum()
    }

    /// Newest `updatedAt` seen, to show "last change" without touching the disk.
    #[must_use]
    pub fn last_update(&self) -> Option<String> {
        self.docs.iter().map(|doc| doc.updated_at.clone()).max()
    }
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
