//! Highlights embedded in `article.json`.
//!
//! A highlight always belongs to one bookmark and is stored with it, so a
//! library copy or a JSON export carries its highlights without extra files.
//! The global highlights page is built from the index or by walking the
//! library; there is no second source of truth.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids;
use crate::model::Article;
use crate::text;

/// Longest accepted highlight text.
pub const MAX_HIGHLIGHT_TEXT: usize = 10_000;
/// Longest accepted highlight note.
pub const MAX_HIGHLIGHT_NOTE: usize = 10_000;
/// Maximum number of highlights in one bookmark.
pub const MAX_HIGHLIGHTS: usize = 200;

/// Colour token used by Raindrop and by the local UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum HighlightColor {
    /// Default Raindrop colour.
    #[default]
    Yellow,
    Red,
    Orange,
    Green,
    Teal,
    Blue,
    Indigo,
    Purple,
    Pink,
    Brown,
    Gray,
    Cyan,
}

impl HighlightColor {
    /// Every known colour, in the order shown by the UI.
    pub const ALL: [HighlightColor; 12] = [
        HighlightColor::Yellow,
        HighlightColor::Red,
        HighlightColor::Orange,
        HighlightColor::Green,
        HighlightColor::Teal,
        HighlightColor::Blue,
        HighlightColor::Indigo,
        HighlightColor::Purple,
        HighlightColor::Pink,
        HighlightColor::Brown,
        HighlightColor::Gray,
        HighlightColor::Cyan,
    ];

    /// Stable token written to `article.json`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            HighlightColor::Yellow => "yellow",
            HighlightColor::Red => "red",
            HighlightColor::Orange => "orange",
            HighlightColor::Green => "green",
            HighlightColor::Teal => "teal",
            HighlightColor::Blue => "blue",
            HighlightColor::Indigo => "indigo",
            HighlightColor::Purple => "purple",
            HighlightColor::Pink => "pink",
            HighlightColor::Brown => "brown",
            HighlightColor::Gray => "gray",
            HighlightColor::Cyan => "cyan",
        }
    }

    /// Parse a colour; unknown values fall back to yellow so an import from a
    /// newer Raindrop version never rejects a whole bookmark.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "red" => HighlightColor::Red,
            "orange" => HighlightColor::Orange,
            "green" => HighlightColor::Green,
            "teal" => HighlightColor::Teal,
            "blue" => HighlightColor::Blue,
            "indigo" => HighlightColor::Indigo,
            "purple" | "violet" => HighlightColor::Purple,
            "pink" => HighlightColor::Pink,
            "brown" => HighlightColor::Brown,
            "gray" | "grey" => HighlightColor::Gray,
            "cyan" => HighlightColor::Cyan,
            _ => HighlightColor::Yellow,
        }
    }

    /// Spanish label for the desktop UI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            HighlightColor::Yellow => "Amarillo",
            HighlightColor::Red => "Rojo",
            HighlightColor::Orange => "Naranja",
            HighlightColor::Green => "Verde",
            HighlightColor::Teal => "Turquesa",
            HighlightColor::Blue => "Azul",
            HighlightColor::Indigo => "Índigo",
            HighlightColor::Purple => "Morado",
            HighlightColor::Pink => "Rosa",
            HighlightColor::Brown => "Marrón",
            HighlightColor::Gray => "Gris",
            HighlightColor::Cyan => "Cian",
        }
    }
}

impl Serialize for HighlightColor {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for HighlightColor {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(HighlightColor::parse(&value))
    }
}

/// Text offsets for a long highlight. Optional: a highlight without positions is
/// still valid and searchable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightPosition {
    pub start: usize,
    pub end: usize,
}

/// One highlight embedded in a bookmark.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Highlight {
    /// `h_…`, unique inside the bookmark.
    pub id: String,
    /// Selected text.
    pub text: String,
    /// User note about the selection.
    #[serde(default)]
    pub note: String,
    /// Colour token.
    #[serde(default)]
    pub color: HighlightColor,
    /// Creation time, RFC 3339.
    pub created_at: String,
    /// Last edit, RFC 3339.
    #[serde(default)]
    pub updated_at: Option<String>,
    /// Optional selector inside the readable copy.
    #[serde(default)]
    pub position: Option<HighlightPosition>,
}

