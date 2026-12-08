//! Import of the bookmarks stored by Chromium-based browsers.
//!
//! Chrome, Edge, Brave, Vivaldi, Opera and Chromium itself keep their bookmarks
//! in a JSON file called `Bookmarks` inside each profile directory. This module
//! locates those profiles and converts their folders into tags.
//!
//! Firefox keeps them in an SQLite database (`places.sqlite`), which Dewdrop
//! cannot read without a native SQLite dependency; Firefox users can export to
//! HTML and use [`crate::import_export::import_bookmarks_html`] instead.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::import_export::ImportSummary;
use crate::library::{Library, fallback_title};
use crate::model::Article;
use crate::service::url_key;
use crate::text;
use crate::time;

/// A supported Chromium-family browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserKind {
    /// Stable identifier (`chrome`, `edge`, `brave`…).
    pub id: &'static str,
    /// Human label.
    pub label: &'static str,
    /// Folder under the platform data directory.
    relative: &'static str,
}

impl BrowserKind {
    /// Browsers Dewdrop knows how to look for.
    pub const ALL: [BrowserKind; 4] = [
        BrowserKind {
            id: "chrome",
            label: "Google Chrome",
            relative: "Google/Chrome",
        },
        BrowserKind {
            id: "edge",
            label: "Microsoft Edge",
            relative: "Microsoft/Edge",
        },
        BrowserKind {
            id: "brave",
            label: "Brave",
            relative: "BraveSoftware/Brave-Browser",
        },
        BrowserKind {
            id: "chromium",
            label: "Chromium / Vivaldi / Opera",
            relative: "Chromium",
        },
    ];

    /// Look up by identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.id.eq_ignore_ascii_case(id.trim()))
    }
}

/// One browser profile that has a readable bookmarks file.
#[derive(Debug, Clone)]
pub struct Profile {
    pub browser_id: &'static str,
    pub browser_label: &'static str,
    pub profile_name: String,
    pub bookmarks_path: PathBuf,
    pub bookmark_count: usize,
}

/// Where a browser keeps its user data on this platform.
#[must_use]
pub fn user_data_dir(kind: BrowserKind) -> Option<PathBuf> {
    // Portable installs (and the test suite) can point at a different root with
    // the same layout: <base>/<vendor>/<browser>/<profile>/Bookmarks.
    if let Some(base) = std::env::var_os("DEWDROP_BROWSER_DATA")
        .or_else(|| std::env::var_os("OPEN_POCKET_BROWSER_DATA"))
    {
        return Some(PathBuf::from(base).join(kind.relative));
    }
    let base = if cfg!(target_os = "macos") {
        dirs::home_dir()?.join("Library/Application Support")
    } else if cfg!(target_os = "windows") {
        dirs::data_local_dir()?
    } else {
        dirs::config_dir()?
    };
    Some(base.join(kind.relative))
}

/// Find every profile with a bookmarks file, for every known browser.
#[must_use]
pub fn detect_profiles() -> Vec<Profile> {
    let mut found = Vec::new();
    for kind in BrowserKind::ALL {
        let Some(dir) = user_data_dir(kind) else {
            continue;
        };
        found.extend(profiles_in(&dir, kind));
    }
    found.sort_by(|a, b| {
        b.bookmark_count
            .cmp(&a.bookmark_count)
            .then_with(|| a.browser_label.cmp(b.browser_label))
    });
    found
}

fn profiles_in(user_data: &Path, kind: BrowserKind) -> Vec<Profile> {
    let Ok(entries) = std::fs::read_dir(user_data) else {
        return Vec::new();
    };
    let mut profiles = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name != "Default" && !name.starts_with("Profile ") {
            continue;
        }
        let bookmarks = path.join("Bookmarks");
        if !bookmarks.is_file() {
            continue;
        }
        let count = std::fs::read_to_string(&bookmarks)
            .ok()
            .and_then(|raw| parse(&raw).ok())
            .map_or(0, |entries| entries.len());
        if count == 0 {
            continue;
        }
        profiles.push(Profile {
            browser_id: kind.id,
            browser_label: kind.label,
            profile_name: name.to_string(),
            bookmarks_path: bookmarks,
            bookmark_count: count,
        });
    }
    profiles
}

