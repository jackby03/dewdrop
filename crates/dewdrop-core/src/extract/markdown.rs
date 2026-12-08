//! HTML to Markdown conversion.
//!
//! Deliberately dependency-free beyond the HTML parser: the renderer walks the
//! DOM and emits CommonMark-ish text that stays readable in any editor. It
//! covers the constructs that matter for articles (headings, paragraphs, lists,
//! quotes, code, links, images, tables) and ignores everything else.

use scraper::node::Node;
use scraper::{ElementRef, Html, Selector};

use super::meta::resolve_url;
use crate::text;

/// Knobs for one conversion.
#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    /// Base URL used to resolve relative links and images.
    pub base_url: String,
    /// Drop the first heading when it repeats the article title (it is already
    /// shown by the reader).
    pub drop_first_heading: Option<String>,
}

/// Convert the `<body>` of an HTML document to Markdown.
#[must_use]
pub fn html_to_markdown(html: &str, options: &RenderOptions) -> String {
    let document = Html::parse_document(html);
    let root = document
        .select(&selector("body"))
        .next()
        .unwrap_or_else(|| document.root_element());
    element_to_markdown(root, options)
}

/// Convert one element (and its subtree) to Markdown.
#[must_use]
pub fn element_to_markdown(root: ElementRef<'_>, options: &RenderOptions) -> String {
    let mut context = Context::new(options);
    context.render_children(root);
    finish(context.out)
}

struct Context<'a> {
    options: &'a RenderOptions,
    out: String,
    dropped_heading: bool,
}

impl<'a> Context<'a> {
    fn new(options: &'a RenderOptions) -> Self {
        Self {
            options,
            out: String::new(),
            dropped_heading: false,
        }
    }

    fn render_children(&mut self, element: ElementRef<'_>) {
        for child in element.children() {
            match child.value() {
                Node::Text(node) => self.push_text(&node.text),
                Node::Element(_) => {
                    if let Some(child) = ElementRef::wrap(child) {
                        self.render(child);
                    }
                }
                _ => {}
            }
        }
    }

    /// Render children into a detached buffer, leaving the main output alone.
    fn capture_children(&mut self, element: ElementRef<'_>) -> String {
        let saved = std::mem::take(&mut self.out);
        self.render_children(element);
        std::mem::replace(&mut self.out, saved)
    }

