//! Raindrop-style search grammar.
//!
//! ```text
//! texto libre           "frase exacta"       #etiqueta
//! collection:Seguridad  domain:github.com    type:video
//! created:>=2026-01-01  created:<2025-01-01  updated:>2026-06-01
//! is:favorite           is:unsorted          is:trash
//! has:highlight         highlight:"parcial"  -palabra
//! ```
//!
//! The parser is a small hand-written scanner: no regular expressions, no
//! backtracking and predictable behaviour with quotes and UTF-8. Unknown
//! `key:value` tokens stay as free text, so a search for `C++: guía` does not
//! fail because `C++` looks like a filter.

use chrono::{NaiveDate, TimeZone, Utc};

use crate::error::{Error, Result};
use crate::index::{DateBound, SearchQuery};
use crate::model::{ArticleKind, Status};
use crate::text;

/// Parse a search expression into the filters understood by the index.
pub fn parse(input: &str) -> Result<SearchQuery> {
    let mut query = SearchQuery::default();
    for token in tokenize(input) {
        if token.text.is_empty() {
            continue;
        }
        if let Some(tag) = token.text.strip_prefix('#') {
            let Some(tag) = text::normalize_tag(tag) else {
                continue;
            };
            if token.negated {
                push_unique(&mut query.exclude_tags, tag);
            } else {
                push_unique(&mut query.tags, tag);
            }
            continue;
        }
        if let Some((key, value)) = token.text.split_once(':')
            && is_filter(key)
        {
            apply_filter(&mut query, key, value, token.negated)?;
            continue;
        }
        if token.starts_quoted {
            let phrase = token.text.trim();
            if token.negated {
                push_unique(&mut query.exclude, phrase.to_string());
            } else {
                push_unique(&mut query.phrases, phrase.to_string());
            }
            continue;
        }
        for term in token.text.split_whitespace() {
            if token.negated {
                push_unique(&mut query.exclude, term.to_string());
            } else if !term.is_empty() {
                if !query.text.is_empty() {
                    query.text.push(' ');
                }
                query.text.push_str(term);
            }
        }
    }
    query.text = query.text.trim().to_string();
    Ok(query)
}

fn is_filter(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "collection"
            | "folder"
            | "domain"
            | "type"
            | "kind"
            | "created"
            | "updated"
            | "is"
            | "has"
            | "highlight"
            | "tag"
            | "tags"
    )
}

fn apply_filter(query: &mut SearchQuery, key: &str, value: &str, negated: bool) -> Result<()> {
    let key = key.to_ascii_lowercase();
    let value = value.trim();
    match key.as_str() {
        "collection" | "folder" => {
            reject_negated(negated, &key)?;
            let value = value.trim_matches('/');
            if value.is_empty() {
                return Err(invalid("la colección del filtro está vacía"));
            }
            match crate::collections::system_collection(value) {
                Some(crate::collections::UNSORTED_ID) => query.unfiled = true,
                Some(crate::collections::TRASH_ID) => query.trash = Some(true),
                _ => query.collection = Some(value.to_string()),
            }
        }
        "domain" => {
            reject_negated(negated, &key)?;
            let domain = normalize_domain(value)?;
            query.domain = Some(domain);
        }
        "type" | "kind" => {
            reject_negated(negated, &key)?;
            let kind = ArticleKind::parse(value).ok_or_else(|| {
                invalid(&format!(
                    "tipo desconocido «{value}»; usa link, article, image, video, document o audio"
                ))
            })?;
            query.kind = Some(kind);
        }
        "created" => {
            reject_negated(negated, &key)?;
            apply_date(value, &mut query.created_after, &mut query.created_before)?;
        }
        "updated" => {
            reject_negated(negated, &key)?;
            apply_date(value, &mut query.updated_after, &mut query.updated_before)?;
        }
        "is" => apply_is(query, value, negated)?,
        "has" => {
            let value = value.to_ascii_lowercase();
            if value != "highlight" && value != "highlights" {
                return Err(invalid(&format!(
                    "valor desconocido en has: «{value}» (sólo highlight)"
                )));
            }
            query.has_highlight = !negated;
        }
        "highlight" => {
            if value.is_empty() {
                return Err(invalid("el filtro highlight está vacío"));
            }
            if negated {
                push_unique(&mut query.exclude, value.to_string());
            } else {
                query.highlight_text = Some(value.to_string());
                query.has_highlight = true;
            }
        }
        "tag" | "tags" => {
            let Some(tag) = text::normalize_tag(value) else {
                return Ok(());
            };
            if negated {
                push_unique(&mut query.exclude_tags, tag);
            } else {
                push_unique(&mut query.tags, tag);
            }
        }
        _ => unreachable!("is_filter and apply_filter must agree"),
    }
    Ok(())
}

