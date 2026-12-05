//! A small Markdown renderer for egui.
//!
//! The library guarantees a documented subset of CommonMark (`docs/data-format.md`),
//! so the reader implements exactly that subset instead of pulling a full parser:
//! headings, paragraphs, emphasis, inline code, links, images (as links), lists,
//! block quotes, fenced code and simple tables.
//!
//! Rendering uses `horizontal_wrapped` with zero item spacing so a paragraph reads
//! as continuous text while links stay clickable.

// The inline scanner reads better as nested `if`s than as one long condition.
#![allow(clippy::collapsible_if)]

use egui::{Align, FontId, Layout, Margin, RichText, Ui, vec2};

use crate::theme::Look;

/// Render a Markdown document into `ui`.
pub fn render(ui: &mut Ui, markdown: &str, style: &Look) {
    let blocks = parse(markdown);
    let mut counter = 0usize;
    render_blocks(ui, &blocks, style, &mut counter);
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Block {
    Heading {
        level: usize,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    List(Vec<ListItem>),
    Quote(Vec<Block>),
    Code {
        language: Option<String>,
        text: String,
    },
    Table {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
struct ListItem {
    depth: usize,
    marker: String,
    spans: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq)]
enum Span {
    Text(String),
    Strong(String),
    Emphasis(String),
    Code(String),
    Link { text: String, url: String },
    Image { alt: String, src: String },
}

fn parse(markdown: &str) -> Vec<Block> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut blocks = Vec::new();
    let mut index = 0usize;
    let mut paragraph: Vec<String> = Vec::new();

    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            flush_paragraph(&mut paragraph, &mut blocks);
            index += 1;
            continue;
        }

        // Fenced code.
        if let Some(fence) = fence_marker(trimmed) {
            flush_paragraph(&mut paragraph, &mut blocks);
            let language = trimmed.trim_start_matches('`').trim().to_string();
            let mut body = Vec::new();
            index += 1;
            while index < lines.len() && !lines[index].trim_start().starts_with(&fence) {
                body.push(lines[index]);
                index += 1;
            }
            index += 1; // closing fence
            blocks.push(Block::Code {
                language: (!language.is_empty()).then_some(language),
                text: body.join("\n"),
            });
            continue;
        }

        // Heading.
        if let Some((level, text)) = heading(trimmed) {
            flush_paragraph(&mut paragraph, &mut blocks);
            blocks.push(Block::Heading {
                level,
                spans: parse_inline(text),
            });
            index += 1;
            continue;
        }

        // Horizontal rule.
        if is_rule(trimmed) {
            flush_paragraph(&mut paragraph, &mut blocks);
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }

        // Block quote.
        if trimmed.starts_with('>') {
            flush_paragraph(&mut paragraph, &mut blocks);
            let mut inner = Vec::new();
            while index < lines.len() {
                let candidate = lines[index].trim_start();
                let Some(rest) = candidate.strip_prefix('>') else {
                    break;
                };
                inner.push(rest.strip_prefix(' ').unwrap_or(rest));
                index += 1;
            }
            blocks.push(Block::Quote(parse(&inner.join("\n"))));
            continue;
        }

        // Table.
        if looks_like_table_row(trimmed) && index + 1 < lines.len() {
            let next = lines[index + 1].trim();
            if looks_like_table_row(next) && is_table_separator(next) {
                flush_paragraph(&mut paragraph, &mut blocks);
                let header = split_row(trimmed);
                index += 2;
                let mut rows = Vec::new();
                while index < lines.len() && looks_like_table_row(lines[index].trim()) {
                    rows.push(split_row(lines[index].trim()));
                    index += 1;
                }
                blocks.push(Block::Table { header, rows });
                continue;
            }
        }

        // List item.
        if let Some((depth, marker, text)) = list_item(line) {
            flush_paragraph(&mut paragraph, &mut blocks);
            let mut items = Vec::new();
            let mut pending = (depth, marker, text);
            loop {
                let (depth, marker, text) = pending;
                let mut full = text.to_string();
                index += 1;
                // Continuation lines indented under the item.
                while index < lines.len() {
                    let candidate = lines[index];
                    if candidate.trim().is_empty() {
                        break;
                    }
                    if list_item(candidate).is_some()
                        || heading(candidate.trim()).is_some()
                        || candidate.trim().starts_with('>')
                    {
                        break;
                    }
                    let indent = candidate.len() - candidate.trim_start().len();
                    if indent == 0 {
                        break;
                    }
                    full.push(' ');
                    full.push_str(candidate.trim());
                    index += 1;
                }
                items.push(ListItem {
                    depth,
                    marker,
                    spans: parse_inline(&full),
                });
                match lines.get(index).and_then(|line| list_item(line)) {
                    Some(next) => pending = next,
                    None => break,
                }
            }
            blocks.push(Block::List(items));
            continue;
        }

        paragraph.push(trimmed.to_string());
        index += 1;
    }

    flush_paragraph(&mut paragraph, &mut blocks);
    blocks
}