    fn render(&mut self, element: ElementRef<'_>) {
        let name = element.value().name();
        if is_noise(&element) {
            return;
        }

        match name {
            "br" => self.out.push_str("  \n"),
            "hr" => {
                self.blank_line();
                self.out.push_str("---");
                self.blank_line();
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.render_heading(element, name),
            "p" => {
                self.blank_line();
                self.render_children(element);
                self.blank_line();
            }
            "blockquote" => {
                self.blank_line();
                let inner = self.capture_children(element);
                self.push_quote(&inner);
                self.blank_line();
            }
            "ul" | "ol" => {
                self.blank_line();
                self.render_list(element, name == "ol");
                self.blank_line();
            }
            "pre" => {
                self.blank_line();
                self.render_pre(element);
                self.blank_line();
            }
            "code" => {
                let code = element.text().collect::<String>();
                self.push_inline_code(&code);
            }
            "table" => {
                self.blank_line();
                self.render_table(element);
                self.blank_line();
            }
            "a" => self.render_link(element),
            "img" => self.render_image(element),
            "strong" | "b" => self.render_wrapped(element, "**"),
            "em" | "i" => self.render_wrapped(element, "*"),
            "del" | "s" | "strike" => self.render_wrapped(element, "~~"),
            "div" | "section" | "article" | "main" | "header" | "figure" | "figcaption" | "dl"
            | "dt" | "dd" | "details" | "summary" | "body" | "html" => {
                self.blank_line();
                self.render_children(element);
                self.blank_line();
            }
            _ => self.render_children(element),
        }
    }

    fn render_heading(&mut self, element: ElementRef<'_>, name: &str) {
        let level = name
            .trim_start_matches('h')
            .parse::<usize>()
            .unwrap_or(1)
            .clamp(1, 6);

        if !self.dropped_heading
            && let Some(wanted) = &self.options.drop_first_heading
        {
            let heading = element.text().collect::<String>();
            if comparable(&heading) == comparable(wanted) && !heading.trim().is_empty() {
                self.dropped_heading = true;
                return;
            }
        }

        self.blank_line();
        self.out.push_str(&"#".repeat(level));
        self.out.push(' ');
        self.render_children(element);
        self.blank_line();
    }

    fn render_list(&mut self, element: ElementRef<'_>, ordered: bool) {
        let mut index = 1usize;
        for child in element.children() {
            let Some(item) = ElementRef::wrap(child) else {
                continue;
            };
            if item.value().name() != "li" {
                continue;
            }
            if is_noise(&item) {
                continue;
            }
            let inner = self.capture_children(item);
            let content = inner.trim();
            if content.is_empty() {
                continue;
            }
            let marker = if ordered {
                format!("{index}. ")
            } else {
                "- ".to_string()
            };
            index += 1;

            let mut lines = content.lines();
            if let Some(first) = lines.next() {
                self.out.push_str(&marker);
                self.out.push_str(first.trim());
                self.out.push('\n');
            }
            for line in lines {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                self.out.push_str("  ");
                self.out.push_str(trimmed);
                self.out.push('\n');
            }
        }
    }

    fn render_pre(&mut self, element: ElementRef<'_>) {
        let code = element.text().collect::<String>();
        let code = code.trim_matches('\n');
        if code.trim().is_empty() {
            return;
        }
        let fence = fence_for(code);
        let language = code_language(element);
        self.out.push_str(&fence);
        if let Some(language) = language {
            self.out.push_str(&language);
        }
        self.out.push('\n');
        self.out.push_str(code);
        if !code.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.push_str(&fence);
        self.out.push('\n');
    }

    fn render_table(&mut self, element: ElementRef<'_>) {
        let Ok(row_selector) = Selector::parse("tr") else {
            return;
        };
        let mut rows = 0usize;
        for row in element.select(&row_selector) {
            if inside_nested_table(&row, element) {
                continue;
            }
            let mut cells: Vec<String> = Vec::new();
            let mut has_header = false;
            for cell in row.children() {
                let Some(cell) = ElementRef::wrap(cell) else {
                    continue;
                };
                let name = cell.value().name();
                if name != "td" && name != "th" {
                    continue;
                }
                if name == "th" {
                    has_header = true;
                }
                let content = self.capture_children(cell);
                let flattened = text::collapse_whitespace(&content.replace('|', "\\|"));
                cells.push(flattened);
            }
            if cells.is_empty() {
                continue;
            }
            self.out.push('|');
            for cell in &cells {
                self.out.push(' ');
                self.out.push_str(cell);
                self.out.push_str(" |");
            }
            self.out.push('\n');
            if rows == 0 && has_header {
                self.out.push('|');
                for _ in &cells {
                    self.out.push_str(" --- |");
                }
                self.out.push('\n');
            }
            rows += 1;
        }
    }

    fn render_link(&mut self, element: ElementRef<'_>) {
        let href = element
            .value()
            .attr("href")
            .map(|href| resolve_url(&self.options.base_url, href))
            .unwrap_or_default();
        let label = self.capture_children(element);
        let label = label.trim().to_string();

        if label.is_empty() {
            if href.starts_with("http") {
                self.out.push_str(&format!("<{href}>"));
            }
            return;
        }
        if href.is_empty() || href.starts_with('#') || href.starts_with("javascript:") {
            self.out.push_str(&label);
            return;
        }
        self.out.push('[');
        self.out.push_str(&label);
        self.out.push_str("](");
        self.out.push_str(&href);
        self.out.push(')');
    }

    fn render_image(&mut self, element: ElementRef<'_>) {
        let alt = element.value().attr("alt").unwrap_or_default().trim();
        let source = element
            .value()
            .attr("src")
            .or_else(|| element.value().attr("data-src"))
            .or_else(|| element.value().attr("data-original"))
            .unwrap_or_default()
            .trim();

        if source.is_empty() || source.starts_with("data:") {
            if !alt.is_empty() {
                self.out.push_str(alt);
            }
            return;
        }
        let resolved = resolve_url(&self.options.base_url, source);
        self.out.push_str("![");
        self.out.push_str(alt);
        self.out.push_str("](");
        self.out.push_str(&resolved);
        self.out.push(')');
    }

    fn render_wrapped(&mut self, element: ElementRef<'_>, marker: &str) {
        let inner = self.capture_children(element);
        let inner = inner.trim();
        if inner.is_empty() {
            return;
        }
        self.out.push_str(marker);
        self.out.push_str(inner);
        self.out.push_str(marker);
    }

    fn push_inline_code(&mut self, raw: &str) {
        let code = raw.trim();
        if code.is_empty() {
            return;
        }
        let fence = if code.contains('`') { "``" } else { "`" };
        self.out.push_str(fence);
        self.out.push_str(&text::collapse_whitespace(code));
        self.out.push_str(fence);
    }

    fn push_text(&mut self, raw: &str) {
        let mut last_was_space =
            self.out.is_empty() || self.out.ends_with(' ') || self.out.ends_with('\n');
        for ch in raw.chars() {
            if ch.is_whitespace() {
                if !last_was_space {
                    self.out.push(' ');
                    last_was_space = true;
                }
            } else {
                self.out.push(ch);
                last_was_space = false;
            }
        }
    }

    fn push_quote(&mut self, inner: &str) {
        let trimmed = inner.trim();
        if trimmed.is_empty() {
            return;
        }
        for line in trimmed.lines() {
            self.out.push_str("> ");
            self.out.push_str(line.trim_end());
            self.out.push('\n');
        }
    }

    /// Ensure the next block starts on a fresh paragraph.
    fn blank_line(&mut self) {
        let trimmed = self.out.trim_end().len();
        self.out.truncate(trimmed);
        if self.out.is_empty() {
            return;
        }
        self.out.push_str("\n\n");
    }
}

fn selector(css: &str) -> Selector {
    Selector::parse(css)
        .unwrap_or_else(|_| Selector::parse("body").expect("selector «body» válido"))
}

/// Elements that never belong to the readable article.
#[must_use]
pub fn is_noise(element: &ElementRef<'_>) -> bool {
    let name = element.value().name();
    if matches!(
        name,
        "script"
            | "style"
            | "noscript"
            | "template"
            | "svg"
            | "canvas"
            | "iframe"
            | "form"
            | "button"
            | "input"
            | "select"
            | "textarea"
            | "nav"
            | "aside"
            | "footer"
            | "menu"
            | "dialog"
    ) {
        return true;
    }

    let mut haystack = String::new();
    if let Some(id) = element.value().id() {
        haystack.push_str(id);
    }
    for class in element.value().classes() {
        haystack.push(' ');
        haystack.push_str(class);
    }
    if haystack.is_empty() {
        return false;
    }
    let haystack = haystack.to_ascii_lowercase();
    const NOISE_HINTS: [&str; 26] = [
        "sidebar",
        "footer",
        "share-",
        "sharing",
        "social",
        "comment",
        "related",
        "promo",
        "newsletter",
        "cookie",
        "banner",
        "advert",
        "sponsor",
        "subscribe",
        "paywall",
        "popup",
        "modal",
        "breadcrumb",
        "pagination",
        "skip-link",
        "sr-only",
        "visually-hidden",
        "author-bio",
        "adsbygoogle",
        "adslot",
        "ad-container",
    ];
    NOISE_HINTS.iter().any(|hint| haystack.contains(hint))
}

fn code_language(element: ElementRef<'_>) -> Option<String> {
    let candidates = element
        .select(&selector("code"))
        .next()
        .map(|code| code.value().classes().collect::<Vec<_>>())
        .unwrap_or_default();
    for class in candidates {
        if let Some(language) = class
            .strip_prefix("language-")
            .or_else(|| class.strip_prefix("lang-"))
        {
            let cleaned: String = language
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '-' | '_'))
                .collect();
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

fn fence_for(code: &str) -> String {
    let mut longest = 0usize;
    let mut current = 0usize;
    for ch in code.chars() {
        if ch == '`' {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }
    "`".repeat((longest + 1).max(3))
}

fn inside_nested_table(row: &ElementRef<'_>, table: ElementRef<'_>) -> bool {
    let table_id = format!("{:?}", table.value().id());
    let mut current = row.parent();
    while let Some(node) = current {
        if let Some(element) = ElementRef::wrap(node)
            && element.value().name() == "table"
            && format!("{:?}", element.value().id()) != table_id
        {
            return true;
        }
        current = node.parent();
    }
    false
}

fn comparable(value: &str) -> String {
    // Page titles usually carry a site suffix (`Título | Sitio`); compare only
    // the longest meaningful part so the article `<h1>` is still recognised.
    let mut parts: Vec<&str> = value
        .split(['|', '–', '—', '·', '•', '»', '«'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    parts.sort_by_key(|part| std::cmp::Reverse(part.chars().count()));
    let chosen = parts.first().copied().unwrap_or(value);
    let mut out = String::with_capacity(chosen.len());
    for ch in chosen.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
        }
    }
    out
}

fn finish(raw: String) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut blank_run = 0usize;
    for line in raw.split('\n') {
        let line = line.trim_end_matches([' ', '\t']);
        if line.is_empty() {
            blank_run += 1;
            continue;
        }
        if blank_run > 0 && !out.is_empty() {
            out.push('\n');
        }
        blank_run = 0;
        out.push_str(line);
        out.push('\n');
    }
    // Hard line breaks ("  \n") are meaningful in Markdown; restore the ones
    // that survived the trim above.
    let out = out.trim_end_matches('\n').to_string();
    if out.is_empty() {
        return String::new();
    }
    format!("{out}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(html: &str) -> String {
        html_to_markdown(
            &format!("<html><body>{html}</body></html>"),
            &RenderOptions::default(),
        )
    }

    #[test]
    fn headings_paragraphs_and_emphasis() {
        let out =
            md("<h1>Título</h1><p>Texto con <strong>negrita</strong> y <em>cursiva</em>.</p>");
        assert!(out.contains("# Título"));
        assert!(out.contains("Texto con **negrita** y *cursiva*."));
    }

    #[test]
    fn links_are_resolved_against_the_base_url() {
        let options = RenderOptions {
            base_url: "https://example.com/blog/post".into(),
            ..RenderOptions::default()
        };
        let out = html_to_markdown(
            r##"<html><body><p>Ver <a href="/otro">otro</a> y <a href="#nota">nota</a>.</p></body></html>"##,
            &options,
        );
        assert!(out.contains("[otro](https://example.com/otro)"));
        assert!(out.contains("nota"));
        assert!(!out.contains("](#nota)"));
    }

    #[test]
    fn images_keep_alt_text_and_skip_data_uris() {
        let out = md(
            r#"<p><img src="foto.png" alt="Una foto"><img src="data:image/png;base64,AAA" alt="Inline"></p>"#,
        );
        assert!(out.contains("![Una foto](foto.png)"));
        assert!(!out.contains("data:image"));
        assert!(out.contains("Inline"));
    }

    #[test]
    fn nested_lists_are_indented() {
        let out = md("<ul><li>uno<ul><li>sub</li></ul></li><li>dos</li></ul>");
        assert!(out.contains("- uno"), "{out}");
        assert!(out.contains("- sub"), "{out}");
        assert!(out.contains("- dos"), "{out}");
        let sub_line = out.lines().find(|line| line.contains("sub")).unwrap();
        assert!(sub_line.starts_with("  "), "{sub_line:?}");
    }

    #[test]
    fn ordered_lists_are_numbered() {
        let out = md("<ol><li>primero</li><li>segundo</li></ol>");
        assert!(out.contains("1. primero"));
        assert!(out.contains("2. segundo"));
    }

    #[test]
    fn pre_blocks_get_fences_and_language() {
        let out = md(r#"<pre><code class="language-rust">let x = 1;
let y = 2;</code></pre>"#);
        assert!(out.starts_with("```rust"), "{out}");
        assert!(out.contains("let x = 1;"));
        assert!(out.trim_end().ends_with("```"));
    }

    #[test]
    fn code_with_backticks_uses_a_longer_fence() {
        let out = md("<pre><code>a ``` b</code></pre>");
        assert!(out.starts_with("````"), "{out}");
    }

    #[test]
    fn blockquotes_are_prefixed() {
        let out = md("<blockquote><p>Una cita<br>en dos líneas</p></blockquote>");
        assert!(out.contains("> Una cita"));
        assert!(out.contains("> en dos líneas"));
    }

    #[test]
    fn tables_become_pipe_rows() {
        let out = md("<table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>");
        assert!(out.contains("| a | b |"));
        assert!(out.contains("| --- | --- |"));
        assert!(out.contains("| 1 | 2 |"));
    }

    #[test]
    fn noise_elements_are_dropped() {
        let out = md(
            r#"<nav>menú</nav><p>cuerpo</p><aside class="sidebar">lateral</aside>
               <div class="share-buttons">comparte</div><footer>pie</footer>
               <script>console.log(1)</script><style>.a{}</style>"#,
        );
        assert!(out.contains("cuerpo"));
        for noise in ["menú", "lateral", "comparte", "pie", "console", ".a{}"] {
            assert!(!out.contains(noise), "{noise} should be dropped: {out}");
        }
    }

    #[test]
    fn first_heading_matching_the_title_is_dropped() {
        let options = RenderOptions {
            drop_first_heading: Some("Título | Sitio".into()),
            ..RenderOptions::default()
        };
        let out = html_to_markdown(
            "<html><body><h1>Título</h1><h1>Otro</h1><p>x</p></body></html>",
            &options,
        );
        assert!(!out.contains("# Título"));
        assert!(out.contains("# Otro"));
    }

    #[test]
    fn whitespace_is_collapsed_and_output_trimmed() {
        let out = md("<p>  mucho     espacio\n\n y   saltos </p><p></p><p></p>");
        assert_eq!(out.trim(), "mucho espacio y saltos");
        assert!(out.ends_with('\n'));
        assert!(!out.contains("\n\n\n"));
    }

    #[test]
    fn inline_code_is_backticked() {
        let out = md("<p>Usa <code>cargo test</code> siempre.</p>");
        assert!(out.contains("`cargo test`"));
    }

    #[test]
    fn empty_html_produces_empty_markdown() {
        assert_eq!(md(""), "");
        assert_eq!(md("<div></div>"), "");
    }
}