/// One bookmark read from the browser file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkEntry {
    pub url: String,
    pub title: Option<String>,
    /// Folder chain, outermost first.
    pub folder: Vec<String>,
    /// `date_added` converted to RFC 3339 (UTC).
    pub added_at: Option<String>,
}

/// Parse the `Bookmarks` JSON document.
pub fn parse(raw: &str) -> Result<Vec<BookmarkEntry>> {
    let document: serde_json::Value = serde_json::from_str(raw).map_err(|err| {
        Error::InvalidArgument(format!("marcadores con formato inesperado: {err}"))
    })?;
    let roots = document
        .get("roots")
        .ok_or_else(|| Error::InvalidArgument("el fichero no tiene el campo «roots»".into()))?;

    let mut entries = Vec::new();
    for (name, node) in roots.as_object().into_iter().flatten() {
        // `bookmark_bar`, `other`, `synced` are containers, not folders the user
        // created; their child folders do carry meaning.
        let synthetic = matches!(name.as_str(), "bookmark_bar" | "other" | "synced");
        walk(node, &mut Vec::new(), synthetic, &mut entries);
    }
    Ok(entries)
}

fn walk(
    node: &serde_json::Value,
    parents: &mut Vec<String>,
    synthetic: bool,
    out: &mut Vec<BookmarkEntry>,
) {
    let node_type = node.get("type").and_then(|value| value.as_str());
    match node_type {
        Some("url") => {
            let Some(url) = node.get("url").and_then(|value| value.as_str()) else {
                return;
            };
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return;
            }
            out.push(BookmarkEntry {
                url: url.to_string(),
                title: node
                    .get("name")
                    .and_then(|value| value.as_str())
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_string),
                folder: parents.clone(),
                added_at: node.get("date_added").and_then(chrome_timestamp),
            });
        }
        Some("folder") => {
            let name = node
                .get("name")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .unwrap_or_default();
            let pushed = !synthetic && !name.is_empty();
            if pushed {
                parents.push(name.to_string());
            }
            if let Some(children) = node.get("children").and_then(|value| value.as_array()) {
                for child in children {
                    walk(child, parents, false, out);
                }
            }
            if pushed {
                parents.pop();
            }
        }
        _ => {
            if let Some(children) = node.get("children").and_then(|value| value.as_array()) {
                for child in children {
                    walk(child, parents, synthetic, out);
                }
            }
        }
    }
}

/// Chrome stores microseconds since 1601-01-01 UTC.
fn chrome_timestamp(value: &serde_json::Value) -> Option<String> {
    let micros = value.as_str()?.parse::<i64>().ok()?;
    let unix_seconds = micros / 1_000_000 - 11_644_473_600;
    let dt = time::utc_from_unix(unix_seconds)?;
    Some(time::rfc3339(dt))
}

/// Import one browser bookmarks file into the library.
pub fn import_file(library: &Library, path: &Path) -> Result<ImportSummary> {
    let raw = std::fs::read_to_string(path).map_err(|err| Error::io(path, err))?;
    import_str(library, &raw)
}

/// Import already-read JSON (used by tests and the API).
pub fn import_str(library: &Library, raw: &str) -> Result<ImportSummary> {
    let entries = parse(raw)?;
    let mut summary = ImportSummary::default();
    let mut seen: Vec<String> = library
        .list()
        .iter()
        .filter_map(|article| url_key(&article.url))
        .collect();

    for entry in entries {
        let Some(key) = url_key(&entry.url) else {
            summary.skipped += 1;
            continue;
        };
        if seen.contains(&key) {
            summary.skipped += 1;
            continue;
        }
        seen.push(key);

        let mut article = Article::new(entry.url.clone(), entry.title.unwrap_or_default());
        if article.title.trim().is_empty() {
            article.title = fallback_title(&entry.url);
        }
        if let Some(added) = entry.added_at {
            article.saved_at = added;
            article.updated_at = article.saved_at.clone();
        }
        article.set_tags(folder_tags(&entry.folder));
        match library.save_article(&mut article, "", None) {
            Ok(()) => summary.imported += 1,
            Err(err) => summary.warnings.push(format!("{}: {err}", entry.url)),
        }
    }
    Ok(summary)
}

