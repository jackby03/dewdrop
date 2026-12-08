//! Metadata extraction: OpenGraph, Twitter cards, standard meta tags and
//! JSON-LD, in that order of preference.

use scraper::{Html, Selector};

use crate::text;

/// Metadata found in the `<head>` of a page.
#[derive(Debug, Clone, Default)]
pub struct PageMeta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub site_name: Option<String>,
    pub published_at: Option<String>,
    pub lang: Option<String>,
    pub canonical: Option<String>,
    pub description: Option<String>,
}

/// Read all supported metadata from a parsed document.
#[must_use]
pub fn read_meta(doc: &Html, page_url: &str) -> PageMeta {
    let json_ld = JsonLdMeta::read(doc);

    let title = meta_content(doc, &["og:title", "twitter:title"])
        .or_else(|| json_ld.headline.clone())
        .or_else(|| element_text(doc, "title"))
        .or_else(|| meta_name(doc, &["title"]))
        .map(|value| clean(&value))
        .filter(|value| !value.is_empty());

    let author = meta_content(doc, &["article:author", "author"])
        .or_else(|| meta_name(doc, &["author", "twitter:creator"]))
        .or_else(|| json_ld.author.clone())
        .map(|value| clean_author(&value))
        .filter(|value| !value.is_empty());

    let site_name = meta_content(doc, &["og:site_name"])
        .or_else(|| json_ld.publisher.clone())
        .map(|value| clean(&value))
        .filter(|value| !value.is_empty())
        .or_else(|| {
            url::Url::parse(page_url).ok().and_then(|url| {
                url.host_str()
                    .map(|host| host.trim_start_matches("www.").to_string())
            })
        });

    let published_at = meta_content(
        doc,
        &[
            "article:published_time",
            "article:published",
            "og:published_time",
            "datePublished",
        ],
    )
    .or_else(|| meta_name(doc, &["date", "pubdate", "publishdate", "dc.date"]))
    .or_else(|| {
        Selector::parse("time[datetime]").ok().and_then(|selector| {
            doc.select(&selector)
                .next()
                .and_then(|element| element.value().attr("datetime").map(str::to_string))
        })
    })
    .or_else(|| json_ld.date_published.clone())
    .map(|value| clean(&value))
    .filter(|value| !value.is_empty());

    let lang = doc
        .select(&selector("html"))
        .next()
        .and_then(|element| {
            element
                .value()
                .attr("lang")
                .or_else(|| element.value().attr("xml:lang"))
        })
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    let canonical = doc
        .select(&selector("link[rel=\"canonical\"]"))
        .next()
        .and_then(|element| element.value().attr("href"))
        .map(|href| resolve_url(page_url, href))
        .filter(|href| href.starts_with("http"));

    let description = meta_content(doc, &["og:description", "twitter:description"])
        .or_else(|| meta_name(doc, &["description"]))
        .map(|value| clean(&value))
        .filter(|value| !value.is_empty());

    PageMeta {
        title,
        author,
        site_name,
        published_at,
        lang,
        canonical,
        description,
    }
}

fn selector(css: &str) -> Selector {
    // Every selector below is a compile-time constant; a failure here would be a
    // programming error caught by the tests.
    Selector::parse(css).unwrap_or_else(|_| Selector::parse("*").expect("selector comodín"))
}

fn meta_content(doc: &Html, keys: &[&str]) -> Option<String> {
    for key in keys {
        let css = format!("meta[property=\"{key}\"], meta[itemprop=\"{key}\"]");
        if let Ok(selector) = Selector::parse(&css)
            && let Some(content) = doc
                .select(&selector)
                .find_map(|element| element.value().attr("content"))
        {
            return Some(content.to_string());
        }
    }
    None
}

fn meta_name(doc: &Html, keys: &[&str]) -> Option<String> {
    for key in keys {
        let css = format!("meta[name=\"{key}\"]");
        if let Ok(selector) = Selector::parse(&css)
            && let Some(content) = doc
                .select(&selector)
                .find_map(|element| element.value().attr("content"))
        {
            return Some(content.to_string());
        }
    }
    None
}

