//! Raindrop.io import and export.
//!
//! Four formats are understood:
//!
//! * **HTML** (Netscape bookmarks) with Raindrop's `TAGS` attribute and `<DD>`
//!   description;
//! * **CSV** with the columns Raindrop exports;
//! * **JSON** from the Raindrop API (`items` + `collections`) and the JSON
//!   bundle written by Open Pocket;
//! * **TXT**, one URL per line.
//!
//! Import is idempotent by normalized URL. Collections are created only when
//! missing, so importing the same file twice does not duplicate the tree.

mod csv;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::TimeZone;
use serde_json::{Value, json};

use crate::collections::{CollectionTree, TRASH_ID, system_collection};
use crate::error::{Error, Result};
use crate::fsutil;
use crate::highlights::{Highlight, HighlightColor, HighlightPosition};
use crate::ids;
use crate::import_export::{ImportSummary, bookmarks_in_html};
use crate::library::Library;
use crate::model::{Article, ArticleKind};
use crate::service::url_key;
use crate::text;
use crate::time;

/// File format accepted by [`read_path`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Html,
    Csv,
    Json,
    Txt,
}

impl Format {
    /// Guess the format from a file extension.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        match path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "html" | "htm" => Some(Format::Html),
            "csv" => Some(Format::Csv),
            "json" => Some(Format::Json),
            "txt" => Some(Format::Txt),
            _ => None,
        }
    }

    /// Human label used by the import dialog.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Format::Html => "HTML de Raindrop o del navegador",
            Format::Csv => "CSV de Raindrop",
            Format::Json => "JSON de Raindrop u Open Pocket",
            Format::Txt => "lista de URLs",
        }
    }
}

/// A collection declared by the imported document.
#[derive(Debug, Clone, Default)]
pub struct RaindropCollection {
    /// Identifier in the source file (`_id` in Raindrop, `c_…` in our export).
    pub external_id: String,
    pub title: String,
    pub parent: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub view: Option<String>,
}

/// One bookmark read from a Raindrop file.
#[derive(Debug, Clone, Default)]
pub struct RaindropBookmark {
    pub url: String,
    pub title: String,
    pub description: String,
    pub notes: String,
    pub tags: Vec<String>,
    /// External collection key, when the format has explicit collections.
    pub collection: Option<String>,
    /// Folder path (`Seguridad/Hacking`), when the format only has folders.
    pub folder: Option<String>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub favorite: bool,
    pub kind: ArticleKind,
    pub cover: Option<String>,
    pub favicon: Option<String>,
    pub highlights: Vec<RaindropHighlight>,
    pub trashed: bool,
    pub broken: bool,
}

/// Highlight as it appears in a Raindrop file.
#[derive(Debug, Clone, Default)]
pub struct RaindropHighlight {
    pub text: String,
    pub note: String,
    pub color: HighlightColor,
    pub created: Option<String>,
    pub position: Option<HighlightPosition>,
}

/// Everything read from one file.
#[derive(Debug, Clone, Default)]
pub struct RaindropDocument {
    pub collections: Vec<RaindropCollection>,
    pub bookmarks: Vec<RaindropBookmark>,
    pub warnings: Vec<String>,
}

/// Counters shown before writing anything.
#[derive(Debug, Clone, Default)]
pub struct ImportPreview {
    pub bookmarks: usize,
    /// Bookmarks not present in the library yet.
    pub new_bookmarks: usize,
    /// Bookmarks already present (matched by normalized URL).
    pub duplicates: usize,
    /// Collections that would exist after the import.
    pub collections: usize,
    /// Distinct tags.
    pub tags: usize,
    pub highlights: usize,
    pub warnings: Vec<String>,
}

impl ImportPreview {
    /// One-line summary for the confirmation dialog.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "{} marcadores ({} nuevos, {} ya existentes), {} colecciones, {} etiquetas, {} highlights",
            self.bookmarks,
            self.new_bookmarks,
            self.duplicates,
            self.collections,
            self.tags,
            self.highlights
        )
    }
}

/// Read a file and auto-detect its format.
pub fn read_path(path: &Path) -> Result<(Format, RaindropDocument)> {
    let format = Format::from_path(path).ok_or_else(|| {
        Error::InvalidArgument(format!(
            "formato de importación no reconocido: {}",
            path.display()
        ))
    })?;
    let content = std::fs::read_to_string(path).map_err(|err| Error::io(path, err))?;
    let document = read_str(&content, format)?;
    Ok((format, document))
}