/// Turn a folder chain into tags: `Barra > Desarrollo > Rust` → `desarrollo`, `rust`.
pub(crate) fn folder_tags(folder: &[String]) -> Vec<String> {
    const IGNORED: [&str; 8] = [
        "bookmarks bar",
        "bookmarks toolbar",
        "barra de marcadores",
        "otras marcadores",
        "other bookmarks",
        "favoritos",
        "Dewdrop",
        "marcadores",
    ];
    let mut tags: Vec<String> = Vec::new();
    for name in folder {
        let normalized = text::normalize_tag(name);
        let Some(tag) = normalized else {
            continue;
        };
        if IGNORED.contains(&tag.as_str()) || tags.contains(&tag) {
            continue;
        }
        tags.push(tag);
        if tags.len() == 3 {
            break;
        }
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    const CHROME: &str = r#"{
      "checksum": "abc",
      "roots": {
        "bookmark_bar": {
          "children": [
            { "type": "url", "name": "Rust", "url": "https://www.rust-lang.org/", "date_added": "13380000000000000" },
            { "type": "folder", "name": "Desarrollo", "children": [
              { "type": "url", "name": "Docs", "url": "https://doc.rust-lang.org/book/", "date_added": "13380000000000000" },
              { "type": "folder", "name": "Rust", "children": [
                { "type": "url", "name": "Crates", "url": "https://crates.io/", "date_added": "13380000000000000" }
              ]}
            ]}
          ],
          "type": "folder",
          "name": "Barra de marcadores"
        },
        "other": {
          "children": [
            { "type": "url", "name": "Ejemplo", "url": "https://example.com/", "date_added": "13380000000000000" },
            { "type": "url", "name": "JS", "url": "javascript:void(0)" }
          ],
          "type": "folder",
          "name": "Otros marcadores"
        },
        "synced": { "children": [], "type": "folder", "name": "Marcadores móviles" }
      },
      "version": 1
    }"#;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        (dir, library)
    }

    #[test]
    fn parses_urls_and_folder_chains() {
        let entries = parse(CHROME).unwrap();
        assert_eq!(entries.len(), 4, "{entries:?}");
        assert_eq!(entries[0].title.as_deref(), Some("Rust"));
        assert!(entries[0].folder.is_empty());
        assert_eq!(entries[2].url, "https://crates.io/");
        assert_eq!(entries[2].folder, vec!["Desarrollo", "Rust"]);
        assert!(entries[3].added_at.is_some());
    }

    #[test]
    fn ignores_non_http_bookmarks() {
        let entries = parse(CHROME).unwrap();
        assert!(
            !entries
                .iter()
                .any(|entry| entry.url.starts_with("javascript:"))
        );
    }

    #[test]
    fn rejects_documents_without_roots() {
        let err = parse("{\"version\": 1}").unwrap_err();
        assert_eq!(err.code(), "invalid_argument");
        assert!(parse("not json").is_err());
    }

    #[test]
    fn converts_chrome_timestamps() {
        let stamp = chrome_timestamp(&serde_json::json!("13380000000000000")).unwrap();
        assert_eq!(stamp, "2024-12-30T02:40:00Z");
    }

    #[test]
    fn imports_bookmarks_with_folder_tags_and_skips_duplicates() {
        let (_dir, library) = library();
        let summary = import_str(&library, CHROME).unwrap();
        assert_eq!(summary.imported, 4);
        assert_eq!(summary.skipped, 0);
        assert!(summary.warnings.is_empty());

        let articles = library.list();
        let crates = articles
            .iter()
            .find(|article| article.url == "https://crates.io/")
            .unwrap();
        assert_eq!(crates.tags, vec!["desarrollo", "rust"]);

        let again = import_str(&library, CHROME).unwrap();
        assert_eq!(again.imported, 0);
        assert_eq!(again.skipped, 4);
        assert_eq!(library.list().len(), 4);
    }

    #[test]
    fn folder_tags_drop_generic_names_and_limit_depth() {
        let tags = folder_tags(&[
            "Barra de marcadores".into(),
            "Dev".into(),
            "Rust".into(),
            "Async".into(),
            "Extra".into(),
        ]);
        assert_eq!(tags, vec!["dev", "rust", "async"]);
    }
}
