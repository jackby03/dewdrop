//! Content extraction heuristics.
//!
//! A full Readability port is out of scope (and the project explicitly does not
//! promise pixel-perfect capture of every site), so this module implements the
//! parts that matter:
//!
//! 1. metadata from OpenGraph / JSON-LD / standard tags,
//! 2. a scored search for the element that most likely holds the article,
//! 3. a render pass that skips navigation, sharing widgets, comments and ads.
//!
//! When no candidate beats the threshold the whole `<body>` is used, which
//! degrades gracefully on unusual pages.

use scraper::{ElementRef, Html, Selector};

use super::markdown::{RenderOptions, element_to_markdown, is_noise};
use super::meta::{PageMeta, read_meta};
use crate::text;

/// Candidates are ignored when they hold less text than this.
const MIN_CANDIDATE_BYTES: usize = 400;
/// Minimum score to trust a candidate over `<body>`.
const MIN_SCORE: f64 = 55.0;
/// Below this many characters the rendered result is considered empty.
const MIN_RENDER_CHARS: usize = 200;

/// Result of analysing one page.
#[derive(Debug, Clone)]
pub struct Extraction {
    /// Metadata found in the document head.
    pub meta: PageMeta,
    /// Readable Markdown.
    pub markdown: String,
    /// True when the scored candidate was not trustworthy and `<body>` was used.
    pub used_fallback: bool,
}

impl Extraction {
    /// Best available title: metadata, then the first heading, then empty.
    #[must_use]
    pub fn title(&self) -> String {
        if let Some(title) = &self.meta.title
            && !title.trim().is_empty()
        {
            return title.trim().to_string();
        }
        for line in self.markdown.lines() {
            if let Some(heading) = line.strip_prefix("# ") {
                return heading.trim().to_string();
            }
        }
        String::new()
    }

    /// Whether nothing readable could be recovered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.markdown.trim().is_empty()
    }
}

/// Analyse `html` as fetched from `url`.
#[must_use]
pub fn extract_from_html(html: &str, url: &str) -> Extraction {
    let document = Html::parse_document(html);
    let meta = read_meta(&document, url);
    let base_url = meta
        .canonical
        .clone()
        .filter(|canonical| canonical.starts_with("http"))
        .unwrap_or_else(|| url.to_string());

    let options = RenderOptions {
        base_url,
        drop_first_heading: meta.title.as_deref().map(title_core),
    };

    let body = body_root(&document);
    let (root, candidate_score) = pick_root(&document, body);
    let mut used_fallback = candidate_score.is_none();
    let mut markdown = element_to_markdown(root, &options);

    if markdown.trim().chars().count() < MIN_RENDER_CHARS {
        let from_body = element_to_markdown(body, &options);
        if from_body.trim().chars().count() > markdown.trim().chars().count() {
            markdown = from_body;
            used_fallback = true;
        }
    }

    if markdown.trim().chars().count() < MIN_RENDER_CHARS
        && let Some(description) = &meta.description
    {
        let description = text::collapse_whitespace(description);
        if !description.is_empty() {
            markdown = format!("{description}\n");
            used_fallback = true;
        }
    }

    Extraction {
        meta,
        markdown,
        used_fallback,
    }
}

fn body_root(document: &Html) -> ElementRef<'_> {
    document
        .select(&selector("body"))
        .next()
        .unwrap_or_else(|| document.root_element())
}