/// Read an in-memory document.
pub fn read_str(content: &str, format: Format) -> Result<RaindropDocument> {
    match format {
        Format::Html => Ok(read_html(content)),
        Format::Csv => csv::read(content),
        Format::Json => read_json(content),
        Format::Txt => Ok(read_txt(content)),
    }
}

/// Count what an import would do without writing to the library.
#[must_use]
pub fn preview(library: &Library, document: &RaindropDocument) -> ImportPreview {
    let mut existing: BTreeSet<String> = library
        .list()
        .iter()
        .filter_map(|article| url_key(&article.url))
        .collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut tags = BTreeSet::new();
    let mut duplicates = 0usize;
    let mut new_bookmarks = 0usize;
    let mut highlights = 0usize;
    for bookmark in &document.bookmarks {
        let Some(key) = url_key(&bookmark.url) else {
            continue;
        };
        if !seen.insert(key.clone()) || existing.contains(&key) {
            duplicates += 1;
            continue;
        }
        existing.insert(key);
        new_bookmarks += 1;
        tags.extend(bookmark.tags.iter().cloned());
        highlights += bookmark.highlights.len();
    }
    let collections = planned_collections(document);
    ImportPreview {
        bookmarks: document.bookmarks.len(),
        new_bookmarks,
        duplicates,
        collections: collections.len(),
        tags: tags.len(),
        highlights,
        warnings: document.warnings.clone(),
    }
}

/// Import a parsed document. Existing URLs are skipped unless `overwrite`.
pub fn import(
    library: &Library,
    document: &RaindropDocument,
    overwrite: bool,
) -> Result<ImportSummary> {
    let mut summary = ImportSummary::default();
    summary.warnings.extend(document.warnings.iter().cloned());
    let mut tree = CollectionTree::load(library)?;
    let before_collections = tree.len();
    let (collection_ids, paths) = import_collections(&mut tree, document)?;
    tree.save(library)?;

    let mut existing: BTreeMap<String, Article> = library
        .list()
        .into_iter()
        .filter_map(|article| url_key(&article.url).map(|key| (key, article)))
        .collect();

    for bookmark in &document.bookmarks {
        let Some(key) = url_key(&bookmark.url) else {
            summary
                .warnings
                .push(format!("URL inválida ignorada: «{}»", bookmark.url));
            continue;
        };
        let collection_id = bookmark
            .collection
            .as_deref()
            .and_then(|key| collection_ids.get(key).cloned())
            .or_else(|| {
                bookmark
                    .folder
                    .as_deref()
                    .and_then(|path| paths.get(&path.to_lowercase()).cloned())
            });
        let trashed = bookmark.trashed
            || bookmark
                .collection
                .as_deref()
                .is_some_and(|key| key == TRASH_ID)
            || bookmark
                .folder
                .as_deref()
                .is_some_and(|path| system_collection(path) == Some(TRASH_ID));

        if let Some(mut article) = existing.get(&key).cloned() {
            if !overwrite {
                summary.skipped += 1;
                continue;
            }
            apply_bookmark(&mut article, bookmark, collection_id.clone(), trashed, true);
            if let Err(err) = library.save_metadata(&mut article) {
                summary.warnings.push(format!("{}: {err}", bookmark.url));
                continue;
            }
            existing.insert(key, article);
            summary.imported += 1;
        } else {
            let title = if bookmark.title.trim().is_empty() {
                crate::library::fallback_title(&bookmark.url)
            } else {
                bookmark.title.clone()
            };
            let mut article = Article::new(bookmark.url.clone(), title);
            apply_bookmark(&mut article, bookmark, collection_id, trashed, false);
            article.set_tags(
                article
                    .tags
                    .iter()
                    .cloned()
                    .chain(bookmark.tags.iter().cloned())
                    .collect::<Vec<_>>(),
            );
            match library.save_article(&mut article, "", None) {
                Ok(()) => {
                    existing.insert(key, article);
                    summary.imported += 1;
                }
                Err(err) => summary.warnings.push(format!("{}: {err}", bookmark.url)),
            }
        }
        summary.highlights += bookmark.highlights.len();
    }

    summary.collections = tree.len() - before_collections;
    Ok(summary)
}