fn flush_paragraph(pending: &mut Vec<String>, blocks: &mut Vec<Block>) {
    if pending.is_empty() {
        return;
    }
    let text = pending.join(" ");
    pending.clear();
    blocks.push(Block::Paragraph(parse_inline(&text)));
}

fn fence_marker(trimmed: &str) -> Option<String> {
    let ticks = trimmed.chars().take_while(|c| *c == '`').count();
    if ticks >= 3 {
        Some("`".repeat(ticks))
    } else {
        None
    }
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = line[level..].strip_prefix(' ')?;
    Some((level, rest.trim()))
}

fn is_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 3 {
        return false;
    }
    let Some(first) = compact.chars().next() else {
        return false;
    };
    matches!(first, '-' | '*' | '_') && compact.chars().all(|c| c == first)
}

fn list_item(line: &str) -> Option<(usize, String, String)> {
    let indent = line.len() - line.trim_start().len();
    let trimmed = line.trim_start();
    let depth = indent / 2;

    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        return Some((depth, "•".to_string(), rest.trim().to_string()));
    }

    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        let rest = &trimmed[digits..];
        if let Some(text) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((
                depth,
                format!("{}.", &trimmed[..digits]),
                text.trim().to_string(),
            ));
        }
    }
    None
}

fn looks_like_table_row(trimmed: &str) -> bool {
    trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() > 2
}