impl Highlight {
    /// Build a highlight from user input.
    #[must_use]
    pub fn new(text: impl Into<String>, note: impl Into<String>, color: HighlightColor) -> Self {
        let now = crate::time::now_rfc3339();
        let text = text.into();
        Self {
            id: ids::new_prefixed("h_", &format!("{text}\u{0}{now}")),
            text,
            note: note.into(),
            color,
            created_at: now,
            updated_at: None,
            position: None,
        }
    }

    /// Build a highlight with explicit id and timestamps, used by importers.
    #[must_use]
    pub fn with_id(
        id: impl Into<String>,
        text: impl Into<String>,
        note: impl Into<String>,
        color: HighlightColor,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            note: note.into(),
            color,
            created_at: created_at.into(),
            updated_at: None,
            position: None,
        }
    }

    /// Validate text, note, identifier and offsets.
    pub fn validate(&self) -> Result<()> {
        if !ids::is_short_id("h_", &self.id) {
            return Err(Error::InvalidArgument(format!(
                "identificador de highlight inválido: «{}» (formato h_ + 8 hex)",
                self.id
            )));
        }
        let text = self.text.trim();
        if text.is_empty() {
            return Err(Error::InvalidArgument(
                "el texto del highlight no puede estar vacío".into(),
            ));
        }
        if text.chars().count() > MAX_HIGHLIGHT_TEXT {
            return Err(Error::InvalidArgument(format!(
                "el highlight supera los {MAX_HIGHLIGHT_TEXT} caracteres"
            )));
        }
        if self.note.chars().count() > MAX_HIGHLIGHT_NOTE {
            return Err(Error::InvalidArgument(format!(
                "la nota del highlight supera los {MAX_HIGHLIGHT_NOTE} caracteres"
            )));
        }
        if let Some(position) = self.position
            && position.start > position.end
        {
            return Err(Error::InvalidArgument(
                "la posición del highlight termina antes de empezar".into(),
            ));
        }
        Ok(())
    }
}

/// Changes accepted by the highlight editor. `None` leaves a field unchanged.
#[derive(Debug, Clone, Default)]
pub struct HighlightPatch {
    pub text: Option<String>,
    pub note: Option<String>,
    pub color: Option<HighlightColor>,
    pub position: Option<Option<HighlightPosition>>,
}

impl Article {
    /// First line of every highlight, used by search and previews.
    #[must_use]
    pub fn highlights_text(&self) -> String {
        self.highlights
            .iter()
            .map(|highlight| highlight.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Number of highlights stored on the bookmark.
    #[must_use]
    pub fn highlight_count(&self) -> usize {
        self.highlights.len()
    }

    /// Whether any highlight matches `needle` (case-insensitive).
    #[must_use]
    pub fn has_highlight_with(&self, needle: &str) -> bool {
        let needle = needle.trim().to_lowercase();
        !needle.is_empty()
            && self
                .highlights
                .iter()
                .any(|highlight| highlight.text.to_lowercase().contains(&needle))
    }

    /// Add a highlight and return it.
    pub fn add_highlight(&mut self, highlight: Highlight) -> Result<Highlight> {
        if self.highlights.len() >= MAX_HIGHLIGHTS {
            return Err(Error::InvalidArgument(format!(
                "un marcador no puede tener más de {MAX_HIGHLIGHTS} highlights"
            )));
        }
        if self
            .highlights
            .iter()
            .any(|existing| existing.id == highlight.id)
        {
            return Err(Error::InvalidArgument(
                "ya existe un highlight con ese identificador".into(),
            ));
        }
        highlight.validate()?;
        self.highlights.push(highlight.clone());
        self.touch();
        Ok(highlight)
    }

    /// Apply a patch to one highlight.
    pub fn update_highlight(&mut self, id: &str, patch: HighlightPatch) -> Result<Highlight> {
        let index = self
            .highlights
            .iter()
            .position(|highlight| highlight.id == id)
            .ok_or_else(|| Error::HighlightNotFound { id: id.to_string() })?;
        let mut highlight = self.highlights[index].clone();
        if let Some(text) = patch.text {
            highlight.text = text;
        }
        if let Some(note) = patch.note {
            highlight.note = note;
        }
        if let Some(color) = patch.color {
            highlight.color = color;
        }
        if let Some(position) = patch.position {
            highlight.position = position;
        }
        highlight.validate()?;
        highlight.updated_at = Some(crate::time::now_rfc3339());
        self.highlights[index] = highlight.clone();
        self.touch();
        Ok(highlight)
    }

    /// Remove one highlight.
    pub fn remove_highlight(&mut self, id: &str) -> Result<Highlight> {
        let index = self
            .highlights
            .iter()
            .position(|highlight| highlight.id == id)
            .ok_or_else(|| Error::HighlightNotFound { id: id.to_string() })?;
        let removed = self.highlights.remove(index);
        self.touch();
        Ok(removed)
    }

    /// Remove every highlight, returning how many were deleted.
    pub fn clear_highlights(&mut self) -> usize {
        let removed = self.highlights.len();
        if removed > 0 {
            self.highlights.clear();
            self.touch();
        }
        removed
    }
}

/// One row of the global highlights page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HighlightEntry {
    pub article_id: String,
    pub article_title: String,
    pub article_url: String,
    pub domain: String,
    pub collection_id: Option<String>,
    pub highlight: Highlight,
}

impl HighlightEntry {
    /// Build the row from its bookmark and highlight.
    #[must_use]
    pub fn new(article: &Article, highlight: &Highlight) -> Self {
        Self {
            article_id: article.id.clone(),
            article_title: article.display_title().to_string(),
            article_url: article.url.clone(),
            domain: article.domain(),
            collection_id: article.collection_id.clone(),
            highlight: highlight.clone(),
        }
    }

