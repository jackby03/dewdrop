//! Minimal RFC 4180 CSV reader for Raindrop exports.
//!
//! Raindrop quotes fields that contain commas, quotes or newlines; the scanner
//! below handles those three cases and keeps the original UTF-8 text.

use std::collections::BTreeMap;

use crate::error::{Error, Result};
use crate::model::ArticleKind;
use crate::text;

use super::{RaindropBookmark, RaindropDocument, parse_any_url, parse_highlight};

/// Read a Raindrop CSV document.
pub(super) fn read(content: &str) -> Result<RaindropDocument> {
    let rows = parse_rows(content)?;
    let mut iter = rows
        .into_iter()
        .filter(|row| row.iter().any(|field| !field.trim().is_empty()));
    let Some(header) = iter.next() else {
        return Ok(RaindropDocument::default());
    };
    let columns = columns(&header);
    if !columns.contains_key("url") && !columns.contains_key("link") {
        return Err(Error::InvalidArgument(
            "el CSV no tiene una columna url o link".to_string(),
        ));
    }

    let mut document = RaindropDocument::default();
    for row in iter {
        let field = |name: &str| -> String {
            columns
                .get(name)
                .and_then(|index| row.get(*index))
                .map(|value| value.trim().to_string())
                .unwrap_or_default()
        };
        let raw_url = if !field("url").is_empty() {
            field("url")
        } else {
            field("link")
        };
        let Some(url) = parse_any_url(&raw_url) else {
            document
                .warnings
                .push(format!("fila ignorada (URL inválida): «{raw_url}»"));
            continue;
        };
        let title = {
            let title = field("title");
            if title.is_empty() {
                crate::library::fallback_title(&url)
            } else {
                title
            }
        };
        let folder = {
            let folder = field("folder");
            if folder.is_empty() {
                field("collection")
            } else {
                folder
            }
        };
        let tags = text::normalize_tags(
            field("tags")
                .split([',', ';'])
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>(),
        );
        let highlights = field("highlights")
            .parse::<serde_json::Value>()
            .ok()
            .and_then(|value| value.as_array().cloned())
            .map(|values| values.iter().filter_map(parse_highlight).collect())
            .unwrap_or_default();
        let description = {
            let description = field("description");
            if description.is_empty() {
                field("excerpt")
            } else {
                description
            }
        };
        let notes = {
            let notes = field("notes");
            if notes.is_empty() {
                field("note")
            } else {
                notes
            }
        };
        let trashed = parse_bool(&field("trashed"))
            || folder.rsplit('/').next().is_some_and(|last| {
                matches!(last.trim().to_lowercase().as_str(), "trash" | "papelera")
            });
        document.bookmarks.push(RaindropBookmark {
            url,
            title,
            description,
            notes,
            tags,
            folder: (!folder.is_empty()).then_some(folder),
            created: {
                let value = field("created");
                (!value.is_empty()).then_some(value)
            },
            favorite: parse_bool(&field("favorite")),
            kind: ArticleKind::parse(&field("type"))
                .unwrap_or_else(|| ArticleKind::infer(&raw_url)),
            cover: {
                let value = field("cover");
                (!value.is_empty()).then_some(value)
            },
            trashed,
            highlights,
            ..RaindropBookmark::default()
        });
    }
    Ok(document)
}

fn columns(header: &[String]) -> BTreeMap<String, usize> {
    header
        .iter()
        .enumerate()
        .map(|(index, name)| {
            (
                name.trim()
                    .trim_start_matches('\u{feff}')
                    .to_ascii_lowercase(),
                index,
            )
        })
        .collect()
}

fn parse_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "si" | "sí" | "favorito"
    )
}

fn parse_rows(input: &str) -> Result<Vec<Vec<String>>> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.trim().is_empty() => {
                field.clear();
                in_quotes = true;
            }
            ',' => {
                row.push(std::mem::take(&mut field));
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(ch),
        }
    }
    if in_quotes {
        return Err(Error::InvalidArgument(
            "el CSV termina dentro de un campo entre comillas".to_string(),
        ));
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_keep_commas_quotes_and_newlines() {
        let input = "url,title,note\nhttps://x.test,\"a,b\",\"dice \"\"hola\"\"\ny sigue\"\n";
        let rows = parse_rows(input).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1], "a,b");
        assert_eq!(rows[1][2], "dice \"hola\"\ny sigue");
    }

    #[test]
    fn rejects_unclosed_quotes() {
        assert!(parse_rows("url,title\nhttps://x.test,\"abierta\n").is_err());
    }
}
