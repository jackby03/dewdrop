//! Import and export.
//!
//! Three interchange formats are supported:
//!
//! * the **portable folder** (copy of `articles/` + `library.json`), which is the
//!   documented on-disk format itself;
//! * a **single JSON bundle** with metadata and readable copies, for backups and
//!   migrations;
//! * **Netscape bookmarks HTML** (`.html`), readable by every browser, for
//!   importing an existing read-later list and for exporting links.
//!
//! Nothing here depends on the application database: exports are self-contained
//! and imports rebuild everything from the files.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::collections::Collection;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::library::{
    ARTICLES_DIR, CONTENT_FILE, LIBRARY_FILE, Library, META_FILE, ORIGINAL_HTML_FILE,
};
use crate::model::Article;
use crate::service::url_key;
use crate::text;
use crate::time;
use crate::{LIBRARY_SCHEMA_VERSION, VERSION};

/// One article inside a JSON bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleArticle {
    pub article: Article,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub original_html: Option<String>,
}

/// Self-contained JSON backup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub schema_version: u32,
    pub exported_at: String,
    pub generator: String,
    #[serde(default)]
    pub library_name: Option<String>,
    /// Collection tree, so a JSON backup keeps the Raindrop hierarchy.
    #[serde(default)]
    pub collections: Vec<Collection>,
    pub articles: Vec<BundleArticle>,
}

/// Counters returned by the export functions.
#[derive(Debug, Clone, Default)]
pub struct ExportSummary {
    pub articles: usize,
    pub destination: PathBuf,
    pub collections: usize,
    pub highlights: usize,
}

/// Counters returned by the import functions.
#[derive(Debug, Clone, Default)]
pub struct ImportSummary {
    pub imported: usize,
    pub skipped: usize,
    pub collections: usize,
    pub highlights: usize,
    pub warnings: Vec<String>,
}

/// Write a single-file JSON backup.
pub fn export_json(
    library: &Library,
    destination: &Path,
    include_html: bool,
) -> Result<ExportSummary> {
    let (stored, warnings) = library.read_all();
    for warning in warnings {
        log::warn!("exportación: {warning}");
    }

    let mut articles = Vec::with_capacity(stored.len());
    let mut highlights = 0usize;
    for item in stored {
        highlights += item.meta.highlight_count();
        let original_html = if include_html {
            library.read_original_html(&item.meta.id).unwrap_or(None)
        } else {
            None
        };
        articles.push(BundleArticle {
            article: item.meta,
            content: item.content,
            original_html,
        });
    }

    let tree = crate::collections::CollectionTree::load(library).unwrap_or_default();
    let bundle = Bundle {
        schema_version: LIBRARY_SCHEMA_VERSION,
        exported_at: time::now_rfc3339(),
        generator: format!("open-pocket/{VERSION}"),
        library_name: Some(library.display_name()),
        collections: tree.all().to_vec(),
        articles,
    };
    let summary = ExportSummary {
        articles: bundle.articles.len(),
        destination: destination.to_path_buf(),
        collections: bundle.collections.len(),
        highlights,
    };
    fsutil::write_json_pretty(destination, &bundle)?;
    Ok(summary)
}

/// Read a JSON bundle into memory.
pub fn read_bundle(path: &Path) -> Result<Bundle> {
    let bundle: Bundle = fsutil::read_json(path)?;
    if bundle.schema_version > LIBRARY_SCHEMA_VERSION {
        return Err(Error::Unsupported(format!(
            "el archivo usa el esquema v{}, más nuevo que esta versión de Open Pocket (v{})",
            bundle.schema_version, LIBRARY_SCHEMA_VERSION
        )));
    }
    Ok(bundle)
}

/// Import a JSON bundle. Existing articles are skipped unless `overwrite`.
pub fn import_json(library: &Library, path: &Path, overwrite: bool) -> Result<ImportSummary> {
    let mut bundle = read_bundle(path)?;
    let mut summary = ImportSummary {
        collections: import_collections(library, &bundle.collections)?,
        ..ImportSummary::default()
    };
    let known: std::collections::BTreeSet<String> =
        crate::collections::CollectionTree::load(library)?
            .all()
            .iter()
            .map(|collection| collection.id.clone())
            .collect();
    for entry in &mut bundle.articles {
        summary.highlights += entry.article.highlight_count();
        if let Some(id) = entry.article.collection_id.clone()
            && !known.contains(&id)
        {
            summary.warnings.push(format!(
                "{}: colección «{id}» no encontrada; el marcador pasa a Sin clasificar",
                entry.article.id
            ));
            entry.article.collection_id = None;
        }
        let url = entry.article.url.clone();
        match insert(library, entry.clone(), overwrite) {
            Ok(Inserted::Imported) => summary.imported += 1,
            Ok(Inserted::Skipped) => summary.skipped += 1,
            Err(err) => summary.warnings.push(format!("{url}: {err}")),
        }
    }
    Ok(summary)
}