fn apply_is(query: &mut SearchQuery, value: &str, negated: bool) -> Result<()> {
    let value = value.to_ascii_lowercase();
    match value.as_str() {
        "favorite" | "favorito" => query.favorite = Some(!negated),
        "unsorted" | "sin-clasificar" | "sin clasificar" => {
            query.unfiled = !negated;
            if !negated {
                query.collection = None;
            }
        }
        "trash" | "papelera" => query.trash = Some(!negated),
        "read" | "leido" | "leído" => {
            query.status = if negated {
                Some(Status::Unread)
            } else {
                Some(Status::Read)
            };
        }
        "unread" | "pendiente" => {
            query.status = if negated {
                Some(Status::Read)
            } else {
                Some(Status::Unread)
            };
        }
        "archived" | "archivado" => {
            query.status = if negated {
                None
            } else {
                Some(Status::Archived)
            };
            if negated {
                query.hide_archived = true;
            }
        }
        "broken" | "roto" => query.broken = Some(!negated),
        "highlight" | "highlights" => query.has_highlight = !negated,
        _ => {
            return Err(invalid(&format!("valor desconocido en is: «{value}»")));
        }
    }
    Ok(())
}

fn normalize_domain(value: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid("el dominio del filtro está vacío"));
    }
    let candidate = if value.contains("://") {
        value.to_string()
    } else {
        format!("https://{value}")
    };
    let parsed = url::Url::parse(&candidate)
        .map_err(|err| invalid(&format!("dominio inválido «{value}»: {err}")))?;
    let host = parsed
        .host_str()
        .map(|host| host.trim_start_matches("www.").to_ascii_lowercase())
        .filter(|host| !host.is_empty())
        .ok_or_else(|| invalid(&format!("dominio inválido «{value}»")))?;
    Ok(host)
}

fn apply_date(
    value: &str,
    after: &mut Option<DateBound>,
    before: &mut Option<DateBound>,
) -> Result<()> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid("la fecha del filtro está vacía"));
    }
    let (operator, rest) = if let Some(rest) = value.strip_prefix(">=") {
        (">=", rest)
    } else if let Some(rest) = value.strip_prefix("<=") {
        ("<=", rest)
    } else if let Some(rest) = value.strip_prefix('>') {
        (">", rest)
    } else if let Some(rest) = value.strip_prefix('<') {
        ("<", rest)
    } else {
        ("=", value)
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(invalid("la fecha del filtro está incompleta"));
    }

    if let Some(datetime) = crate::time::parse_rfc3339(rest) {
        let stamp = crate::time::rfc3339(datetime);
        match operator {
            ">=" => {
                *after = Some(DateBound {
                    value: stamp,
                    inclusive: true,
                })
            }
            ">" => {
                *after = Some(DateBound {
                    value: stamp,
                    inclusive: false,
                })
            }
            "<=" => {
                *before = Some(DateBound {
                    value: stamp,
                    inclusive: true,
                })
            }
            "<" => {
                *before = Some(DateBound {
                    value: stamp,
                    inclusive: false,
                })
            }
            _ => {
                *after = Some(DateBound {
                    value: stamp.clone(),
                    inclusive: true,
                });
                *before = Some(DateBound {
                    value: stamp,
                    inclusive: true,
                });
            }
        }
        return Ok(());
    }

    let date = NaiveDate::parse_from_str(rest, "%Y-%m-%d")
        .map_err(|_| invalid(&format!("fecha inválida «{rest}» (usa YYYY-MM-DD)")))?;
    let start = date
        .and_hms_opt(0, 0, 0)
        .and_then(|naive| Utc.from_local_datetime(&naive).single())
        .ok_or_else(|| invalid(&format!("fecha inválida «{rest}»")))?;
    let end = date
        .and_hms_opt(23, 59, 59)
        .and_then(|naive| Utc.from_local_datetime(&naive).single())
        .ok_or_else(|| invalid(&format!("fecha inválida «{rest}»")))?;
    let start = crate::time::rfc3339(start);
    let end = crate::time::rfc3339(end);
    match operator {
        ">=" => {
            *after = Some(DateBound {
                value: start,
                inclusive: true,
            })
        }
        ">" => {
            *after = Some(DateBound {
                value: end,
                inclusive: false,
            })
        }
        "<=" => {
            *before = Some(DateBound {
                value: end,
                inclusive: true,
            })
        }
        "<" => {
            *before = Some(DateBound {
                value: start,
                inclusive: false,
            })
        }
        _ => {
            *after = Some(DateBound {
                value: start,
                inclusive: true,
            });
            *before = Some(DateBound {
                value: end,
                inclusive: true,
            });
        }
    }
    Ok(())
}

fn reject_negated(negated: bool, key: &str) -> Result<()> {
    if negated {
        return Err(invalid(&format!("el filtro «{key}:» no se puede negar")));
    }
    Ok(())
}

