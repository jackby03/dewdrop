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
    pub articles: Vec<BundleArticle>,
}

/// Counters returned by the export functions.
#[derive(Debug, Clone, Default)]
pub struct ExportSummary {
    pub articles: usize,
    pub destination: PathBuf,
}

/// Counters returned by the import functions.
#[derive(Debug, Clone, Default)]
pub struct ImportSummary {
    pub imported: usize,
    pub skipped: usize,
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
    for item in stored {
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

    let bundle = Bundle {
        schema_version: LIBRARY_SCHEMA_VERSION,
        exported_at: time::now_rfc3339(),
        generator: format!("open-pocket/{VERSION}"),
        library_name: Some(library.display_name()),
        articles,
    };
    let summary = ExportSummary {
        articles: bundle.articles.len(),
        destination: destination.to_path_buf(),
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
    let bundle = read_bundle(path)?;
    let mut summary = ImportSummary::default();
    for entry in bundle.articles {
        let url = entry.article.url.clone();
        match insert(library, entry, overwrite) {
            Ok(Inserted::Imported) => summary.imported += 1,
            Ok(Inserted::Skipped) => summary.skipped += 1,
            Err(err) => summary.warnings.push(format!("{url}: {err}")),
        }
    }
    Ok(summary)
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

    let (stored, warnings) = library.read_all();
    for warning in warnings {
        log::warn!("exportación: {warning}");
    }

    let mut count = 0usize;
    for item in &stored {
        let id = &item.meta.id;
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

/// Export every bookmark as a Netscape bookmarks file.
///
/// This is the format Chrome, Edge, Brave and Firefox import from their
/// "Import bookmarks → HTML file" dialog. Bookmarks are grouped in folders by
/// their first tag so the browser shows a tidy tree.
pub fn export_bookmarks_html(library: &Library, destination: &Path) -> Result<ExportSummary> {
    let articles = library.list();
    let now = time::now().timestamp();

    let mut groups: std::collections::BTreeMap<String, Vec<&Article>> =
        std::collections::BTreeMap::new();
    for article in &articles {
        let group = article
            .tags
            .first()
            .cloned()
            .unwrap_or_else(|| "Open Pocket".to_string());
        groups.entry(group).or_default().push(article);
    }

    let mut html = String::new();
    html.push_str("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n");
    html.push_str("<!-- This is an automatically generated file.\n");
    html.push_str("     It will be read and overwritten.\n");
    html.push_str("     DO NOT EDIT! -->\n");
    html.push_str("<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n");
    html.push_str("<TITLE>Bookmarks</TITLE>\n");
    html.push_str("<H1>Bookmarks</H1>\n");
    html.push_str("<DL><p>\n");
    html.push_str(&format!(
        "    <DT><H3 ADD_DATE=\"{now}\" LAST_MODIFIED=\"{now}\">Open Pocket</H3>\n"
    ));
    html.push_str("    <DL><p>\n");

    for (folder, items) in &groups {
        html.push_str(&format!(
            "        <DT><H3 ADD_DATE=\"{now}\" LAST_MODIFIED=\"{now}\">{}</H3>\n",
            escape_html(folder)
        ));
        html.push_str("        <DL><p>\n");
        for article in items {
            let title = escape_html(article.display_title());
            let url = escape_html(&article.url);
            let added = time::parse_rfc3339(&article.saved_at).map_or(now, |dt| dt.timestamp());
            let tags = if article.tags.is_empty() {
                String::new()
            } else {
                format!(" TAGS=\"{}\"", escape_html(&article.tags.join(",")))
            };
            html.push_str(&format!(
                "            <DT><A HREF=\"{url}\" ADD_DATE=\"{added}\"{tags}>{title}</A>\n"
            ));
            if !article.notes.trim().is_empty() {
                html.push_str(&format!(
                    "            <DD>{}\n",
                    escape_html(&text::collapse_whitespace(&article.notes))
                ));
            }
        }
        html.push_str("        </DL><p>\n");
    }
    html.push_str("    </DL><p>\n");
    html.push_str("</DL><p>\n");

    fsutil::write_atomic(destination, html.as_bytes())?;
    Ok(ExportSummary {
        articles: articles.len(),
        destination: destination.to_path_buf(),
    })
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
        article.set_tags(crate::browser_bookmarks::folder_tags(&entry.folder));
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

struct HtmlBookmark {
    url: String,
    title: String,
    folder: Vec<String>,
}

/// Read the `<DL>` tree of a Netscape bookmarks file.
///
/// Browsers emit one element per line (`<DT><H3>`, `<DL><p>`, `<DT><A …>`), so a
/// small stack-based scanner is enough and avoids re-implementing a parser for
/// malformed real-world exports.
fn bookmarks_in_html(html: &str) -> Vec<HtmlBookmark> {
    let mut entries = Vec::new();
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
    let href_start = lower.find("href=")? + 5;
    let quote = line[href_start..].chars().next()?;
    let value_start = href_start + quote.len_utf8();
    let value_end = line[value_start..].find(quote)? + value_start;
    let url = line[value_start..value_end].trim().to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let title_start = lower[value_end..].find('>')? + value_end + 1;
    let title_end = lower.rfind("</a>").unwrap_or(line.len());
    let title = if title_start <= title_end {
        text::collapse_whitespace(&line[title_start..title_end])
    } else {
        String::new()
    };
    Some(HtmlBookmark {
        url,
        title,
        folder: Vec::new(),
    })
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
}
