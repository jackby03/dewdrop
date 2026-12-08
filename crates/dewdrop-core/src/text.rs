//! Text utilities: tags, slugs, word counts and a small Markdown flattener.
//!
//! No regular expressions: the transformations are simple enough to be written
//! as explicit scanners, which keeps behaviour predictable with UTF-8 input.

/// Words per minute used for the reading-time estimate.
const READING_WPM: u32 = 220;

/// Maximum number of tags kept on one article.
pub const MAX_TAGS: usize = 50;

/// Maximum length of a single tag.
pub const MAX_TAG_LEN: usize = 40;

/// Count whitespace separated words.
#[must_use]
pub fn word_count(text: &str) -> u32 {
    u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX)
}

/// Estimated reading time in whole minutes (at least one).
#[must_use]
pub fn reading_minutes(words: u32) -> u32 {
    if words == 0 {
        return 0;
    }
    words.div_ceil(READING_WPM).max(1)
}

/// Collapse all runs of whitespace into single spaces and trim the ends.
#[must_use]
pub fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            in_space = true;
        } else {
            if in_space && !out.is_empty() {
                out.push(' ');
            }
            in_space = false;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

/// Cut a string to at most `max_chars` characters on a word boundary.
#[must_use]
pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let mut out = String::new();
    for (idx, ch) in input.chars().enumerate() {
        if idx >= max_chars {
            break;
        }
        out.push(ch);
    }
    let cut = out.rfind(' ').filter(|pos| *pos > max_chars / 2);
    match cut {
        Some(pos) => {
            out.truncate(pos);
            format!("{}…", out.trim_end())
        }
        None => format!("{}…", out.trim_end()),
    }
}

/// First readable chunk of a plain-text body, used as the list preview.
#[must_use]
pub fn excerpt(text: &str, max_chars: usize) -> String {
    let collapsed = collapse_whitespace(text);
    truncate_chars(&collapsed, max_chars)
}

/// Normalize one tag: trim, drop a leading `#`, collapse spaces, lowercase.
/// Returns `None` for tags that carry no content.
#[must_use]
pub fn normalize_tag(tag: &str) -> Option<String> {
    let trimmed = tag.trim().trim_start_matches('#').replace(',', " ");
    let collapsed = collapse_whitespace(&trimmed).to_lowercase();
    if collapsed.is_empty() {
        return None;
    }
    let mut out: String = collapsed.chars().take(MAX_TAG_LEN).collect();
    out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

/// Normalize and de-duplicate a list of tags, preserving first-seen order.
#[must_use]
pub fn normalize_tags(tags: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in tags {
        let Some(tag) = normalize_tag(&raw) else {
            continue;
        };
        if out.iter().any(|existing| existing == &tag) {
            continue;
        }
        out.push(tag);
        if out.len() >= MAX_TAGS {
            break;
        }
    }
    out
}

/// Normalize a folder path: `" Trabajo // Clientes "` → `"Trabajo/Clientes"`.
///
/// Returns `None` for empty paths. `..` and `.` components are dropped so the
/// value can never escape the library when used as a label.
#[must_use]
pub fn normalize_folder(path: &str) -> Option<String> {
    let parts: Vec<String> = path
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "." && *part != "..")
        .map(|part| part.chars().take(MAX_FOLDER_PART).collect::<String>())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let joined = parts.join("/");
    Some(joined.chars().take(MAX_FOLDER_LEN).collect())
}

/// Maximum length of one folder component.
pub const MAX_FOLDER_PART: usize = 40;
/// Maximum length of a whole folder path.
pub const MAX_FOLDER_LEN: usize = 120;

/// ASCII-ish slug for filenames and URLs (`Añís → anis`).
#[must_use]
pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_dash = true;
    for ch in input.chars() {
        let mapped: char = match ch.to_ascii_lowercase() {
            'a'..='z' | '0'..='9' => ch.to_ascii_lowercase(),
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            'ß' => 's',
            _ => '-',
        };
        if mapped == '-' {
            if !last_dash && !out.is_empty() {
                out.push('-');
                last_dash = true;
            }
        } else {
            out.push(mapped);
            last_dash = false;
        }
    }
    out.trim_matches('-').chars().take(80).collect()
}