/// Merge a collection list into the target library, preserving ids when they do
/// not collide. Returns how many collections were added.
pub fn import_collections(library: &Library, collections: &[Collection]) -> Result<usize> {
    if collections.is_empty() {
        return Ok(0);
    }
    let mut tree = crate::collections::CollectionTree::load(library)?;
    let before = tree.len();
    // Add parents before children in a bounded number of passes.
    let mut pending: Vec<&Collection> = collections.iter().collect();
    while !pending.is_empty() {
        let mut progressed = false;
        let mut next = Vec::new();
        for collection in pending {
            if tree.contains(&collection.id) {
                continue;
            }
            if let Some(parent) = &collection.parent_id
                && !tree.contains(parent)
            {
                next.push(collection);
                continue;
            }
            tree.insert(collection.clone())?;
            progressed = true;
        }
        if !progressed {
            // Orphaned children: attach them to the root so no data is lost.
            for collection in next {
                let mut orphan = collection.clone();
                orphan.parent_id = None;
                orphan.title = format!("{} ({})", orphan.title, orphan.id);
                tree.insert(orphan)?;
            }
            break;
        }
        pending = next;
    }
    let added = tree.len().saturating_sub(before);
    tree.save(library)?;
    Ok(added)
}

/// Copy the portable structure into `destination` (an existing library or a new
/// folder). Files are copied verbatim, so the result opens without Open Pocket.
pub fn export_directory(
    library: &Library,
    destination: &Path,
    include_html: bool,
) -> Result<ExportSummary> {
    fsutil::ensure_dir(&destination.join(ARTICLES_DIR))?;
    if !destination.join(LIBRARY_FILE).is_file() {
        fsutil::copy_file(&library.meta_path(), &destination.join(LIBRARY_FILE))?;
    }
    if library.collections_path().is_file() {
        fsutil::copy_file(
            &library.collections_path(),
            &destination.join(crate::library::COLLECTIONS_FILE),
        )?;
    }
    copy_assets(library.root(), destination)?;

    let (stored, warnings) = library.read_all();
    for warning in warnings {
        log::warn!("exportación: {warning}");
    }

    let mut count = 0usize;
    let mut highlights = 0usize;
    for item in &stored {
        let id = &item.meta.id;
        highlights += item.meta.highlight_count();
        let target = destination.join(ARTICLES_DIR).join(id);
        fsutil::ensure_dir(&target)?;
        fsutil::write_json_pretty(&target.join(META_FILE), &item.meta)?;
        fsutil::write_atomic(&target.join(CONTENT_FILE), item.content.as_bytes())?;
        if include_html && let Some(html) = library.read_original_html(id)? {
            fsutil::write_atomic(&target.join(ORIGINAL_HTML_FILE), html.as_bytes())?;
        } else {
            fsutil::remove_if_exists(&target.join(ORIGINAL_HTML_FILE))?;
        }
        count += 1;
    }

    Ok(ExportSummary {
        articles: count,
        destination: destination.to_path_buf(),
        collections: crate::collections::CollectionTree::load(library)
            .map(|tree| tree.len())
            .unwrap_or(0),
        highlights,
    })
}