fn is_table_separator(trimmed: &str) -> bool {
    trimmed.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn split_row(trimmed: &str) -> Vec<String> {
    trimmed
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn parse_inline(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans = Vec::new();
    let mut buffer = String::new();
    let mut index = 0usize;

    while index < chars.len() {
        // Image: ![alt](src)
        if chars[index] == '!' && chars.get(index + 1) == Some(&'[') {
            if let Some((alt, target, next)) = parse_link(&chars, index + 1) {
                flush_buffer(&mut buffer, &mut spans);
                spans.push(Span::Image { alt, src: target });
                index = next;
                continue;
            }
        }

        // Link: [text](url)
        if chars[index] == '[' {
            if let Some((label, target, next)) = parse_link(&chars, index) {
                flush_buffer(&mut buffer, &mut spans);
                spans.push(Span::Link {
                    text: label,
                    url: target,
                });
                index = next;
                continue;
            }
        }

        // Inline code.
        if chars[index] == '`' {
            if let Some(end) = find_char(&chars, index + 1, '`') {
                flush_buffer(&mut buffer, &mut spans);
                spans.push(Span::Code(chars[index + 1..end].iter().collect()));
                index = end + 1;
                continue;
            }
        }

        // Emphasis. A delimiter only opens emphasis when it is followed by
        // non-space content, and only closes it when it follows non-space text:
        // that keeps `2 * 3 = 6` as plain text.
        if chars[index] == '*' {
            let strong = chars.get(index + 1) == Some(&'*');
            let marker: Vec<char> = if strong { vec!['*', '*'] } else { vec!['*'] };
            let content_start = index + marker.len();
            let opens = chars
                .get(content_start)
                .is_some_and(|next| !next.is_whitespace());
            if opens && let Some(end) = find_closing(&chars, content_start, &marker) {
                flush_buffer(&mut buffer, &mut spans);
                let inner: String = chars[content_start..end].iter().collect();
                spans.push(if strong {
                    Span::Strong(inner)
                } else {
                    Span::Emphasis(inner)
                });
                index = end + marker.len();
                continue;
            }
        }

        // Strikethrough is rendered as plain text.
        if chars[index] == '~' && chars.get(index + 1) == Some(&'~') {
            let opens = chars
                .get(index + 2)
                .is_some_and(|next| !next.is_whitespace());
            if opens && let Some(end) = find_closing(&chars, index + 2, &['~', '~']) {
                flush_buffer(&mut buffer, &mut spans);
                spans.push(Span::Text(chars[index + 2..end].iter().collect()));
                index = end + 2;
                continue;
            }
        }

        buffer.push(chars[index]);
        index += 1;
    }

    flush_buffer(&mut buffer, &mut spans);
    spans
}

fn flush_buffer(buffer: &mut String, spans: &mut Vec<Span>) {
    if buffer.is_empty() {
        return;
    }
    let text = std::mem::take(buffer);
    if let Some(Span::Text(previous)) = spans.last_mut() {
        previous.push_str(&text);
        return;
    }
    spans.push(Span::Text(text));
}

fn find_char(chars: &[char], from: usize, wanted: char) -> Option<usize> {
    (from..chars.len()).find(|index| chars[*index] == wanted)
}

/// Find the closing run of `marker` that follows non-space text.
fn find_closing(chars: &[char], from: usize, marker: &[char]) -> Option<usize> {
    if marker.is_empty() || chars.len() < marker.len() {
        return None;
    }
    (from + 1..=chars.len().saturating_sub(marker.len())).find(|start| {
        chars[*start..*start + marker.len()] == *marker && !chars[*start - 1].is_whitespace()
    })
}

/// Parse `[text](target)` starting at the `[`.
fn parse_link(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let mut depth = 0usize;
    let mut end_text = None;
    let mut index = start;
    while index < chars.len() {
        match chars[index] {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end_text = Some(index);
                    break;
                }
            }
            _ => {}
        }
        index += 1;
    }
    let end_text = end_text?;
    let label: String = chars[start + 1..end_text].iter().collect();
    if chars.get(end_text + 1) != Some(&'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut index = end_text + 1;
    while index < chars.len() {
        match chars[index] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let target: String = chars[end_text + 2..index].iter().collect();
                    return Some((label, target.trim().to_string(), index + 1));
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn render_blocks(ui: &mut Ui, blocks: &[Block], style: &Look, counter: &mut usize) {
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            let gap = match block {
                Block::Heading { level, .. } => style.heading_gap(*level),
                Block::Rule => 6.0,
                Block::Paragraph(_) => 12.0,
                _ => 14.0,
            };
            ui.add_space(gap);
        }
        render_block(ui, block, style, counter);
    }
}

fn render_block(ui: &mut Ui, block: &Block, style: &Look, counter: &mut usize) {
    *counter += 1;
    match block {
        Block::Heading { level, spans } => {
            let font = style.heading(*level);
            render_line(ui, spans, style, &font, false);
        }
        Block::Paragraph(spans) => {
            render_line(ui, spans, style, &style.body, false);
        }
        Block::List(items) => {
            for item in items {
                ui.horizontal_top(|ui| {
                    ui.add_space(item.depth as f32 * 16.0);
                    ui.label(
                        RichText::new(&item.marker)
                            .font(style.body_small.clone())
                            .color(style.palette.ink_faint),
                    );
                    let width = ui.available_width().max(40.0);
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                render_spans(ui, &item.spans, style, &style.body, false);
                            });
                        },
                    );
                });
                ui.add_space(6.0);
            }
        }
        Block::Quote(inner) => {
            let frame = egui::Frame::NONE
                .fill(style.palette.paper_alt)
                .corner_radius(10)
                .inner_margin(Margin::symmetric(14, 10));
            frame.show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                render_blocks(ui, inner, style, counter);
            });
        }
        Block::Code { language, text } => {
            let frame = egui::Frame::NONE
                .fill(style.palette.code_bg)
                .corner_radius(10)
                .inner_margin(Margin::symmetric(14, 12));
            frame.show(ui, |ui| {
                if let Some(language) = language {
                    ui.label(
                        RichText::new(language.to_uppercase())
                            .small()
                            .color(style.palette.ink_faint),
                    );
                    ui.add_space(4.0);
                }
                egui::ScrollArea::horizontal()
                    .id_salt(("code", *counter))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text)
                                    .font(style.mono.clone())
                                    .color(style.palette.ink),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            });
        }
        Block::Table { header, rows } => {
            let columns = header.len().max(rows.first().map_or(0, Vec::len)).max(1);
            egui::Grid::new(("table", *counter))
                .num_columns(columns)
                .spacing([26.0, 8.0])
                .show(ui, |ui| {
                    for cell in header {
                        ui.label(
                            RichText::new(cell)
                                .font(style.serif.clone())
                                .strong()
                                .color(style.palette.ink),
                        );
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in row {
                            ui.label(
                                RichText::new(cell)
                                    .font(style.serif.clone())
                                    .color(style.palette.ink_soft),
                            );
                        }
                        ui.end_row();
                    }
                });
        }
        Block::Rule => {
            let rect = ui.available_rect_before_wrap();
            let y = rect.top() + 2.0;
            ui.painter().hline(
                rect.left()..=rect.right().min(rect.left() + style.max_line_width),
                y,
                egui::Stroke::new(1.0, style.palette.line),
            );
            ui.add_space(4.0);
        }
    }
}

