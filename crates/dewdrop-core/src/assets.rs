//! Local covers and favicons.
//!
//! Images are optional, explicit and bounded: nothing is downloaded when a page
//! is saved. The UI or the extension asks for a cover, the bytes are checked
//! against a small allow-list and a size limit, and the file is written under
//! `assets/`. A bookmark without an image keeps working; the UI can draw a
//! deterministic gradient from [`gradient_for_domain`].
//!
//! Remote extraction is split from storage so tests and imports never touch the
//! network: [`cover_candidates`] and [`favicon_candidates`] only read HTML.

use std::path::{Path, PathBuf};

use scraper::{Html, Selector};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::fsutil;
use crate::library::Library;
use crate::model::Article;

/// Maximum accepted cover size (400 KB, as documented in the plan).
pub const MAX_COVER_BYTES: usize = 400 * 1024;
/// Maximum accepted favicon size.
pub const MAX_FAVICON_BYTES: usize = 64 * 1024;
/// Timeout used when the caller explicitly downloads an image.
const IMAGE_TIMEOUT_SECS: u64 = 20;

/// Image formats accepted for local assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
    Ico,
}

impl ImageFormat {
    /// File extension without the dot.
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Ico => "ico",
        }
    }

    /// MIME type used by the API when serving the asset.
    #[must_use]
    pub fn mime(self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Webp => "image/webp",
            ImageFormat::Gif => "image/gif",
            ImageFormat::Ico => "image/x-icon",
        }
    }
}

/// Detect an image format from its magic bytes. SVG is deliberately not
/// accepted (it is active content, not a bitmap).
#[must_use]
pub fn detect_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(ImageFormat::Png);
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(ImageFormat::Gif);
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some(ImageFormat::Ico);
    }
    None
}

/// Store a cover for one bookmark and update its `cover` field.
pub fn save_cover(library: &Library, article: &mut Article, bytes: &[u8]) -> Result<String> {
    if bytes.is_empty() {
        return Err(Error::InvalidArgument("la portada está vacía".to_string()));
    }
    if bytes.len() > MAX_COVER_BYTES {
        return Err(Error::InvalidArgument(format!(
            "la portada pesa {} bytes y el límite es {MAX_COVER_BYTES}",
            bytes.len()
        )));
    }
    let format = detect_format(bytes).ok_or_else(|| {
        Error::InvalidArgument(
            "la portada no es una imagen admitida (PNG, JPEG, WebP o GIF)".to_string(),
        )
    })?;
    if matches!(format, ImageFormat::Ico) {
        return Err(Error::InvalidArgument(
            "un icono ICO no sirve como portada".to_string(),
        ));
    }
    remove_cover(library, article)?;
    // The documented path is always `<id>.jpg`; RGB bytes are stored as-is and
    // decoded by magic, so no C image library is needed.
    let relative = format!("assets/covers/{}.jpg", article.id);
    let path = library.root().join(&relative);
    fsutil::write_atomic(&path, bytes)?;
    article.cover = Some(relative.clone());
    Ok(relative)
}

/// Remove the stored cover (if any) and clear the field.
pub fn remove_cover(library: &Library, article: &mut Article) -> Result<()> {
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::Webp,
        ImageFormat::Gif,
    ] {
        let path = library
            .covers_dir()
            .join(format!("{}.{}", article.id, format.extension()));
        fsutil::remove_if_exists(&path)?;
    }
    article.cover = None;
    Ok(())
}

/// Store a favicon for a host and return its relative path.
pub fn save_favicon(library: &Library, host: &str, bytes: &[u8]) -> Result<String> {
    let host = host.trim().to_lowercase();
    let host = host.trim_start_matches("www.");
    if host.is_empty() {
        return Err(Error::InvalidArgument(
            "el favicon necesita un dominio".to_string(),
        ));
    }
    if bytes.is_empty() {
        return Err(Error::InvalidArgument("el favicon está vacío".to_string()));
    }
    if bytes.len() > MAX_FAVICON_BYTES {
        return Err(Error::InvalidArgument(format!(
            "el favicon pesa {} bytes y el límite es {MAX_FAVICON_BYTES}",
            bytes.len()
        )));
    }
    detect_format(bytes).ok_or_else(|| {
        Error::InvalidArgument(
            "el favicon no es una imagen admitida (PNG, JPEG, WebP, GIF o ICO)".to_string(),
        )
    })?;
    // The documented path is `<host-hash>.png`; the bytes keep their real
    // format and are served with the MIME detected from the magic.
    let relative = format!("assets/favicons/{}.png", hash_text(host, 16));
    let path = library.root().join(&relative);
    fsutil::write_atomic(&path, bytes)?;
    Ok(relative)
}