/// Import a directory produced by [`export_directory`] (or a synced library).
pub fn import_directory(
    library: &Library,
    source: &Path,
    overwrite: bool,
) -> Result<ImportSummary> {
    let articles_dir = source.join(ARTICLES_DIR);
    if !articles_dir.is_dir() {
        return Err(Error::NotALibrary {
            path: source.to_path_buf(),
        });
    }
    let mut summary = ImportSummary::default();
    let source_collections = source.join(crate::library::COLLECTIONS_FILE);
    if source_collections.is_file() {
        let collections: Vec<Collection> =
            match fsutil::read_json::<serde_json::Value>(&source_collections) {
                Ok(value) => {
                    serde_json::from_value(value.get("collections").cloned().unwrap_or_default())
                        .unwrap_or_default()
                }
                Err(err) => {
                    summary
                        .warnings
                        .push(format!("{}: {err}", source_collections.display()));
                    Vec::new()
                }
            };
        summary.collections = import_collections(library, &collections)?;
    }
    copy_assets(source, library.root())?;
    let entries = std::fs::read_dir(&articles_dir).map_err(|err| Error::io(&articles_dir, err))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let meta_path = path.join(META_FILE);
        if !meta_path.is_file() {
            continue;
        }
        let article: Article = match fsutil::read_json(&meta_path) {
            Ok(article) => article,
            Err(err) => {
                summary.warnings.push(format!("{}: {err}", path.display()));
                continue;
            }
        };
        let content = std::fs::read_to_string(path.join(CONTENT_FILE)).unwrap_or_default();
        let original_html = std::fs::read_to_string(path.join(ORIGINAL_HTML_FILE)).ok();
        summary.highlights += article.highlight_count();
        let bundle_article = BundleArticle {
            article,
            content,
            original_html,
        };
        match insert(library, bundle_article, overwrite) {
            Ok(Inserted::Imported) => summary.imported += 1,
            Ok(Inserted::Skipped) => summary.skipped += 1,
            Err(err) => summary.warnings.push(err.to_string()),
        }
    }
    Ok(summary)
}

/// Create a full on-disk backup of the library (`library.json`, `collections.json`,
/// `articles/` including `original.html`, and `assets/`).
///
/// When `destination` is `None`, writes a timestamped folder under
/// `.open-pocket/backups/library-<UTC>`.
pub fn backup_library(library: &Library, destination: Option<&Path>) -> Result<ExportSummary> {
    let target = match destination {
        Some(path) => path.to_path_buf(),
        None => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            library
                .root()
                .join(".open-pocket")
                .join(crate::migrate::BACKUP_DIR)
                .join(format!("library-{stamp}"))
        }
    };
    export_directory(library, &target, true)
}

/// Restore a full library backup created by [`backup_library`] (or
/// [`export_directory`]), replacing `library.json`, `collections.json`,
/// `articles/`, and `assets/` with the backup's contents.
pub fn restore_backup(library: &Library, source: &Path) -> Result<ImportSummary> {
    if !source.join(ARTICLES_DIR).is_dir() || !source.join(LIBRARY_FILE).is_file() {
        return Err(Error::NotALibrary {
            path: source.to_path_buf(),
        });
    }

    fsutil::copy_file(&source.join(LIBRARY_FILE), &library.meta_path())?;

    let source_collections = source.join(crate::library::COLLECTIONS_FILE);
    if source_collections.is_file() {
        fsutil::copy_file(&source_collections, &library.collections_path())?;
    } else {
        fsutil::remove_if_exists(&library.collections_path())?;
    }

    let articles_dir = library.articles_dir();
    if articles_dir.is_dir() {
        std::fs::remove_dir_all(&articles_dir).map_err(|err| Error::io(&articles_dir, err))?;
    }
    fsutil::ensure_dir(&articles_dir)?;

    let assets_dir = library.root().join("assets");
    if assets_dir.is_dir() {
        std::fs::remove_dir_all(&assets_dir).map_err(|err| Error::io(&assets_dir, err))?;
    }

    import_directory(library, source, true)
}