fn element_text(doc: &Html, css: &str) -> Option<String> {
    let selector = Selector::parse(css).ok()?;
    doc.select(&selector)
        .next()
        .map(|element| element.text().collect::<String>())
}

fn clean(value: &str) -> String {
    text::collapse_whitespace(value)
}

/// Normalize author strings such as `"Por  Ada Lovelace | Blog"`.
fn clean_author(value: &str) -> String {
    let mut cleaned = clean(value);
    for prefix in ["por ", "by ", "escrito por ", "posted by "] {
        if let Some(rest) = cleaned.to_lowercase().strip_prefix(prefix) {
            let offset = cleaned.len() - rest.len();
            cleaned = cleaned[offset..].to_string();
            break;
        }
    }
    if let Some((left, _)) = cleaned.split_once('|') {
        cleaned = left.trim().to_string();
    }
    cleaned
        .trim_matches(|c: char| c == '-' || c == '–' || c == '—' || c == ':')
        .trim()
        .to_string()
}

/// Resolve `href` against `base`, returning it unchanged when it is already
/// absolute or when either value is unusable.
#[must_use]
pub fn resolve_url(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.starts_with("mailto:")
        || href.starts_with("tel:")
    {
        return href.to_string();
    }
    match (url::Url::parse(base), url::Url::parse(href)) {
        (_, Ok(absolute)) => absolute.to_string(),
        (Ok(base_url), Err(_)) => base_url
            .join(href)
            .map_or_else(|_| href.to_string(), |joined| joined.to_string()),
        _ => href.to_string(),
    }
}

#[derive(Debug, Default)]
struct JsonLdMeta {
    headline: Option<String>,
    author: Option<String>,
    publisher: Option<String>,
    date_published: Option<String>,
}

impl JsonLdMeta {
    fn read(doc: &Html) -> Self {
        let Ok(selector) = Selector::parse("script[type=\"application/ld+json\"]") else {
            return Self::default();
        };
        for element in doc.select(&selector) {
            let raw = element.text().collect::<String>();
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            if let Some(meta) = Self::from_value(&value) {
                return meta;
            }
        }
        Self::default()
    }