    /// Plain text used by the global highlights search.
    #[must_use]
    pub fn search_text(&self) -> String {
        text::collapse_whitespace(&format!(
            "{} {} {}",
            self.article_title, self.highlight.text, self.highlight.note
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn colors_are_stable_and_lenient() {
        for color in HighlightColor::ALL {
            assert_eq!(HighlightColor::parse(color.as_str()), color);
        }
        assert_eq!(HighlightColor::parse("VIOLET"), HighlightColor::Purple);
        assert_eq!(HighlightColor::parse("chartreuse"), HighlightColor::Yellow);
        let json = serde_json::to_string(&HighlightColor::Green).unwrap();
        assert_eq!(json, "\"green\"");
        assert_eq!(
            serde_json::from_str::<HighlightColor>("\"nope\"").unwrap(),
            HighlightColor::Yellow
        );
    }

    #[test]
    fn highlights_round_trip_and_validate() {
        let mut article = Article::new("https://example.com/a", "A");
        let highlight = Highlight::new("  Un texto  ", "nota", HighlightColor::Blue);
        let id = highlight.id.clone();
        article.add_highlight(highlight).unwrap();
        assert_eq!(article.highlight_count(), 1);
        assert!(article.highlights_text().contains("Un texto"));

        let updated = article
            .update_highlight(
                &id,
                HighlightPatch {
                    note: Some("otra nota".into()),
                    color: Some(HighlightColor::Red),
                    position: Some(Some(HighlightPosition { start: 3, end: 8 })),
                    ..HighlightPatch::default()
                },
            )
            .unwrap();
        assert_eq!(updated.note, "otra nota");
        assert_eq!(updated.color, HighlightColor::Red);
        assert!(updated.updated_at.is_some());

        let json = serde_json::to_value(&article).unwrap();
        assert_eq!(json["highlights"][0]["color"], "red");
        let parsed: Article = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.highlight_count(), 1);

        assert!(
            article
                .update_highlight("missing", HighlightPatch::default())
                .is_err()
        );
        article.remove_highlight(&id).unwrap();
        assert_eq!(article.clear_highlights(), 0);
    }

    #[test]
    fn invalid_highlights_are_rejected() {
        let mut article = Article::new("https://example.com/a", "A");
        let mut empty = Highlight::new("   ", "", HighlightColor::Yellow);
        assert!(article.add_highlight(empty.clone()).is_err());
        empty.text = "ok".into();
        empty.position = Some(HighlightPosition { start: 9, end: 2 });
        assert!(article.add_highlight(empty).is_err());
    }

    #[test]
    fn global_rows_carry_the_bookmark_context() {
        let mut article = Article::new("https://www.example.com/a", "Título");
        article.collection_id = Some("c_1".into());
        let highlight = Highlight::new("texto", "nota", HighlightColor::Yellow);
        let row = HighlightEntry::new(&article, &highlight);
        assert_eq!(row.article_id, article.id);
        assert_eq!(row.domain, "example.com");
        assert!(row.search_text().contains("Título"));
    }
}