/// Read an asset by its relative path, refusing anything outside `assets/`.
pub fn read_asset(library: &Library, relative: &str) -> Result<Vec<u8>> {
    let path = asset_path(library, relative)?;
    std::fs::read(&path).map_err(|source| Error::io(&path, source))
}

/// Delete one asset by its relative path.
pub fn remove_asset(library: &Library, relative: &str) -> Result<()> {
    let path = asset_path(library, relative)?;
    fsutil::remove_if_exists(&path)
}

/// Resolve a stored relative path to an absolute one, validating it.
pub fn asset_path(library: &Library, relative: &str) -> Result<PathBuf> {
    if !valid_relative(relative) {
        return Err(Error::InvalidArgument(format!(
            "ruta de asset inválida: «{relative}»"
        )));
    }
    Ok(library.root().join(relative))
}

/// Whether a string is a safe relative path under `assets/`.
#[must_use]
pub fn valid_relative(relative: &str) -> bool {
    let relative = relative.trim();
    relative.starts_with("assets/")
        && !relative.contains("..")
        && !relative.contains('\\')
        && !relative.starts_with('/')
        && relative.len() <= 240
}

/// Absolute path of a bookmark cover, if the file exists.
#[must_use]
pub fn cover_file(library: &Library, article: &Article) -> Option<PathBuf> {
    article
        .cover
        .as_deref()
        .filter(|path| valid_relative(path))
        .map(|path| library.root().join(path))
        .filter(|path| path.is_file())
}

/// Cover URLs declared by a page, in preference order.
#[must_use]
pub fn cover_candidates(html: &str, base_url: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let mut found = Vec::new();
    for selector in [
        "meta[property=\"og:image\"]",
        "meta[property=\"og:image:secure_url\"]",
        "meta[name=\"twitter:image\"]",
        "meta[property=\"twitter:image\"]",
        "link[rel=\"image_src\"]",
    ] {
        let Ok(selector) = Selector::parse(selector) else {
            continue;
        };
        for element in doc.select(&selector) {
            let value = element
                .value()
                .attr("content")
                .or_else(|| element.value().attr("href"));
            if let Some(url) = value.and_then(|value| resolve_http(base_url, value)) {
                push_unique(&mut found, url);
            }
        }
    }
    found
}

/// Favicon URLs for a page: declared icons first, `/favicon.ico` last.
#[must_use]
pub fn favicon_candidates(html: &str, base_url: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let mut found = Vec::new();
    let Ok(selector) = Selector::parse("link[rel]") else {
        return found;
    };
    for element in doc.select(&selector) {
        let rel = element
            .value()
            .attr("rel")
            .unwrap_or_default()
            .to_lowercase();
        if !rel
            .split_whitespace()
            .any(|token| token == "icon" || token == "shortcut" || token == "apple-touch-icon")
        {
            continue;
        }
        if let Some(href) = element.value().attr("href")
            && let Some(url) = resolve_http(base_url, href)
        {
            push_unique(&mut found, url);
        }
    }
    if let Ok(parsed) = url::Url::parse(base_url)
        && let Some(host) = parsed.host_str()
    {
        let scheme = parsed.scheme();
        push_unique(&mut found, format!("{scheme}://{host}/favicon.ico"));
    }
    found
}

/// Deterministic two-colour gradient used when a bookmark has no cover.
#[must_use]
pub fn gradient_for_domain(domain: &str) -> (String, String) {
    const PALETTE: [(&str, &str); 8] = [
        ("#1f2937", "#0ea5e9"),
        ("#111827", "#8b5cf6"),
        ("#1e1b4b", "#f472b6"),
        ("#052e16", "#22c55e"),
        ("#431407", "#f97316"),
        ("#1c1917", "#eab308"),
        ("#172554", "#38bdf8"),
        ("#3b0764", "#c084fc"),
    ];
    let digest = Sha256::digest(domain.trim().to_lowercase().as_bytes());
    let index = usize::from(digest[0]) % PALETTE.len();
    (PALETTE[index].0.to_string(), PALETTE[index].1.to_string())
}