fn render_line(ui: &mut Ui, spans: &[Span], style: &Look, font: &FontId, align_center: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if align_center {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                render_spans(ui, spans, style, font, align_center);
            });
        } else {
            render_spans(ui, spans, style, font, align_center);
        }
    });
}

fn render_spans(ui: &mut Ui, spans: &[Span], style: &Look, font: &FontId, _centered: bool) {
    for span in spans {
        match span {
            Span::Text(text) => {
                ui.label(
                    RichText::new(text)
                        .font(font.clone())
                        .color(style.palette.ink),
                );
            }
            Span::Strong(text) => {
                ui.label(
                    RichText::new(text)
                        .font(font.clone())
                        .strong()
                        .color(style.palette.ink),
                );
            }
            Span::Emphasis(text) => {
                ui.label(
                    RichText::new(text)
                        .font(font.clone())
                        .italics()
                        .color(style.palette.ink),
                );
            }
            Span::Code(text) => {
                ui.label(
                    RichText::new(format!(" {text} "))
                        .font(style.mono.clone())
                        .background_color(style.palette.code_bg)
                        .color(style.palette.accent),
                );
            }
            Span::Link { text, url } => {
                if url.starts_with("http") {
                    ui.hyperlink_to(
                        RichText::new(text)
                            .font(font.clone())
                            .color(style.palette.accent),
                        url,
                    );
                } else {
                    ui.label(
                        RichText::new(text)
                            .font(font.clone())
                            .color(style.palette.accent),
                    );
                }
            }
            Span::Image { alt, src } => {
                let label = if alt.trim().is_empty() {
                    "imagen".to_string()
                } else {
                    format!("imagen: {}", alt.trim())
                };
                if src.starts_with("http") {
                    ui.hyperlink_to(
                        RichText::new(label)
                            .font(style.body_small.clone())
                            .italics()
                            .color(style.palette.ink_soft),
                        src,
                    );
                } else {
                    ui.label(
                        RichText::new(label)
                            .font(style.body_small.clone())
                            .italics()
                            .color(style.palette.ink_soft),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(spans: &[Span]) -> String {
        spans
            .iter()
            .map(|span| match span {
                Span::Text(text) | Span::Strong(text) | Span::Emphasis(text) | Span::Code(text) => {
                    text.clone()
                }
                Span::Link { text, .. } => text.clone(),
                Span::Image { alt, .. } => alt.clone(),
            })
            .collect()
    }

    #[test]
    fn parses_headings_paragraphs_and_rules() {
        let blocks = parse("# Título\n\nUn párrafo\nque continúa.\n\n---\n\n## Otra");
        assert_eq!(blocks.len(), 4);
        assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
        match &blocks[1] {
            Block::Paragraph(spans) => assert_eq!(texts(spans), "Un párrafo que continúa."),
            other => panic!("se esperaba párrafo: {other:?}"),
        }
        assert!(matches!(blocks[2], Block::Rule));
        assert!(matches!(blocks[3], Block::Heading { level: 2, .. }));
    }

    #[test]
    fn parses_inline_styles_and_links() {
        let spans =
            parse_inline("Hola **mundo** y *énfasis* con `código` y [enlace](https://x.test).");
        assert_eq!(spans.len(), 9, "{spans:?}");
        assert!(
            spans
                .iter()
                .any(|s| matches!(s, Span::Strong(t) if t == "mundo"))
        );
        assert!(
            spans
                .iter()
                .any(|s| matches!(s, Span::Emphasis(t) if t == "énfasis"))
        );
        assert!(
            spans
                .iter()
                .any(|s| matches!(s, Span::Code(t) if t == "código"))
        );
        assert!(spans.iter().any(
            |s| matches!(s, Span::Link { text, url } if text == "enlace" && url == "https://x.test")
        ));
    }

    #[test]
    fn parses_images_as_links() {
        let spans = parse_inline("Antes ![pie de foto](https://x.test/a.png) después");
        assert!(spans
            .iter()
            .any(|s| matches!(s, Span::Image { alt, src } if alt == "pie de foto" && src.ends_with("a.png"))));
    }

    #[test]
    fn parses_lists_with_depth_and_continuation() {
        let blocks = parse("- uno\n- dos\n  - anidado\n- tres con\n  continuación");
        let Block::List(items) = &blocks[0] else {
            panic!("se esperaba lista: {blocks:?}");
        };
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].marker, "•");
        assert_eq!(items[2].depth, 1);
        assert_eq!(texts(&items[3].spans), "tres con continuación");
    }

    #[test]
    fn parses_ordered_lists() {
        let blocks = parse("1. primero\n2. segundo");
        let Block::List(items) = &blocks[0] else {
            panic!("se esperaba lista: {blocks:?}");
        };
        assert_eq!(items[0].marker, "1.");
        assert_eq!(items[1].marker, "2.");
    }

    #[test]
    fn parses_fenced_code_with_language() {
        let blocks = parse("```rust\nfn main() {}\n```");
        match &blocks[0] {
            Block::Code { language, text } => {
                assert_eq!(language.as_deref(), Some("rust"));
                assert_eq!(text, "fn main() {}");
            }
            other => panic!("se esperaba código: {other:?}"),
        }
    }

    #[test]
    fn parses_block_quotes_recursively() {
        let blocks = parse("> Una cita\n> con **negrita**");
        let Block::Quote(inner) = &blocks[0] else {
            panic!("se esperaba cita: {blocks:?}");
        };
        assert!(matches!(inner[0], Block::Paragraph(_)));
    }

    #[test]
    fn parses_tables() {
        let blocks = parse("| a | b |\n| --- | --- |\n| 1 | 2 |");
        match &blocks[0] {
            Block::Table { header, rows } => {
                assert_eq!(header, &vec!["a".to_string(), "b".to_string()]);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0], vec!["1".to_string(), "2".to_string()]);
            }
            other => panic!("se esperaba tabla: {other:?}"),
        }
    }

    #[test]
    fn unclosed_markers_stay_as_text() {
        let blocks = parse("Un **texto sin cerrar y un `código");
        match &blocks[0] {
            Block::Paragraph(spans) => {
                let joined = texts(spans);
                assert!(joined.contains("**texto sin cerrar"), "{joined}");
            }
            other => panic!("se esperaba párrafo: {other:?}"),
        }
    }

    #[test]
    fn empty_document_produces_no_blocks() {
        assert!(parse("").is_empty());
        assert!(parse("\n\n\n").is_empty());
    }

    #[test]
    fn emphasis_inside_words_is_not_swallowed() {
        let spans = parse_inline("2 * 3 = 6 y *esto* es cursiva");
        let joined = texts(&spans);
        assert!(joined.contains("2 * 3 = 6"), "{joined}");
        assert!(
            spans
                .iter()
                .any(|s| matches!(s, Span::Emphasis(t) if t == "esto"))
        );
    }
}