/// Export every bookmark as a Netscape bookmarks file.
///
/// This is the format Chrome, Edge, Brave and Firefox import from their
/// "Import bookmarks → HTML file" dialog. Bookmarks are grouped in folders by
/// their first tag so the browser shows a tidy tree.
pub fn export_bookmarks_html(library: &Library, destination: &Path) -> Result<ExportSummary> {
    let articles = library.list();
    let now = time::now().timestamp();
    let tree = crate::collections::CollectionTree::load(library).unwrap_or_default();

    let mut html = String::new();
    html.push_str("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n");
    html.push_str("<!-- This is an automatically generated file.\n");
    html.push_str("     It will be read and overwritten.\n");
    html.push_str("     DO NOT EDIT! -->\n");
    html.push_str("<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n");
    html.push_str("<TITLE>Bookmarks</TITLE>\n");
    html.push_str("<H1>Bookmarks</H1>\n");
    html.push_str("<DL><p>\n");

    let mut groups: std::collections::BTreeMap<Option<String>, Vec<&Article>> =
        std::collections::BTreeMap::new();
    if tree.is_empty() {
        // v1 libraries have no collection tree: keep grouping by first tag so a
        // browser round trip still produces a tidy file.
        for article in &articles {
            let group = article
                .tags
                .first()
                .cloned()
                .unwrap_or_else(|| "Open Pocket".to_string());
            groups.entry(Some(group)).or_default().push(article);
        }
        for (group, items) in &groups {
            write_folder_header(&mut html, 1, group.as_deref().unwrap_or("Open Pocket"), now);
            for article in items {
                write_html_bookmark(&mut html, 2, article, now);
            }
            html.push_str("    </DL><p>\n");
        }
    } else {
        for article in &articles {
            let key = if article.is_trashed() {
                None
            } else {
                Some(article.collection_id.clone().unwrap_or_default())
            };
            groups.entry(key).or_default().push(article);
        }
        for root in tree.roots() {
            write_collection_group(&mut html, &tree, root.id.as_str(), &groups, 1, now);
        }
        // Unsorted (no collection) and trash are system views, not tree nodes.
        if let Some(items) = groups.get(&None) {
            write_folder_header(&mut html, 1, "Papelera", now);
            for article in items {
                write_html_bookmark(&mut html, 2, article, now);
            }
            html.push_str("    </DL><p>\n");
        }
        if let Some(items) = groups.get(&Some(String::new())) {
            write_folder_header(&mut html, 1, "Sin clasificar", now);
            for article in items {
                write_html_bookmark(&mut html, 2, article, now);
            }
            html.push_str("    </DL><p>\n");
        }
        // Bookmarks whose collection disappeared go to Unsorted.
        let known: std::collections::BTreeSet<&str> =
            tree.all().iter().map(|c| c.id.as_str()).collect();
        let mut orphans = Vec::new();
        for (id, items) in &groups {
            if let Some(id) = id
                && !id.is_empty()
                && !known.contains(id.as_str())
            {
                orphans.extend(items.iter().copied());
            }
        }
        if !orphans.is_empty() {
            write_folder_header(&mut html, 1, "Sin clasificar", now);
            for article in orphans {
                write_html_bookmark(&mut html, 2, article, now);
            }
            html.push_str("    </DL><p>\n");
        }
    }
    html.push_str("</DL><p>\n");

    fsutil::write_atomic(destination, html.as_bytes())?;
    Ok(ExportSummary {
        articles: articles.len(),
        destination: destination.to_path_buf(),
        collections: tree.len(),
        highlights: articles.iter().map(Article::highlight_count).sum(),
    })
}

fn write_collection_group(
    html: &mut String,
    tree: &crate::collections::CollectionTree,
    id: &str,
    groups: &std::collections::BTreeMap<Option<String>, Vec<&Article>>,
    depth: usize,
    now: i64,
) {
    let Some(collection) = tree.get(id) else {
        return;
    };
    write_folder_header(html, depth, &collection.title, now);
    if let Some(items) = groups.get(&Some(id.to_string())) {
        for article in items {
            write_html_bookmark(html, depth + 1, article, now);
        }
    }
    for child in tree.children(Some(id)) {
        write_collection_group(html, tree, &child.id, groups, depth + 1, now);
    }
    for _ in 0..depth {
        html.push_str("    ");
    }
    html.push_str("</DL><p>\n");
}

fn write_folder_header(html: &mut String, depth: usize, title: &str, now: i64) {
    for _ in 0..depth {
        html.push_str("    ");
    }
    html.push_str(&format!(
        "<DT><H3 ADD_DATE=\"{now}\" LAST_MODIFIED=\"{now}\">{}</H3>\n",
        escape_html(title)
    ));
    for _ in 0..depth {
        html.push_str("    ");
    }
    html.push_str("<DL><p>\n");
}