/// Flatten Markdown into plain text for indexing, word counts and previews.
#[must_use]
pub fn markdown_to_plain(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut in_fence = false;

    for raw_line in markdown.lines() {
        let line = raw_line.trim_end();
        let trimmed = line.trim_start();

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            out.push_str(trimmed);
            out.push('\n');
            continue;
        }
        if trimmed.is_empty() || is_rule(trimmed) {
            out.push('\n');
            continue;
        }

        let stripped = strip_block_prefix(trimmed);
        let plain = strip_inline(stripped);
        let plain = plain.trim();
        if plain.is_empty() {
            continue;
        }
        out.push_str(plain);
        out.push('\n');
    }

    collapse_blank_lines(&out)
}

fn is_rule(line: &str) -> bool {
    let mut chars = line.chars().filter(|c| !c.is_whitespace());
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '-' || first == '*' || first == '_')
        && chars.clone().count() >= 2
        && chars.all(|c| c == first)
}

fn strip_block_prefix(line: &str) -> &str {
    // Headings: leading `#` markers.
    let without_hashes = line.trim_start_matches('#');
    if without_hashes.len() != line.len() {
        return without_hashes.trim_start();
    }
    // Blockquotes: repeated `>`.
    let mut rest = line;
    while let Some(stripped) = rest.strip_prefix('>') {
        rest = stripped.trim_start();
    }
    if rest.len() != line.len() {
        return rest;
    }
    // Ordered list markers: `12. ` or `12) `.
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() {
        let after = &rest[digits.len()..];
        if let Some(tail) = after
            .strip_prefix(". ")
            .or_else(|| after.strip_prefix(") "))
        {
            return tail;
        }
    }
    // Unordered list markers.
    for marker in ["- ", "* ", "+ "] {
        if let Some(tail) = rest.strip_prefix(marker) {
            return tail;
        }
    }
    rest
}