/// Merge the document's collection tree into `tree`, returning both the mapping
/// from external keys to local ids and from folder paths to local ids.
fn import_collections(
    tree: &mut CollectionTree,
    document: &RaindropDocument,
) -> Result<(BTreeMap<String, String>, BTreeMap<String, String>)> {
    let mut ids = BTreeMap::new();
    let mut paths = BTreeMap::new();

    // Resolve explicit collections in parent-before-child order.
    let mut pending: Vec<&RaindropCollection> = document.collections.iter().collect();
    let mut guard = 0usize;
    while !pending.is_empty() && guard < document.collections.len() + 1 {
        guard += 1;
        let mut next = Vec::new();
        let mut progressed = false;
        for collection in pending {
            if collection.external_id.is_empty() {
                continue;
            }
            let parent_id = collection
                .parent
                .as_deref()
                .and_then(|parent| ids.get(parent).cloned());
            if collection.parent.is_some() && parent_id.is_none() {
                // The parent may appear later in the file; retry next pass.
                next.push(collection);
                continue;
            }
            let parent_path = parent_id
                .as_deref()
                .and_then(|id| tree.path(id).ok())
                .unwrap_or_default();
            let path = if parent_path.is_empty() {
                collection.title.trim().to_string()
            } else {
                format!("{parent_path}/{}", collection.title.trim())
            };
            if path.is_empty() {
                continue;
            }
            let local = tree.ensure_path(&path)?;
            paths.insert(path.to_lowercase(), local.id.clone());
            ids.insert(collection.external_id.clone(), local.id);
            progressed = true;
        }
        if !progressed {
            // Missing parents: attach the remainder to the root.
            for collection in next {
                let local = tree.ensure_path(collection.title.trim())?;
                paths.insert(collection.title.trim().to_lowercase(), local.id.clone());
                ids.insert(collection.external_id.clone(), local.id);
            }
            break;
        }
        pending = next;
    }

    // Folder-only formats.
    for bookmark in &document.bookmarks {
        let Some(folder) = bookmark.folder.as_deref() else {
            continue;
        };
        let cleaned = clean_folder(folder);
        if cleaned.is_empty() {
            continue;
        }
        let local = tree.ensure_path(&cleaned)?;
        paths.insert(cleaned.to_lowercase(), local.id);
    }
    Ok((ids, paths))
}

fn clean_folder(folder: &str) -> String {
    let parts: Vec<&str> = folder
        .split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let mut out = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let is_last = index + 1 == parts.len();
        if is_last && system_collection(part).is_some() {
            continue;
        }
        out.push(*part);
    }
    out.join("/")
}

fn planned_collections(document: &RaindropDocument) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    for collection in &document.collections {
        if !collection.title.trim().is_empty() {
            paths.insert(collection.title.trim().to_string());
        }
    }
    for bookmark in &document.bookmarks {
        let folder = bookmark
            .folder
            .as_deref()
            .map(clean_folder)
            .unwrap_or_default();
        if folder.is_empty() {
            continue;
        }
        let mut prefix = String::new();
        for part in folder.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            paths.insert(prefix.clone());
        }
    }
    paths
}

fn apply_bookmark(
    article: &mut Article,
    bookmark: &RaindropBookmark,
    collection_id: Option<String>,
    trashed: bool,
    existing: bool,
) {
    if !bookmark.title.trim().is_empty() {
        article.title = bookmark.title.trim().to_string();
    }
    if !bookmark.description.trim().is_empty() {
        article.description = bookmark
            .description
            .chars()
            .take(10_000)
            .collect::<String>();
    }
    if !bookmark.notes.trim().is_empty() {
        article.notes = bookmark.notes.clone();
    }
    article.set_tags(
        article
            .tags
            .iter()
            .cloned()
            .chain(bookmark.tags.iter().cloned())
            .collect::<Vec<_>>(),
    );
    if bookmark.favorite {
        article.favorite = true;
    }
    if bookmark.kind != ArticleKind::Link || !existing {
        article.kind = bookmark.kind;
    }
    article.set_collection(collection_id);
    if trashed {
        article.trashed_at = Some(bookmark.created.clone().unwrap_or_else(time::now_rfc3339));
    }
    article.broken = bookmark.broken;
    if let Some(created) = &bookmark.created
        && let Some(stamp) = normalize_timestamp(created)
    {
        article.saved_at = stamp;
    }
    if let Some(updated) = &bookmark.updated
        && let Some(stamp) = normalize_timestamp(updated)
    {
        article.updated_at = stamp;
    }
    if let Some(cover) = &bookmark.cover {
        if crate::assets::valid_relative(cover) {
            article.cover = Some(cover.clone());
        } else if !cover.trim().is_empty() {
            article
                .extra
                .insert("raindropCover".to_string(), Value::String(cover.clone()));
        }
    }
    if let Some(favicon) = &bookmark.favicon
        && crate::assets::valid_relative(favicon)
    {
        article.favicon = Some(favicon.clone());
    }
    for highlight in &bookmark.highlights {
        let mut local = Highlight::with_id(
            ids::new_prefixed("h_", &format!("{}\u{0}{}", highlight.text, article.id)),
            highlight.text.clone(),
            highlight.note.clone(),
            highlight.color,
            highlight
                .created
                .as_deref()
                .and_then(normalize_timestamp)
                .unwrap_or_else(time::now_rfc3339),
        );
        local.position = highlight.position;
        if local.validate().is_ok()
            && !article
                .highlights
                .iter()
                .any(|existing| existing.text == local.text)
        {
            article.highlights.push(local);
        }
    }
}