fn write_html_bookmark(html: &mut String, depth: usize, article: &Article, now: i64) {
    let indent = "    ".repeat(depth);
    let title = escape_html(article.display_title());
    let url = escape_html(&article.url);
    let added = time::parse_rfc3339(&article.saved_at).map_or(now, |dt| dt.timestamp());
    let modified = time::parse_rfc3339(&article.updated_at).map_or(added, |dt| dt.timestamp());
    let tags = if article.tags.is_empty() {
        String::new()
    } else {
        format!(" TAGS=\"{}\"", escape_html(&article.tags.join(",")))
    };
    html.push_str(&format!(
        "{indent}<DT><A HREF=\"{url}\" ADD_DATE=\"{added}\" LAST_MODIFIED=\"{modified}\"{tags}>{title}</A>\n"
    ));
    let description = {
        let description = article.description.trim();
        if description.is_empty() {
            let notes = article.notes.trim();
            if !notes.is_empty() {
                Some(notes)
            } else {
                article
                    .excerpt
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            }
        } else {
            Some(description)
        }
    };
    if let Some(description) = description {
        html.push_str(&format!(
            "{indent}<DD>{}\n",
            escape_html(&text::collapse_whitespace(description))
        ));
    }
}

/// Import a Netscape bookmarks file. Only links are imported: content is
/// fetched later by the user (or by the desktop app, one at a time).
pub fn import_bookmarks_html(library: &Library, path: &Path) -> Result<ImportSummary> {
    let html = std::fs::read_to_string(path).map_err(|err| Error::io(path, err))?;
    import_bookmarks(library, &html)
}

/// Import bookmarks from an in-memory Netscape HTML document.
///
/// Folder names become tags, so a file exported by a browser (or by Open Pocket)
/// keeps its organisation.
pub fn import_bookmarks(library: &Library, html: &str) -> Result<ImportSummary> {
    let entries = bookmarks_in_html(html);
    let mut summary = ImportSummary::default();
    let mut seen: Vec<String> = library
        .list()
        .iter()
        .filter_map(|article| url_key(&article.url))
        .collect();

    for entry in entries {
        let Some(key) = url_key(&entry.url) else {
            continue;
        };
        if seen.contains(&key) {
            summary.skipped += 1;
            continue;
        }
        seen.push(key);

        let title = if entry.title.trim().is_empty() {
            crate::library::fallback_title(&entry.url)
        } else {
            entry.title
        };
        let mut article = Article::new(entry.url, title);
        let mut tags = entry.tags;
        tags.extend(crate::browser_bookmarks::folder_tags(&entry.folder));
        article.set_tags(tags);
        if !entry.description.is_empty() {
            article.excerpt = Some(entry.description);
        }
        if let Some(timestamp) = entry.added_at
            && let Some(datetime) = time::utc_from_unix(timestamp)
        {
            let stamp = time::rfc3339(datetime);
            article.saved_at = stamp.clone();
            article.updated_at = stamp;
        }
        match insert(
            library,
            BundleArticle {
                article,
                content: String::new(),
                original_html: None,
            },
            false,
        ) {
            Ok(Inserted::Imported) => summary.imported += 1,
            Ok(Inserted::Skipped) => summary.skipped += 1,
            Err(err) => summary.warnings.push(err.to_string()),
        }
    }
    Ok(summary)
}

pub(crate) struct HtmlBookmark {
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) folder: Vec<String>,
    pub(crate) tags: Vec<String>,
    pub(crate) description: String,
    pub(crate) added_at: Option<i64>,
    pub(crate) modified_at: Option<i64>,
}

/// Read the `<DL>` tree of a Netscape bookmarks file.
///
/// Browsers emit one element per line (`<DT><H3>`, `<DL><p>`, `<DT><A …>`), so a
/// small stack-based scanner is enough and avoids re-implementing a parser for
/// malformed real-world exports. Raindrop adds `TAGS="…"`, `ADD_DATE` and a
/// `<DD>` description, which are read here as well.
pub(crate) fn bookmarks_in_html(html: &str) -> Vec<HtmlBookmark> {
    let mut entries: Vec<HtmlBookmark> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    let mut pending_folder: Option<String> = None;

    for raw_line in html.lines() {
        let trimmed = raw_line.trim();
        let lower = trimmed.to_ascii_lowercase();

        if lower.contains("<h3") {
            let start = lower
                .find("<h3")
                .map(|pos| lower[pos..].find('>').map_or(pos, |offset| pos + offset));
            if let (Some(start), Some(end)) = (start, lower.rfind("</h3>"))
                && end > start
            {
                let name = text::collapse_whitespace(&trimmed[start + 1..end]);
                pending_folder = (!name.is_empty()).then_some(name);
            }
            continue;
        }
        if lower.starts_with("<dl") || lower.starts_with("<dt><dl") {
            if let Some(folder) = pending_folder.take() {
                folders.push(folder);
            }
            continue;
        }
        if lower.starts_with("</dl") {
            folders.pop();
            continue;
        }
        if lower.starts_with("<dd") {
            if let Some(entry) = entries.last_mut() {
                let text = trimmed
                    .split_once('>')
                    .map(|(_, rest)| rest)
                    .unwrap_or_default();
                let cleaned = text::collapse_whitespace(&strip_tags(text));
                if !cleaned.is_empty() && entry.description.is_empty() {
                    entry.description = cleaned;
                }
            }
            continue;
        }
        if let Some(bookmark) = parse_anchor(trimmed) {
            entries.push(HtmlBookmark {
                folder: folders.clone(),
                ..bookmark
            });
        }
    }
    entries
}