/// Download an image that the user explicitly requested.
///
/// The response is bounded by `max_bytes`; servers that do not declare an image
/// content type are rejected. This function is never called while saving a
/// link.
pub fn download_image(url: &str, max_bytes: usize, user_agent: &str) -> Result<Vec<u8>> {
    let parsed = url::Url::parse(url).map_err(|err| Error::InvalidUrl {
        input: url.to_string(),
        reason: err.to_string(),
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Error::InvalidUrl {
            input: url.to_string(),
            reason: "sólo se admiten http y https".into(),
        });
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(user_agent)
        .timeout(std::time::Duration::from_secs(IMAGE_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|err| Error::Network(err.to_string()))?;
    let response = client
        .get(parsed)
        .header(reqwest::header::ACCEPT, "image/*")
        .send()
        .map_err(|err| Error::Network(err.to_string()))?;
    if !response.status().is_success() {
        return Err(Error::Network(format!(
            "la imagen respondió con estado {}",
            response.status()
        )));
    }
    if let Some(content_type) = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        && !content_type.to_ascii_lowercase().starts_with("image/")
    {
        return Err(Error::Network(format!(
            "el recurso no es una imagen ({content_type})"
        )));
    }
    if let Some(length) = response.content_length()
        && length as usize > max_bytes
    {
        return Err(Error::Network(format!(
            "la imagen pesa {length} bytes, más del límite de {max_bytes}"
        )));
    }
    let bytes = response
        .bytes()
        .map_err(|err| Error::Network(err.to_string()))?;
    if bytes.len() > max_bytes {
        return Err(Error::Network(format!(
            "la imagen pesa {} bytes, más del límite de {max_bytes}",
            bytes.len()
        )));
    }
    Ok(bytes.to_vec())
}

fn resolve_http(base_url: &str, value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.starts_with("data:") {
        return None;
    }
    let base = url::Url::parse(base_url).ok()?;
    let resolved = base.join(value).ok()?;
    matches!(resolved.scheme(), "http" | "https").then(|| resolved.to_string())
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.iter().any(|existing| existing == &value) {
        list.push(value);
    }
}

fn hash_text(value: &str, chars: usize) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        .chars()
        .take(chars)
        .collect()
}

/// Read the bytes of a local file (tests and import helpers).
#[must_use]
pub fn read_file(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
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

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake-png-data";

    #[test]
    fn detects_supported_formats() {
        assert_eq!(detect_format(PNG), Some(ImageFormat::Png));
        assert_eq!(
            detect_format(&[0xff, 0xd8, 0xff, 0xe0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            detect_format(b"RIFF\x00\x00\x00\x00WEBPxxxx"),
            Some(ImageFormat::Webp)
        );
        assert_eq!(detect_format(b"GIF89a...."), Some(ImageFormat::Gif));
        assert_eq!(detect_format(b"<svg></svg>"), None);
    }

    #[test]
    fn cover_round_trip_and_limits() {
        let (_dir, library) = library();
        let mut article = Article::new("https://example.com/a", "A");
        let relative = save_cover(&library, &mut article, PNG).unwrap();
        assert_eq!(relative, format!("assets/covers/{}.jpg", article.id));
        assert_eq!(read_asset(&library, &relative).unwrap(), PNG);
        assert!(cover_file(&library, &article).is_some());

        remove_cover(&library, &mut article).unwrap();
        assert!(article.cover.is_none());
        assert!(!library.root().join(&relative).exists());

        let too_big = vec![0u8; MAX_COVER_BYTES + 1];
        assert!(save_cover(&library, &mut article, &too_big).is_err());
        assert!(save_cover(&library, &mut article, b"plain text").is_err());
    }

    #[test]
    fn favicons_are_cached_by_host() {
        let (_dir, library) = library();
        let path = save_favicon(&library, "WWW.Example.com", PNG).unwrap();
        assert_eq!(path, save_favicon(&library, "example.com", PNG).unwrap());
        assert!(path.starts_with("assets/favicons/"));
        assert!(read_asset(&library, &path).is_ok());
        assert!(read_asset(&library, "../escape").is_err());
    }

    #[test]
    fn candidates_are_resolved_and_deduplicated() {
        let html = r#"<html><head>
            <meta property="og:image" content="/covers/a.png">
            <meta name="twitter:image" content="https://cdn.example.com/a.png">
            <link rel="icon" href="/favicon-32.png">
            <link rel="shortcut icon" href="/favicon-32.png">
            </head></html>"#;
        let covers = cover_candidates(html, "https://example.com/post");
        assert_eq!(
            covers,
            vec![
                "https://example.com/covers/a.png",
                "https://cdn.example.com/a.png"
            ]
        );
        let icons = favicon_candidates(html, "https://example.com/post");
        assert_eq!(icons[0], "https://example.com/favicon-32.png");
        assert!(icons.contains(&"https://example.com/favicon.ico".to_string()));
        assert_eq!(icons.len(), 2);
    }

    #[test]
    fn gradients_are_deterministic() {
        let a = gradient_for_domain("example.com");
        let b = gradient_for_domain("EXAMPLE.com");
        assert_eq!(a, b);
        assert_ne!(a, gradient_for_domain("other.test"));
        assert!(a.0.starts_with('#'));
    }
}