fn normalize_timestamp(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.chars().all(|c| c.is_ascii_digit()) {
        return value
            .parse::<i64>()
            .ok()
            .and_then(time::utc_from_unix)
            .map(time::rfc3339);
    }
    if let Some(datetime) = time::parse_rfc3339(value) {
        return Some(time::rfc3339(datetime));
    }
    if let Ok(datetime) = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S") {
        return Some(crate::time::rfc3339(
            chrono::Utc.from_utc_datetime(&datetime),
        ));
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|datetime| crate::time::rfc3339(chrono::Utc.from_utc_datetime(&datetime)))
}

// ---------------------------------------------------------------------------
// HTML and TXT readers
// ---------------------------------------------------------------------------

fn read_html(content: &str) -> RaindropDocument {
    let mut document = RaindropDocument::default();
    for entry in bookmarks_in_html(content) {
        let folder = entry.folder.join("/");
        let trashed = system_collection(&folder) == Some(TRASH_ID);
        let kind = ArticleKind::infer(&entry.url);
        document.bookmarks.push(RaindropBookmark {
            url: entry.url,
            title: entry.title,
            description: entry.description,
            tags: entry.tags,
            collection: None,
            folder: Some(folder),
            created: entry.added_at.map(|seconds| seconds.to_string()),
            updated: entry.modified_at.map(|seconds| seconds.to_string()),
            kind,
            trashed,
            ..RaindropBookmark::default()
        });
    }
    document
}

fn read_txt(content: &str) -> RaindropDocument {
    let mut document = RaindropDocument::default();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(url) = parse_any_url(line) else {
            document
                .warnings
                .push(format!("línea ignorada (no es una URL): «{line}»"));
            continue;
        };
        document.bookmarks.push(RaindropBookmark {
            title: crate::library::fallback_title(&url),
            kind: ArticleKind::infer(&url),
            url,
            ..RaindropBookmark::default()
        });
    }
    document
}

pub(crate) fn parse_any_url(value: &str) -> Option<String> {
    let value = value.trim();
    let candidate = if value.contains("://") {
        value.to_string()
    } else {
        format!("https://{value}")
    };
    let parsed = url::Url::parse(&candidate).ok()?;
    matches!(parsed.scheme(), "http" | "https").then(|| parsed.to_string())
}

// ---------------------------------------------------------------------------
// JSON reader
// ---------------------------------------------------------------------------