    fn from_value(value: &serde_json::Value) -> Option<Self> {
        let candidates: Vec<&serde_json::Value> = match value {
            serde_json::Value::Array(items) => items.iter().collect(),
            serde_json::Value::Object(_) => {
                if let Some(graph) = value.get("@graph").and_then(|g| g.as_array()) {
                    graph.iter().collect()
                } else {
                    vec![value]
                }
            }
            _ => return None,
        };

        for item in candidates {
            let kind = item.get("@type").map(json_type_names).unwrap_or_default();
            let is_article = kind.iter().any(|name| {
                matches!(
                    name.as_str(),
                    "Article" | "NewsArticle" | "BlogPosting" | "TechArticle" | "Report"
                )
            });
            if !is_article {
                continue;
            }
            return Some(Self {
                headline: item
                    .get("headline")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                author: item.get("author").and_then(json_person_name),
                publisher: item
                    .get("publisher")
                    .and_then(|publisher| publisher.get("name"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                date_published: item
                    .get("datePublished")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            });
        }
        None
    }
}

fn json_type_names(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::String(name) => vec![name.clone()],
        serde_json::Value::Array(names) => names
            .iter()
            .filter_map(|name| name.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

fn json_person_name(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(name) => Some(name.clone()),
        serde_json::Value::Object(_) => value
            .get("name")
            .and_then(|name| name.as_str())
            .map(str::to_string),
        serde_json::Value::Array(people) => people.iter().find_map(json_person_name),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<!doctype html>
<html lang="es-ES">
<head>
  <title>Un título | Sitio</title>
  <meta property="og:title" content="Título OpenGraph">
  <meta property="og:site_name" content="Sitio Ejemplo">
  <meta property="og:description" content="Una descripción.">
  <meta property="article:published_time" content="2026-01-02T03:04:05Z">
  <meta name="author" content="Por Ada Lovelace | Blog">
  <link rel="canonical" href="/articulo">
</head>
<body><article><p>Cuerpo</p></article></body>
</html>"#;

    #[test]
    fn reads_opengraph_first() {
        let doc = Html::parse_document(PAGE);
        let meta = read_meta(&doc, "https://example.com/blog/articulo?utm=1");
        assert_eq!(meta.title.as_deref(), Some("Título OpenGraph"));
        assert_eq!(meta.site_name.as_deref(), Some("Sitio Ejemplo"));
        assert_eq!(meta.author.as_deref(), Some("Ada Lovelace"));
        assert_eq!(meta.published_at.as_deref(), Some("2026-01-02T03:04:05Z"));
        assert_eq!(meta.lang.as_deref(), Some("es-ES"));
        assert_eq!(
            meta.canonical.as_deref(),
            Some("https://example.com/articulo")
        );
        assert_eq!(meta.description.as_deref(), Some("Una descripción."));
    }

    #[test]
    fn falls_back_to_title_tag_and_host() {
        let html = r#"<html><head><title>  Sólo   título  </title></head><body></body></html>"#;
        let doc = Html::parse_document(html);
        let meta = read_meta(&doc, "https://www.example.org/a");
        assert_eq!(meta.title.as_deref(), Some("Sólo título"));
        assert_eq!(meta.site_name.as_deref(), Some("example.org"));
        assert!(meta.author.is_none());
        assert!(meta.canonical.is_none());
    }

    #[test]
    fn reads_json_ld_articles() {
        let html = r#"<html lang="en"><head>
          <script type="application/ld+json">
          {"@context":"https://schema.org","@graph":[
            {"@type":"WebSite","name":"Ignorado"},
            {"@type":"NewsArticle","headline":"Desde JSON-LD",
             "author":[{"@type":"Person","name":"Grace Hopper"}],
             "publisher":{"@type":"Organization","name":"Diario"},
             "datePublished":"2025-05-06T07:08:09Z"}
          ]}
          </script></head><body><p>x</p></body></html>"#;
        let doc = Html::parse_document(html);
        let meta = read_meta(&doc, "https://example.com/n");
        assert_eq!(meta.title.as_deref(), Some("Desde JSON-LD"));
        assert_eq!(meta.author.as_deref(), Some("Grace Hopper"));
        assert_eq!(meta.site_name.as_deref(), Some("Diario"));
        assert_eq!(meta.published_at.as_deref(), Some("2025-05-06T07:08:09Z"));
    }

    #[test]
    fn broken_json_ld_is_ignored() {
        let html = r#"<html><head><script type="application/ld+json">{oops</script>
          <title>Bien</title></head><body></body></html>"#;
        let doc = Html::parse_document(html);
        let meta = read_meta(&doc, "https://example.com");
        assert_eq!(meta.title.as_deref(), Some("Bien"));
    }

    #[test]
    fn time_element_is_used_when_meta_is_missing() {
        let html = r#"<html><head><title>x</title></head><body>
          <time datetime="2024-03-04T05:06:07Z">4 de marzo</time></body></html>"#;
        let doc = Html::parse_document(html);
        let meta = read_meta(&doc, "https://example.com");
        assert_eq!(meta.published_at.as_deref(), Some("2024-03-04T05:06:07Z"));
    }

    #[test]
    fn relative_urls_are_resolved() {
        assert_eq!(
            resolve_url("https://example.com/a/b", "/c"),
            "https://example.com/c"
        );
        assert_eq!(
            resolve_url("https://example.com/a/b", "img.png"),
            "https://example.com/a/img.png"
        );
        assert_eq!(resolve_url("https://example.com", "#top"), "#top");
        assert_eq!(
            resolve_url("https://example.com", "mailto:a@b.c"),
            "mailto:a@b.c"
        );
    }
}