fn strip_inline(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < chars.len() {
        match chars[i] {
            '!' if chars.get(i + 1) == Some(&'[') => {
                // Image: keep the alt text.
                if let Some((text, next)) = parse_bracketed(&chars, i + 1) {
                    out.push_str(&text);
                    i = next;
                    continue;
                }
                i += 1;
            }
            '[' => {
                if let Some((text, next)) = parse_bracketed(&chars, i) {
                    out.push_str(&strip_inline(&text));
                    i = next;
                    continue;
                }
                out.push('[');
                i += 1;
            }
            '*' | '_' | '`' | '~' => {
                // Emphasis and code markers: drop the delimiter run.
                let marker = chars[i];
                let mut j = i;
                while j < chars.len() && chars[j] == marker {
                    j += 1;
                }
                i = j;
            }
            '\\' if i + 1 < chars.len() => {
                out.push(chars[i + 1]);
                i += 2;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// Parse `[text](target)` starting at `start` (which must point at `[`).
/// Returns the link text and the index after the closing parenthesis.
fn parse_bracketed(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut depth = 0usize;
    let mut end_text = None;
    let mut i = start;
    while i < chars.len() {
        match chars[i] {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end_text = Some(i);
                    break;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let end_text = end_text?;
    let text: String = chars[start + 1..end_text].iter().collect();
    let mut j = end_text + 1;
    if chars.get(j) != Some(&'(') {
        return Some((text, end_text + 1));
    }
    let mut depth = 0usize;
    while j < chars.len() {
        match chars[j] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text, j + 1));
                }
            }
            _ => {}
        }
        j += 1;
    }
    Some((text, end_text + 1))
}

fn collapse_blank_lines(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut blank_run = 0usize;
    for line in input.lines() {
        if line.trim().is_empty() {
            blank_run += 1;
            continue;
        }
        if blank_run > 0 && !out.is_empty() {
            out.push('\n');
        }
        blank_run = 0;
        out.push_str(line.trim());
        out.push('\n');
    }
    out.trim().to_string()
}

/// Build a short snippet around the first occurrence of any search term.
#[must_use]
pub fn snippet(text: &str, terms: &[String], radius: usize) -> String {
    let lowered = text.to_lowercase();
    let mut hit: Option<usize> = None;
    for term in terms {
        if term.is_empty() {
            continue;
        }
        if let Some(byte_pos) = lowered.find(&term.to_lowercase()) {
            let char_pos = lowered[..byte_pos].chars().count();
            hit = Some(hit.map_or(char_pos, |current| current.min(char_pos)));
        }
    }
    let Some(char_pos) = hit else {
        return excerpt(text, radius * 2);
    };
    let chars: Vec<char> = text.chars().collect();
    let start = char_pos.saturating_sub(radius);
    let end = (char_pos + radius).min(chars.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..end]);
    if end < chars.len() {
        out.push('…');
    }
    collapse_whitespace(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_count_and_reading_time() {
        assert_eq!(word_count("uno dos tres"), 3);
        assert_eq!(reading_minutes(0), 0);
        assert_eq!(reading_minutes(1), 1);
        assert_eq!(reading_minutes(440), 2);
        assert_eq!(reading_minutes(441), 3);
    }

    #[test]
    fn tags_are_normalized_and_capped() {
        let tags = normalize_tags(vec![
            "  #Rust ".into(),
            "rust".into(),
            "Lectura Lenta".into(),
            "".into(),
            "#".into(),
            "x".repeat(100),
        ]);
        assert_eq!(tags[0], "rust");
        assert_eq!(tags[1], "lectura lenta");
        assert_eq!(tags[2].chars().count(), MAX_TAG_LEN);
        assert_eq!(tags.len(), 3);
    }

    #[test]
    fn folders_are_normalized() {
        assert_eq!(
            normalize_folder(" Trabajo // Clientes ").as_deref(),
            Some("Trabajo/Clientes")
        );
        assert_eq!(normalize_folder("Dev\\Rust").as_deref(), Some("Dev/Rust"));
        assert_eq!(normalize_folder("../../etc"), Some("etc".to_string()));
        assert_eq!(normalize_folder("/"), None);
        assert_eq!(normalize_folder("   "), None);
        assert!(normalize_folder(&"a/".repeat(80)).unwrap().chars().count() <= MAX_FOLDER_LEN);
    }

    #[test]
    fn slug_is_ascii_and_bounded() {
        assert_eq!(slugify("Añís: guía rápida"), "anis-guia-rapida");
        assert_eq!(slugify("  ---  "), "");
        assert_eq!(slugify(&"a".repeat(200)).len(), 80);
    }

    #[test]
    fn markdown_flattening_handles_structure() {
        let md = "\
# Título

Texto con **negrita**, _cursiva_, `código` y un [enlace](https://example.com \"t\").

> Cita con [otro enlace](https://x.test).

- uno
- dos

1. primero
2. segundo

```rust
let x = 1; // no *markdown* here
```

---

![alt de imagen](pic.png)
";
        let plain = markdown_to_plain(md);
        assert!(plain.contains("Título"));
        assert!(plain.contains("Texto con negrita, cursiva, código y un enlace."));
        assert!(plain.contains("Cita con otro enlace."));
        assert!(plain.contains("uno"));
        assert!(plain.contains("primero"));
        assert!(plain.contains("let x = 1; // no *markdown* here"));
        assert!(plain.contains("alt de imagen"));
        assert!(!plain.contains("```"));
        assert!(!plain.contains("https://example.com"));
        assert!(!plain.contains("---"));
    }

    #[test]
    fn truncation_respects_char_boundaries() {
        let text = "áéíóú ñandú";
        let cut = truncate_chars(text, 4);
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() <= 5);
        assert_eq!(truncate_chars("corto", 10), "corto");
    }

    #[test]
    fn snippet_centers_on_match() {
        let text = "una frase larga con la palabra clave en medio y más texto";
        let out = snippet(text, &["palabra".to_string()], 12);
        assert!(out.contains("palabra"));
        assert!(out.starts_with('…'));
        assert!(out.ends_with('…'));
    }

    #[test]
    fn snippet_without_match_falls_back_to_excerpt() {
        let out = snippet("hola mundo", &["zzz".to_string()], 5);
        assert_eq!(out, "hola mundo");
    }

    #[test]
    fn unicode_delimiters_do_not_panic() {
        let md = "😀 emoji **negrita** y [enlace](x) con `código`";
        let plain = markdown_to_plain(md);
        assert!(plain.contains("😀 emoji negrita"));
    }
}