/// Pick the element that most likely holds the article.
///
/// Returns the element and, when it came from scoring, its score. `None` means
/// the body was used as a fallback.
fn pick_root<'a>(document: &'a Html, body: ElementRef<'a>) -> (ElementRef<'a>, Option<f64>) {
    let candidates = selector(
        r#"article, main, [role="main"], [itemprop="articleBody"], .post-content,
           .entry-content, .article-content, .article-body, .post-body, .markdown-body,
           .prose, #content, #main, .content, .page-content, .story-body"#,
    );

    let mut best: Option<(f64, ElementRef<'a>)> = None;
    for element in document.select(&candidates) {
        if is_noise(&element) {
            continue;
        }
        let text_len: usize = element.text().map(str::len).sum();
        if text_len < MIN_CANDIDATE_BYTES {
            continue;
        }
        let score = score_candidate(&element, text_len);
        if best.as_ref().is_none_or(|(current, _)| score > *current) {
            best = Some((score, element));
        }
    }

    match best {
        Some((score, element)) if score >= MIN_SCORE => (element, Some(score)),
        _ => (body, None),
    }
}

fn score_candidate(element: &ElementRef<'_>, text_len: usize) -> f64 {
    let tag_bonus = match element.value().name() {
        "article" => 60.0,
        "main" => 40.0,
        "section" => 10.0,
        _ => 0.0,
    };

    let link_bytes: usize = element
        .select(&selector("a"))
        .map(|link| link.text().map(str::len).sum::<usize>())
        .sum();
    let link_density = (link_bytes as f64 / text_len.max(1) as f64).min(1.0);
    let paragraphs = element.select(&selector("p")).take(300).count() as f64;
    let has_heading = element.select(&selector("h1, h2")).next().is_some();

    let hint_bonus = class_hint(element);
    let size_bonus = (text_len as f64 / 200.0).min(40.0);

    (1.0 - link_density) * 120.0
        + paragraphs * 6.0
        + tag_bonus
        + if has_heading { 8.0 } else { 0.0 }
        + hint_bonus
        + size_bonus
}

fn class_hint(element: &ElementRef<'_>) -> f64 {
    let mut haystack = String::new();
    if let Some(id) = element.value().id() {
        haystack.push_str(id);
    }
    for class in element.value().classes() {
        haystack.push(' ');
        haystack.push_str(class);
    }
    let haystack = haystack.to_ascii_lowercase();
    if haystack.is_empty() {
        return 0.0;
    }
    let positive = [
        "article", "content", "post", "entry", "story", "prose", "markdown", "body", "main",
    ];
    let negative = [
        "comment", "sidebar", "footer", "share", "related", "teaser", "card",
    ];
    let mut bonus = 0.0;
    if positive.iter().any(|hint| haystack.contains(hint)) {
        bonus += 15.0;
    }
    if negative.iter().any(|hint| haystack.contains(hint)) {
        bonus -= 40.0;
    }
    bonus
}

/// Longest meaningful part of a page title, used to detect a duplicated `<h1>`.
fn title_core(title: &str) -> String {
    let title = title.trim();
    let mut parts: Vec<&str> = title
        .split(['|', '–', '—', '·', '•', '«', '»'])
        .map(str::trim)
        .filter(|part| part.chars().count() >= 3)
        .collect();
    if parts.is_empty() {
        return title.to_string();
    }
    parts.sort_by_key(|part| std::cmp::Reverse(part.chars().count()));
    parts[0].to_string()
}

fn selector(css: &str) -> Selector {
    Selector::parse(css)
        .unwrap_or_else(|_| Selector::parse("body").expect("selector «body» válido"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article_page() -> String {
        let body = "Este es el párrafo principal del artículo, con suficiente texto para que la \
                    heurística lo considere contenido real y no descarte el candidato. "
            .repeat(6);
        format!(
            r#"<!doctype html>
<html lang="es">
<head>
  <title>Un buen artículo | Diario Ejemplo</title>
  <meta property="og:title" content="Un buen artículo">
  <meta property="og:site_name" content="Diario Ejemplo">
  <meta property="article:published_time" content="2026-02-03T04:05:06Z">
  <meta name="author" content="Ada Lovelace">
</head>
<body>
  <header><nav><a href="/">Inicio</a><a href="/seccion">Sección</a></nav></header>
  <div class="banner">Suscríbete</div>
  <main>
    <article class="post-content">
      <h1>Un buen artículo</h1>
      <p>{body}</p>
      <h2>Una sección</h2>
      <p>{body}</p>
      <ul><li>punto uno</li><li>punto dos</li></ul>
      <blockquote>Una cita memorable.</blockquote>
      <div class="share-buttons">Compartir en redes</div>
    </article>
    <aside class="sidebar">Más leído</aside>
  </main>
  <footer>Pie de página</footer>
  <script>window.analytics = 1;</script>
</body>
</html>"#
        )
    }

    #[test]
    fn extracts_article_content_and_ignores_chrome() {
        let extraction = extract_from_html(&article_page(), "https://diario.example/articulo");
        assert_eq!(extraction.title(), "Un buen artículo");
        assert_eq!(extraction.meta.author.as_deref(), Some("Ada Lovelace"));
        assert_eq!(
            extraction.meta.published_at.as_deref(),
            Some("2026-02-03T04:05:06Z")
        );

        let markdown = &extraction.markdown;
        assert!(markdown.contains("párrafo principal"));
        assert!(markdown.contains("## Una sección"));
        assert!(markdown.contains("- punto uno"));
        assert!(markdown.contains("> Una cita memorable."));
        assert!(
            !markdown.contains("Un buen artículo\n\n"),
            "title heading dropped"
        );
        for noise in [
            "Inicio",
            "Suscríbete",
            "Compartir",
            "Más leído",
            "Pie de página",
        ] {
            assert!(
                !markdown.contains(noise),
                "{noise} leaked into markdown: {markdown}"
            );
        }
        assert!(!extraction.used_fallback);
    }

    #[test]
    fn pages_without_markup_fall_back_to_body() {
        let body = "Sólo texto plano sin etiquetas semánticas. ".repeat(20);
        let html = format!(
            "<html><head><title>Simple</title></head><body><div>{body}</div></body></html>"
        );
        let extraction = extract_from_html(&html, "https://example.com/simple");
        assert!(extraction.used_fallback);
        assert!(extraction.markdown.contains("Sólo texto plano"));
        assert_eq!(extraction.title(), "Simple");
    }

    #[test]
    fn very_short_pages_fall_back_to_the_description() {
        let html = r#"<html><head><title>Corto</title>
            <meta name="description" content="Una descripción breve pero útil.">
            </head><body><div>hola</div></body></html>"#;
        let extraction = extract_from_html(html, "https://example.com/corto");
        assert!(extraction.used_fallback);
        assert!(extraction.markdown.contains("Una descripción breve"));
    }

    #[test]
    fn empty_documents_do_not_panic() {
        let extraction = extract_from_html("", "https://example.com");
        assert!(extraction.is_empty());
        assert_eq!(extraction.title(), "");
    }

    #[test]
    fn title_core_strips_site_suffix() {
        assert_eq!(title_core("Título largo | Sitio"), "Título largo");
        assert_eq!(title_core("Sitio – Título largo"), "Título largo");
        assert_eq!(title_core("Solo título"), "Solo título");
        assert_eq!(title_core("ab | cd"), "ab | cd");
    }

    #[test]
    fn nested_candidates_choose_the_richest_one() {
        let paragraph = "Contenido sustancial con palabras suficientes. ".repeat(10);
        let html = format!(
            r#"<html><body><main><div class="content"><p>{paragraph}</p>
               <div class="content"><p>{paragraph}</p></div></div></main></body></html>"#
        );
        let extraction = extract_from_html(&html, "https://example.com/x");
        assert!(extraction.markdown.contains("Contenido sustancial"));
        assert!(extraction.markdown.matches("Contenido sustancial").count() >= 2);
    }
}