fn parse_anchor(line: &str) -> Option<HtmlBookmark> {
    let lower = line.to_ascii_lowercase();
    if !lower.contains("<a ") {
        return None;
    }
    let href = attr_value(line, "href")?;
    let url = href.trim().to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let tag_end = lower.find('>')?;
    let title_end = lower.rfind("</a>").unwrap_or(line.len());
    let title = if tag_end < title_end {
        text::collapse_whitespace(&strip_tags(&line[tag_end + 1..title_end]))
    } else {
        String::new()
    };
    let tags = attr_value(line, "tags")
        .map(|value| {
            text::normalize_tags(
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_default();
    Some(HtmlBookmark {
        url,
        title,
        folder: Vec::new(),
        tags,
        description: String::new(),
        added_at: attr_value(line, "add_date").and_then(|value| value.parse().ok()),
        modified_at: attr_value(line, "last_modified").and_then(|value| value.parse().ok()),
    })
}

/// Read an HTML attribute case-insensitively. The scanner expects the value to
/// be quoted, which is what every browser and Raindrop emit.
fn attr_value(line: &str, name: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let needle = format!("{name}=");
    let mut search_from = 0;
    while let Some(relative) = lower[search_from..].find(&needle) {
        let start = search_from + relative + needle.len();
        let quote = line[start..].chars().next()?;
        if quote == '"' || quote == '\'' {
            let value_start = start + quote.len_utf8();
            if let Some(relative_end) = line[value_start..].find(quote) {
                let value_end = value_start + relative_end;
                return Some(line[value_start..value_end].to_string());
            }
        }
        search_from = start;
    }
    None
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

enum Inserted {
    Imported,
    Skipped,
}

fn insert(library: &Library, entry: BundleArticle, overwrite: bool) -> Result<Inserted> {
    let mut article = entry.article;
    article.validate()?;

    if library.exists(&article.id) && !overwrite {
        return Ok(Inserted::Skipped);
    }
    if overwrite && library.exists(&article.id) {
        // Keep the saved timestamp unless the import brings a newer one.
        article.touch();
    }
    library.save_article(&mut article, &entry.content, entry.original_html.as_deref())?;
    Ok(Inserted::Imported)
}

/// Copy `assets/` from one library root to another, creating directories.
fn copy_assets(source: &Path, destination: &Path) -> Result<()> {
    let from = source.join(crate::library::ASSETS_DIR);
    let to = destination.join(crate::library::ASSETS_DIR);
    if !from.is_dir() || from == to {
        return Ok(());
    }
    if let (Ok(from), Ok(to)) = (from.canonicalize(), to.canonicalize())
        && from == to
    {
        return Ok(());
    }
    copy_tree(&from, &to)
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    if to.starts_with(from) {
        return Ok(());
    }
    fsutil::ensure_dir(to)?;
    let entries = std::fs::read_dir(from).map_err(|err| Error::io(from, err))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let target = to.join(&name);
        if path.is_dir() {
            copy_tree(&path, &target)?;
        } else if path.is_file() {
            fsutil::copy_file(&path, &target)?;
        }
    }
    Ok(())
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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

    fn seed(library: &Library, count: usize) -> Vec<Article> {
        (0..count)
            .map(|index| {
                let mut article = Article::new(
                    format!("https://example.com/articulo-{index}"),
                    format!("Artículo {index}"),
                );
                article.set_tags(vec!["lectura".into()]);
                article.notes = format!("nota {index}");
                library
                    .save_article(
                        &mut article,
                        &format!("# Artículo {index}\n\nCuerpo {index}."),
                        None,
                    )
                    .unwrap();
                article
            })
            .collect()
    }

    #[test]
    fn json_round_trip_preserves_metadata_and_content() {
        let (dir, source) = library();
        let articles = seed(&source, 2);
        let path = dir.path().join("backup.json");
        let export = export_json(&source, &path, false).unwrap();
        assert_eq!(export.articles, 2);
        assert!(path.is_file());

        let target_dir = tempfile::tempdir().unwrap();
        let target = Library::create(target_dir.path().join("dest")).unwrap();
        let summary = import_json(&target, &path, false).unwrap();
        assert_eq!(summary.imported, 2);
        assert!(summary.warnings.is_empty());

        let loaded = target.load(&articles[0].id).unwrap();
        assert_eq!(loaded.meta.title, "Artículo 0");
        assert_eq!(loaded.meta.notes, "nota 0");
        assert_eq!(loaded.meta.tags, vec!["lectura"]);
        assert!(loaded.content.contains("Cuerpo 0"));
    }

    #[test]
    fn importing_the_same_bundle_twice_skips_articles() {
        let (dir, source) = library();
        seed(&source, 1);
        let path = dir.path().join("backup.json");
        export_json(&source, &path, false).unwrap();

        let summary = import_json(&source, &path, false).unwrap();
        assert_eq!(summary.imported, 0);
        assert_eq!(summary.skipped, 1);

        let overwritten = import_json(&source, &path, true).unwrap();
        assert_eq!(overwritten.imported, 1);
    }

    #[test]
    fn directory_export_is_a_valid_library() {
        let (dir, source) = library();
        seed(&source, 3);
        let destination = dir.path().join("export");
        let summary = export_directory(&source, &destination, false).unwrap();
        assert_eq!(summary.articles, 3);

        // The exported folder opens as a library without any extra state.
        let exported = Library::open(&destination).unwrap();
        assert_eq!(exported.list().len(), 3);
        assert_eq!(exported.stats().articles, 3);
        assert!(destination.join("library.json").is_file());

        let target_dir = tempfile::tempdir().unwrap();
        let target = Library::create(target_dir.path().join("dest")).unwrap();
        let imported = import_directory(&target, &destination, false).unwrap();
        assert_eq!(imported.imported, 3);
    }

    #[test]
    fn original_html_is_only_copied_when_requested() {
        let (dir, source) = library();
        let mut article = Article::new("https://example.com/html", "Con HTML");
        source
            .save_article(&mut article, "cuerpo", Some("<html>original</html>"))
            .unwrap();

        let without = dir.path().join("sin-html");
        export_directory(&source, &without, false).unwrap();
        assert!(
            !without
                .join(ARTICLES_DIR)
                .join(&article.id)
                .join(ORIGINAL_HTML_FILE)
                .exists()
        );

        let with = dir.path().join("con-html");
        export_directory(&source, &with, true).unwrap();
        let copied = with
            .join(ARTICLES_DIR)
            .join(&article.id)
            .join(ORIGINAL_HTML_FILE);
        assert_eq!(
            std::fs::read_to_string(copied).unwrap(),
            "<html>original</html>"
        );

        let with_json = dir.path().join("bundle.json");
        export_json(&source, &with_json, true).unwrap();
        let bundle = read_bundle(&with_json).unwrap();
        assert_eq!(
            bundle.articles[0].original_html.as_deref(),
            Some("<html>original</html>")
        );
    }

    #[test]
    fn bookmarks_html_round_trip() {
        let (dir, source) = library();
        seed(&source, 2);
        let path = dir.path().join("bookmarks.html");
        let export = export_bookmarks_html(&source, &path).unwrap();
        assert_eq!(export.articles, 2);

        let contents = std::fs::read_to_string(&path).unwrap();
        assert!(contents.contains("NETSCAPE-Bookmark-file-1"));
        assert!(contents.contains("https://example.com/articulo-0"));
        assert!(contents.contains("nota 0"), "{contents}");
        assert!(contents.contains("<H3"), "el export debe tener carpetas");

        let target_dir = tempfile::tempdir().unwrap();
        let target = Library::create(target_dir.path().join("dest")).unwrap();
        let summary = import_bookmarks(&target, &contents).unwrap();
        assert_eq!(summary.imported, 2);
        assert_eq!(target.list().len(), 2);
        assert!(
            target
                .list()
                .iter()
                .all(|article| article.title.starts_with("Artículo"))
        );
        // The folder tree survives the round trip as tags.
        assert!(
            target
                .list()
                .iter()
                .all(|article| article.tags == vec!["lectura".to_string()]),
            "{:?}",
            target
                .list()
                .iter()
                .map(|a| a.tags.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn bookmarks_import_skips_duplicates_and_non_http_links() {
        let (_dir, library) = library();
        seed(&library, 1);
        let html = r#"<html><body><dl>
            <dt><a href="javascript:void(0)">Nada</a>
            <dt><a href="https://example.com/articulo-0">Duplicado</a>
            <dt><a href="https://example.com/nuevo">Nuevo enlace</a>
        </dl></body></html>"#;
        let summary = import_bookmarks(&library, html).unwrap();
        assert_eq!(summary.imported, 1);
        assert_eq!(summary.skipped, 1);
        let titles: Vec<String> = library.list().into_iter().map(|a| a.title).collect();
        assert!(titles.contains(&"Nuevo enlace".to_string()));
    }

    #[test]
    fn newer_schema_versions_are_rejected() {
        let (dir, library) = library();
        seed(&library, 1);
        let path = dir.path().join("futuro.json");
        std::fs::write(
            &path,
            r#"{"schemaVersion": 99, "exportedAt": "2026-01-01T00:00:00Z", "generator": "x", "articles": []}"#,
        )
        .unwrap();
        let err = import_json(&library, &path, false).unwrap_err();
        assert_eq!(err.code(), "unsupported");
    }

    #[test]
    fn malformed_json_reports_the_file() {
        let (dir, _library) = library();
        let path = dir.path().join("roto.json");
        std::fs::write(&path, "{ nope").unwrap();
        let err = read_bundle(&path).unwrap_err();
        assert_eq!(err.code(), "invalid_json");
    }

    #[test]
    fn import_directory_rejects_non_libraries() {
        let (dir, library) = library();
        let empty = dir.path().join("vacio");
        std::fs::create_dir_all(&empty).unwrap();
        let err = import_directory(&library, &empty, false).unwrap_err();
        assert_eq!(err.code(), "not_a_library");
    }

    #[test]
    fn html_escaping_round_trips() {
        let escaped = escape_html(r#"a "b" <c> & d"#);
        assert_eq!(escaped, "a &quot;b&quot; &lt;c&gt; &amp; d");
    }

    #[test]
    fn backup_and_restore_round_trip() {
        let (dir, library) = library();
        let mut tree = crate::collections::CollectionTree::default();
        let col = tree.create("Lecturas", None).unwrap();
        tree.save(&library).unwrap();

        let mut article = Article::new("https://example.com/1", "Primero");
        article.collection_id = Some(col.id.clone());
        library
            .save_article(&mut article, "Contenido 1", Some("<h1>1</h1>"))
            .unwrap();

        let assets_dir = library.root().join("assets");
        fsutil::ensure_dir(&assets_dir).unwrap();
        std::fs::write(assets_dir.join("cover.png"), b"png-bytes").unwrap();

        let backup_summary = backup_library(&library, None).unwrap();
        assert_eq!(backup_summary.articles, 1);
        assert_eq!(backup_summary.collections, 1);
        assert!(backup_summary.destination.join(LIBRARY_FILE).is_file());
        assert!(
            backup_summary
                .destination
                .join(crate::library::COLLECTIONS_FILE)
                .is_file()
        );
        assert!(
            backup_summary
                .destination
                .join("assets/cover.png")
                .is_file()
        );

        // Mutate the library after the backup: add an extra article and remove the asset.
        let mut extra = Article::new("https://example.com/2", "Extra");
        library
            .save_article(&mut extra, "Contenido 2", None)
            .unwrap();
        std::fs::remove_file(assets_dir.join("cover.png")).unwrap();

        let restored = restore_backup(&library, &backup_summary.destination).unwrap();
        assert_eq!(restored.imported, 1);
        assert!(
            library
                .article_dir(&article.id)
                .unwrap()
                .join(META_FILE)
                .is_file()
        );
        assert!(
            !library
                .article_dir(&extra.id)
                .unwrap()
                .join(META_FILE)
                .exists()
        );
        assert_eq!(
            std::fs::read(assets_dir.join("cover.png")).unwrap(),
            b"png-bytes"
        );
        let restored_tree = crate::collections::CollectionTree::load(&library).unwrap();
        assert_eq!(restored_tree.len(), 1);
        assert_eq!(
            library.root().join(".open-pocket/backups"),
            backup_summary.destination.parent().unwrap()
        );
    }
}