fn invalid(message: &str) -> Error {
    Error::InvalidArgument(format!("búsqueda: {message}"))
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.iter().any(|existing| existing == &value) {
        list.push(value);
    }
}

#[derive(Debug, Clone)]
struct Token {
    text: String,
    /// The token started with a quote (`"frase exacta"`).
    starts_quoted: bool,
    negated: bool,
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut escaped = false;
    let mut starts_quoted = false;
    let mut negated = false;
    let mut started = false;

    for ch in input.chars() {
        if in_quote {
            if escaped {
                current.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quote = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if ch == '"' {
            in_quote = true;
            if !started {
                starts_quoted = true;
                started = true;
            }
            continue;
        }
        if ch.is_whitespace() {
            flush_token(
                &mut tokens,
                &mut current,
                &mut started,
                &mut starts_quoted,
                &mut negated,
            );
            in_quote = false;
            escaped = false;
            continue;
        }
        if !started {
            started = true;
            negated = ch == '-';
        }
        current.push(ch);
    }
    flush_token(
        &mut tokens,
        &mut current,
        &mut started,
        &mut starts_quoted,
        &mut negated,
    );
    tokens
}

fn flush_token(
    tokens: &mut Vec<Token>,
    current: &mut String,
    started: &mut bool,
    starts_quoted: &mut bool,
    negated: &mut bool,
) {
    if *started {
        let mut text = std::mem::take(current);
        if *negated && let Some(stripped) = text.strip_prefix('-') {
            text = stripped.to_string();
        }
        tokens.push(Token {
            text,
            starts_quoted: *starts_quoted,
            negated: *negated,
        });
    }
    current.clear();
    *started = false;
    *starts_quoted = false;
    *negated = false;
}

impl SearchQuery {
    /// Parse the Raindrop-style grammar into a query.
    pub fn parse(input: &str) -> Result<Self> {
        parse(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn parses_the_full_example() {
        let query = parse(
            r#"rust "borrow checker" #programación type:video domain:WWW.GitHub.com
               is:favorite created:>=2026-01-01 updated:<2025-06-01 has:highlight
               highlight:"préstamo" -beta collection:"Seguridad/Hacking""#,
        )
        .unwrap();
        assert!(query.text.contains("rust"));
        assert_eq!(query.phrases, vec!["borrow checker"]);
        assert_eq!(query.tags, vec!["programación"]);
        assert_eq!(query.exclude_tags, Vec::<String>::new());
        assert_eq!(query.kind, Some(ArticleKind::Video));
        assert_eq!(query.domain.as_deref(), Some("github.com"));
        assert_eq!(query.favorite, Some(true));
        assert_eq!(
            query.created_after.as_ref().unwrap().value,
            "2026-01-01T00:00:00Z"
        );
        assert_eq!(
            query.updated_before.as_ref().unwrap().value,
            "2025-06-01T00:00:00Z"
        );
        assert!(query.has_highlight);
        assert_eq!(query.highlight_text.as_deref(), Some("préstamo"));
        assert_eq!(query.exclude, vec!["beta"]);
        assert_eq!(query.collection.as_deref(), Some("Seguridad/Hacking"));
    }

    #[test]
    fn system_collections_and_negation() {
        let query = parse("is:unsorted -#viejo is:trash").unwrap();
        assert!(query.unfiled);
        assert_eq!(query.trash, Some(true));
        assert_eq!(query.exclude_tags, vec!["viejo"]);
    }

    #[test]
    fn exact_dates_cover_the_whole_day() {
        let query = parse("created:2026-12-05").unwrap();
        let after = query.created_after.unwrap();
        let before = query.created_before.unwrap();
        assert_eq!(after.value, "2026-12-05T00:00:00Z");
        assert_eq!(before.value, "2026-12-05T23:59:59Z");
        assert!(after.inclusive && before.inclusive);
    }

    #[test]
    fn unknown_keys_and_urls_stay_as_text() {
        let query = parse("C++: guía https://example.com/x").unwrap();
        assert!(query.text.contains("C++:"));
        assert!(query.text.contains("https://example.com/x"));
        assert!(query.kind.is_none());
    }

    #[test]
    fn invalid_filters_are_clear_errors() {
        assert!(parse("type:nope").unwrap_err().to_string().contains("tipo"));
        assert!(
            parse("created:ayer")
                .unwrap_err()
                .to_string()
                .contains("fecha")
        );
        assert!(parse("-domain:example.com").is_err());
        assert!(parse("is:inventado").is_err());
        assert!(parse("has:cover").is_err());
    }

    #[test]
    fn quoted_collection_can_contain_spaces() {
        let query = parse(r#"collection:"Mi carpeta/Sub carpeta""#).unwrap();
        assert_eq!(query.collection.as_deref(), Some("Mi carpeta/Sub carpeta"));
    }
}