fn read_json(content: &str) -> Result<RaindropDocument> {
    let value: Value = serde_json::from_str(content)
        .map_err(|err| Error::InvalidArgument(format!("JSON de importación inválido: {err}")))?;
    let mut document = RaindropDocument::default();
    let (items, collections) = if let Some(array) = value.as_array() {
        (array.clone(), Vec::new())
    } else if let Some(object) = value.as_object() {
        let collections = object
            .get("collections")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let items = object
            .get("items")
            .or_else(|| object.get("raindrops"))
            .or_else(|| object.get("bookmarks"))
            .or_else(|| object.get("articles"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_else(|| {
                if object.contains_key("link") || object.contains_key("url") {
                    vec![value.clone()]
                } else {
                    Vec::new()
                }
            });
        (items, collections)
    } else {
        return Err(Error::InvalidArgument(
            "el JSON no contiene marcadores".to_string(),
        ));
    };

    for collection in collections {
        if let Some(parsed) = parse_collection(&collection) {
            document.collections.push(parsed);
        }
    }
    for item in items {
        if let Some(bookmark) = parse_bookmark(&item) {
            document.bookmarks.push(bookmark);
        } else {
            document
                .warnings
                .push("marcador sin URL ignorado".to_string());
        }
    }
    Ok(document)
}

fn parse_collection(value: &Value) -> Option<RaindropCollection> {
    let object = value.as_object()?;
    let external_id = string_field(object, &["_id", "id", "collectionId", "key"])?;
    let title = string_field(object, &["title", "name"])?;
    let parent = object
        .get("parentId")
        .or_else(|| object.get("parent"))
        .and_then(reference_key);
    Some(RaindropCollection {
        external_id,
        title,
        parent,
        icon: string_field(object, &["icon"]),
        color: string_field(object, &["color"]),
        view: string_field(object, &["view"]),
    })
}

fn parse_bookmark(value: &Value) -> Option<RaindropBookmark> {
    let object = value.as_object()?;
    // Open Pocket bundles wrap the article in `article`.
    if let Some(article) = object.get("article").and_then(Value::as_object) {
        return parse_article_object(article);
    }
    let url = string_field(object, &["link", "url", "href"])?;
    let url = parse_any_url(&url)?;
    let collection = object
        .get("collection")
        .and_then(reference_key)
        .or_else(|| object.get("collectionId").and_then(reference_key));
    let folder = string_field(object, &["folder", "collectionPath"]);
    let mut trashed = object
        .get("trashed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if collection.as_deref() == Some(TRASH_ID) {
        trashed = true;
    }
    if object
        .get("trashedAt")
        .is_some_and(|value| !value.is_null())
    {
        trashed = true;
    }
    let mut tags = object.get("tags").map(parse_tags).unwrap_or_default();
    tags = text::normalize_tags(tags);
    let highlights = object
        .get("highlights")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_highlight).collect())
        .unwrap_or_default();
    let inferred_kind = ArticleKind::infer(&url);
    Some(RaindropBookmark {
        url,
        title: string_field(object, &["title"]).unwrap_or_default(),
        description: string_field(object, &["excerpt", "description"]).unwrap_or_default(),
        notes: string_field(object, &["note", "notes"]).unwrap_or_default(),
        tags,
        collection,
        folder,
        created: string_field(object, &["created", "createdAt", "savedAt"]),
        updated: string_field(object, &["lastUpdate", "updatedAt", "modified"]),
        favorite: object
            .get("favorite")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        kind: string_field(object, &["type"])
            .and_then(|kind| ArticleKind::parse(&kind))
            .unwrap_or(inferred_kind),
        cover: string_field(object, &["cover"]),
        favicon: string_field(object, &["favicon"]),
        highlights,
        trashed,
        broken: object
            .get("broken")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn parse_article_object(object: &serde_json::Map<String, Value>) -> Option<RaindropBookmark> {
    let url = string_field(object, &["url", "link"])?;
    let collection = object
        .get("collectionId")
        .and_then(reference_key)
        .or_else(|| object.get("collection").and_then(reference_key));
    let highlights = object
        .get("highlights")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_highlight).collect())
        .unwrap_or_default();
    Some(RaindropBookmark {
        url: parse_any_url(&url)?,
        title: string_field(object, &["title"]).unwrap_or_default(),
        description: string_field(object, &["description", "excerpt"]).unwrap_or_default(),
        notes: string_field(object, &["notes", "note"]).unwrap_or_default(),
        tags: object.get("tags").map(parse_tags).unwrap_or_default(),
        collection,
        folder: string_field(object, &["folder"]),
        created: string_field(object, &["savedAt", "created"]),
        updated: string_field(object, &["updatedAt", "lastUpdate"]),
        favorite: object
            .get("favorite")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        kind: string_field(object, &["type"])
            .and_then(|kind| ArticleKind::parse(&kind))
            .unwrap_or_else(|| ArticleKind::infer(&url)),
        cover: string_field(object, &["cover"]),
        favicon: string_field(object, &["favicon"]),
        highlights,
        trashed: object
            .get("trashedAt")
            .is_some_and(|value| !value.is_null()),
        broken: object
            .get("broken")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn parse_highlight(value: &Value) -> Option<RaindropHighlight> {
    let object = value.as_object()?;
    let text = string_field(object, &["text", "quote"])?;
    if text.trim().is_empty() {
        return None;
    }
    let position = object.get("position").and_then(|position| {
        let object = position.as_object()?;
        Some(HighlightPosition {
            start: usize::try_from(object.get("start")?.as_u64()?).ok()?,
            end: usize::try_from(object.get("end")?.as_u64()?).ok()?,
        })
    });
    Some(RaindropHighlight {
        text,
        note: string_field(object, &["note"]).unwrap_or_default(),
        color: string_field(object, &["color"])
            .map(|color| HighlightColor::parse(&color))
            .unwrap_or_default(),
        created: string_field(object, &["created", "createdAt"]),
        position,
    })
}

fn parse_tags(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        Value::String(text) => text
            .split([',', ';'])
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn string_field(object: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = object.get(*key) {
            match value {
                Value::String(text) => return Some(text.clone()),
                Value::Number(number) => return Some(number.to_string()),
                _ => {}
            }
        }
    }
    None
}

fn reference_key(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Object(object) => object
            .get("$id")
            .or_else(|| object.get("id"))
            .or_else(|| object.get("_id"))
            .and_then(reference_key),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

/// Write a Raindrop-compatible JSON document (`items` + `collections`).
pub fn export_json(
    library: &Library,
    destination: &Path,
) -> Result<crate::import_export::ExportSummary> {
    let tree = CollectionTree::load(library).unwrap_or_default();
    let articles = library.list();
    let items: Vec<Value> = articles
        .iter()
        .map(|article| {
            let collection = article
                .collection_id
                .as_deref()
                .map(|id| json!({ "$id": id }));
            json!({
                "_id": article.id,
                "link": article.url,
                "title": article.display_title(),
                "excerpt": article.description,
                "note": article.notes,
                "tags": article.tags,
                "collection": collection,
                "folder": article.collection_id.as_deref().and_then(|id| tree.path(id).ok()),
                "created": article.saved_at,
                "lastUpdate": article.updated_at,
                "type": article.kind.as_str(),
                "cover": article.cover,
                "favicon": article.favicon,
                "favorite": article.favorite,
                "trashed": article.is_trashed(),
                "trashedAt": article.trashed_at,
                "broken": article.broken,
                "highlights": article.highlights.iter().map(highlight_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    let collections: Vec<Value> = tree
        .all()
        .iter()
        .map(|collection| {
            json!({
                "_id": collection.id,
                "title": collection.title,
                "parent": collection.parent_id.as_deref().map(|id| json!({ "$id": id })),
                "sort": collection.sort,
                "icon": collection.icon,
                "color": collection.color,
                "view": collection.view.as_str(),
                "created": collection.created_at,
                "lastUpdate": collection.updated_at,
            })
        })
        .collect();
    let document = json!({
        "schemaVersion": 2,
        "generator": format!("open-pocket/{}", crate::VERSION),
        "exportedAt": time::now_rfc3339(),
        "items": items,
        "collections": collections,
    });
    fsutil::write_json_pretty(destination, &document)?;
    Ok(crate::import_export::ExportSummary {
        articles: articles.len(),
        destination: destination.to_path_buf(),
        collections: tree.len(),
        highlights: articles.iter().map(Article::highlight_count).sum(),
    })
}

fn highlight_json(highlight: &Highlight) -> Value {
    json!({
        "_id": highlight.id,
        "text": highlight.text,
        "note": highlight.note,
        "color": highlight.color.as_str(),
        "created": highlight.created_at,
        "lastUpdate": highlight.updated_at,
        "position": highlight.position,
    })
}

/// Write the Raindrop CSV columns.
pub fn export_csv(
    library: &Library,
    destination: &Path,
) -> Result<crate::import_export::ExportSummary> {
    let tree = CollectionTree::load(library).unwrap_or_default();
    let articles: Vec<Article> = library
        .list()
        .into_iter()
        .filter(|article| !article.is_trashed())
        .collect();
    let mut out = String::from("id,title,note,excerpt,url,folder,tags,created,cover,highlights\n");
    for article in &articles {
        let folder = article
            .collection_id
            .as_deref()
            .and_then(|id| tree.path(id).ok())
            .unwrap_or_default();
        let highlights = serde_json::to_string(
            &article
                .highlights
                .iter()
                .map(highlight_json)
                .collect::<Vec<_>>(),
        )
        .unwrap_or_else(|_| "[]".to_string());
        let row = [
            article.id.clone(),
            article.display_title().to_string(),
            article.notes.clone(),
            article.description.clone(),
            article.url.clone(),
            folder,
            article.tags.join(","),
            article.saved_at.clone(),
            article.cover.clone().unwrap_or_default(),
            highlights,
        ];
        out.push_str(
            &row.iter()
                .map(|value| csv_escape(value))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    fsutil::write_atomic(destination, out.as_bytes())?;
    Ok(crate::import_export::ExportSummary {
        articles: articles.len(),
        destination: destination.to_path_buf(),
        collections: tree.len(),
        highlights: articles.iter().map(Article::highlight_count).sum(),
    })
}

/// Write one URL per line (active bookmarks only).
pub fn export_txt(
    library: &Library,
    destination: &Path,
) -> Result<crate::import_export::ExportSummary> {
    let articles: Vec<Article> = library
        .list()
        .into_iter()
        .filter(|article| !article.is_trashed())
        .collect();
    let mut out = String::new();
    for article in &articles {
        out.push_str(&article.url);
        out.push('\n');
    }
    fsutil::write_atomic(destination, out.as_bytes())?;
    Ok(crate::import_export::ExportSummary {
        articles: articles.len(),
        destination: destination.to_path_buf(),
        collections: 0,
        highlights: articles.iter().map(Article::highlight_count).sum(),
    })
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        (dir, library)
    }

    const CSV: &str = r#"id,title,note,excerpt,url,folder,tags,created,cover,highlights
1,"Rust, el lenguaje",nota,Una descripción,https://example.com/rust,Desarrollo/Rust,"rust,sistemas",2025-01-02T03:04:05Z,,"[{""id"":""h_1"",""text"":""seguro"",""color"":""green""}]"
2,Café,,,https://example.com/cafe,Seguridad/Hacking,lectura,2025-02-03T00:00:00Z,,
"#;

    const HTML: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
<DT><H3>Seguridad</H3>
<DL><p>
<DT><H3>Hacking</H3>
<DL><p>
<DT><A HREF="https://example.com/htb" ADD_DATE="1700000000" TAGS="rust,ctf">HTB</A>
<DD>Una guía de hacking
</DL><p>
</DL><p>
<DT><H3>Papelera</H3>
<DL><p>
<DT><A HREF="https://example.com/viejo">Viejo</A>
</DL><p>
</DL>
"#;

    #[test]
    fn reads_csv_with_collections_tags_and_highlights() {
        let document = read_str(CSV, Format::Csv).unwrap();
        assert_eq!(document.bookmarks.len(), 2);
        let first = &document.bookmarks[0];
        assert_eq!(first.title, "Rust, el lenguaje");
        assert_eq!(first.description, "Una descripción");
        assert_eq!(first.folder.as_deref(), Some("Desarrollo/Rust"));
        assert_eq!(first.tags, vec!["rust", "sistemas"]);
        assert_eq!(first.highlights.len(), 1);
        assert_eq!(first.highlights[0].text, "seguro");
        assert_eq!(first.created.as_deref(), Some("2025-01-02T03:04:05Z"));
    }

    #[test]
    fn imports_html_folders_and_trash() {
        let document = read_str(HTML, Format::Html).unwrap();
        assert_eq!(document.bookmarks.len(), 2);
        assert_eq!(
            document.bookmarks[0].folder.as_deref(),
            Some("Seguridad/Hacking")
        );
        assert_eq!(document.bookmarks[0].tags, vec!["rust", "ctf"]);
        assert_eq!(document.bookmarks[0].description, "Una guía de hacking");
        assert!(document.bookmarks[1].trashed);
    }

    #[test]
    fn json_round_trip_keeps_collections_and_highlights() {
        let (dir, library) = library();
        let mut tree = CollectionTree::load(&library).unwrap();
        let dev = tree.ensure_path("Desarrollo/Rust").unwrap();
        tree.save(&library).unwrap();

        let mut article = Article::new("https://example.com/rust", "Rust");
        article.collection_id = Some(dev.id.clone());
        article.description = "descripción".into();
        article.tags = vec!["rust".into()];
        article
            .add_highlight(Highlight::new("seguro", "nota", HighlightColor::Green))
            .unwrap();
        library.save_article(&mut article, "", None).unwrap();

        let path = dir.path().join("raindrop.json");
        export_json(&library, &path).unwrap();
        let (_, document) = read_path(&path).unwrap();
        assert_eq!(document.bookmarks.len(), 1);
        assert_eq!(document.collections.len(), 2);
        assert_eq!(document.bookmarks[0].description, "descripción");
        assert_eq!(document.bookmarks[0].highlights.len(), 1);

        let target_dir = tempfile::tempdir().unwrap();
        let target = Library::create(target_dir.path().join("dest")).unwrap();
        let summary = import(&target, &document, false).unwrap();
        assert_eq!(summary.imported, 1);
        assert_eq!(summary.highlights, 1);
        assert_eq!(summary.collections, 2);
        let imported = target.list().pop().unwrap();
        assert_eq!(imported.description, "descripción");
        assert_eq!(imported.highlights.len(), 1);
        assert_eq!(
            CollectionTree::load(&target)
                .unwrap()
                .path(imported.collection_id.as_deref().unwrap())
                .unwrap(),
            "Desarrollo/Rust"
        );
    }

    #[test]
    fn csv_round_trip_is_lossless_for_the_columns() {
        let (dir, library) = library();
        let mut article = Article::new("https://example.com/a,b", "Título, con coma");
        article.description = "descripción, con coma".into();
        article.notes = "nota\ncon salto".into();
        article.tags = vec!["uno".into(), "dos".into()];
        library.save_article(&mut article, "", None).unwrap();
        let path = dir.path().join("export.csv");
        export_csv(&library, &path).unwrap();
        let (_, document) = read_path(&path).unwrap();
        assert_eq!(document.bookmarks.len(), 1);
        assert_eq!(document.bookmarks[0].title, article.title);
        assert_eq!(document.bookmarks[0].description, article.description);
        assert_eq!(document.bookmarks[0].notes, article.notes);
        assert_eq!(document.bookmarks[0].tags, article.tags);
    }

    #[test]
    fn import_is_idempotent_by_url() {
        let (_dir, library) = library();
        let document = read_str(HTML, Format::Html).unwrap();
        let first = import(&library, &document, false).unwrap();
        assert_eq!(first.imported, 2);
        let second = import(&library, &document, false).unwrap();
        assert_eq!(second.imported, 0);
        assert_eq!(second.skipped, 2);
        assert_eq!(library.list().len(), 2);
    }

    #[test]
    fn shared_fixtures_are_readable() {
        let csv = read_str(
            include_str!("../../../../shared/fixtures/raindrop-export.csv"),
            Format::Csv,
        )
        .unwrap();
        assert_eq!(csv.bookmarks.len(), 4);
        assert_eq!(csv.bookmarks[0].highlights.len(), 1);
        assert_eq!(csv.bookmarks[0].folder.as_deref(), Some("Desarrollo/Rust"));

        let html = read_str(
            include_str!("../../../../shared/fixtures/raindrop-export.html"),
            Format::Html,
        )
        .unwrap();
        assert_eq!(html.bookmarks.len(), 5);
        assert_eq!(html.bookmarks[0].tags, vec!["rust", "sistemas", "memoria"]);
        assert!(html.bookmarks[4].trashed);

        let json = read_str(
            include_str!("../../../../shared/fixtures/raindrop-export.json"),
            Format::Json,
        )
        .unwrap();
        assert_eq!(json.bookmarks.len(), 4);
        assert_eq!(json.collections.len(), 4);
        assert_eq!(json.bookmarks[0].highlights.len(), 1);
        assert!(json.bookmarks[3].trashed);
        assert_eq!(json.bookmarks[0].kind, ArticleKind::Article);
    }

    #[test]
    fn shared_json_fixture_imports_and_exports() {
        let (dir, library) = library();
        let document = read_str(
            include_str!("../../../../shared/fixtures/raindrop-export.json"),
            Format::Json,
        )
        .unwrap();
        let summary = import(&library, &document, false).unwrap();
        assert_eq!(summary.imported, 4);
        assert_eq!(summary.highlights, 1);
        assert_eq!(summary.collections, 4);

        let json_path = dir.path().join("out.json");
        export_json(&library, &json_path).unwrap();
        let (_, exported) = read_path(&json_path).unwrap();
        assert_eq!(exported.bookmarks.len(), 4);
        assert_eq!(exported.collections.len(), 4);

        let target_dir = tempfile::tempdir().unwrap();
        let target = Library::create(target_dir.path().join("dest")).unwrap();
        let again = import(&target, &exported, false).unwrap();
        assert_eq!(again.imported, 4);
        assert_eq!(target.list().len(), 4);
    }

    #[test]
    fn preview_does_not_write() {
        let (dir, library) = library();
        let document = read_str(CSV, Format::Csv).unwrap();
        let before = library.list().len();
        let preview = preview(&library, &document);
        assert_eq!(preview.bookmarks, 2);
        assert_eq!(preview.new_bookmarks, 2);
        assert_eq!(library.list().len(), before);
        assert!(!dir.path().join("lib/collections.json").is_dir());
    }
}
