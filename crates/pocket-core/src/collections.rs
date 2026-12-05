//! Collections: the Raindrop-style tree stored in `collections.json`.
//!
//! Collections are a small, portable document next to the articles. The tree is
//! validated on every read: identifiers are unique, every parent exists and no
//! cycle can be created. Unsorted and Trash are not entries in this file:
//! Unsorted is `collectionId: null` and Trash is `trashedAt` on the bookmark.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::ids;
use crate::library::Library;
use crate::model::Article;
use crate::time;

/// System identifier of Unsorted. It is never stored as a collection.
pub const UNSORTED_ID: &str = "-1";
/// System identifier of Trash. It is never stored as a collection.
pub const TRASH_ID: &str = "-99";
/// Version of `collections.json` (the document is versioned independently from
/// the library; v2 adds the file but keeps this schema at 1).
pub const COLLECTIONS_VERSION: u32 = 1;
/// Maximum number of collections in one library.
pub const MAX_COLLECTIONS: usize = 10_000;
/// Maximum length of a collection title.
pub const MAX_TITLE_LEN: usize = 200;
/// Maximum nesting depth allowed by the format.
pub const MAX_DEPTH: usize = 32;

/// View used when a collection is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum CollectionView {
    /// Rows with title, domain and tags.
    #[default]
    List,
    /// One compact line per bookmark.
    Simple,
    /// Cards with covers.
    Grid,
    /// Cards of variable height.
    Masonry,
}

impl CollectionView {
    /// Every view, in the order offered by the UI.
    pub const ALL: [CollectionView; 4] = [
        CollectionView::List,
        CollectionView::Simple,
        CollectionView::Grid,
        CollectionView::Masonry,
    ];

    /// Stable token written to `collections.json`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            CollectionView::List => "list",
            CollectionView::Simple => "simple",
            CollectionView::Grid => "grid",
            CollectionView::Masonry => "masonry",
        }
    }

    /// Parse a token from the API or from a file.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "list" | "lista" => Some(CollectionView::List),
            "simple" => Some(CollectionView::Simple),
            "grid" | "cuadricula" | "cuadrícula" => Some(CollectionView::Grid),
            "masonry" | "mosaico" => Some(CollectionView::Masonry),
            _ => None,
        }
    }
}

/// One collection (a folder in the Raindrop sense).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub sort: i64,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub view: CollectionView,
    pub created_at: String,
    pub updated_at: String,
}

impl Collection {
    /// Build a collection with a generated identifier.
    #[must_use]
    pub fn new(title: impl Into<String>, parent_id: Option<String>, sort: i64) -> Self {
        let title = title.into();
        let now = time::now_rfc3339();
        Self {
            id: ids::new_prefixed("c_", &format!("{title}\u{0}{now}")),
            title,
            parent_id,
            sort,
            icon: None,
            color: None,
            view: CollectionView::List,
            created_at: now.clone(),
            updated_at: now,
        }
    }

    /// Whether this collection is inside `ancestor` (directly or indirectly).
    #[must_use]
    pub fn is_under(&self, ancestor: &str) -> bool {
        self.parent_id.as_deref() == Some(ancestor)
    }

    /// Validate the fields that do not need the rest of the tree.
    pub fn validate_fields(&self) -> Result<()> {
        if !ids::is_short_id("c_", &self.id) {
            return Err(Error::InvalidArgument(format!(
                "identificador de colección inválido: «{}» (formato c_ + 8 hex)",
                self.id
            )));
        }
        let title = self.title.trim();
        if title.is_empty() {
            return Err(Error::InvalidArgument(
                "el título de la colección no puede estar vacío".into(),
            ));
        }
        if title.chars().count() > MAX_TITLE_LEN {
            return Err(Error::InvalidArgument(format!(
                "el título de la colección supera los {MAX_TITLE_LEN} caracteres"
            )));
        }
        if title.chars().any(char::is_control) {
            return Err(Error::InvalidArgument(
                "el título de la colección contiene caracteres de control".into(),
            ));
        }
        if let Some(parent) = &self.parent_id
            && !ids::is_short_id("c_", parent)
        {
            return Err(Error::InvalidArgument(format!(
                "identificador de colección padre inválido: «{parent}»"
            )));
        }
        if self.sort < 0 {
            return Err(Error::InvalidArgument(
                "el orden de una colección no puede ser negativo".into(),
            ));
        }
        if let Some(color) = &self.color
            && !valid_color(color)
        {
            return Err(Error::InvalidArgument(format!(
                "color de colección inválido: «{color}» (usa #rrggbb)"
            )));
        }
        if let Some(icon) = &self.icon
            && (icon.trim().is_empty() || icon.chars().count() > 32)
        {
            return Err(Error::InvalidArgument(format!(
                "icono de colección inválido: «{icon}»"
            )));
        }
        Ok(())
    }
}

fn valid_color(value: &str) -> bool {
    let value = value.trim();
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    hex.len() == 6
        && hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Fields accepted by [`CollectionTree::update`]. `None` leaves a field as is.
#[derive(Debug, Clone, Default)]
pub struct CollectionPatch {
    pub title: Option<String>,
    /// `Some(None)` moves the collection to the root.
    pub parent_id: Option<Option<String>>,
    pub sort: Option<i64>,
    /// `Some(None)` removes the icon.
    pub icon: Option<Option<String>>,
    /// `Some(None)` removes the colour.
    pub color: Option<Option<String>>,
    pub view: Option<CollectionView>,
}

/// What a safe delete removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionDelete {
    /// The deleted collection and all its descendants, root first.
    pub removed: Vec<Collection>,
}

/// Counts shown next to a collection in the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionCount {
    pub id: String,
    /// Bookmarks directly in this collection.
    pub direct: usize,
    /// Bookmarks in this collection and all descendants.
    pub total: usize,
}

/// The validated collection tree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionTree {
    collections: Vec<Collection>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollectionsFile {
    schema_version: u32,
    collections: Vec<Collection>,
}

impl CollectionTree {
    /// Empty tree.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate and adopt a list of collections.
    pub fn from_collections(collections: Vec<Collection>) -> Result<Self> {
        let mut tree = Self { collections };
        tree.normalize();
        tree.validate()?;
        Ok(tree)
    }

    /// Read `collections.json` from a library. A missing file is an empty tree.
    pub fn load(library: &Library) -> Result<Self> {
        let path = library.collections_path();
        if !path.is_file() {
            return Ok(Self::new());
        }
        let file: CollectionsFile = crate::fsutil::read_json(&path)?;
        if file.schema_version > COLLECTIONS_VERSION {
            return Err(Error::Unsupported(format!(
                "collections.json usa la versión {}, más nueva que la soportada ({COLLECTIONS_VERSION})",
                file.schema_version
            )));
        }
        Self::from_collections(file.collections)
    }

    /// Write `collections.json` atomically.
    pub fn save(&self, library: &Library) -> Result<()> {
        self.validate()?;
        let file = CollectionsFile {
            schema_version: COLLECTIONS_VERSION,
            collections: self.collections.clone(),
        };
        crate::fsutil::write_json_pretty(&library.collections_path(), &file)
    }

    /// Every collection, in file order.
    #[must_use]
    pub fn all(&self) -> &[Collection] {
        &self.collections
    }

    /// Number of collections.
    #[must_use]
    pub fn len(&self) -> usize {
        self.collections.len()
    }

    /// Whether the tree has no collections.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.collections.is_empty()
    }

    /// Look up one collection.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Collection> {
        self.collections
            .iter()
            .find(|collection| collection.id == id)
    }

    /// Whether a collection exists.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    /// Root collections, sorted by `sort` then title.
    #[must_use]
    pub fn roots(&self) -> Vec<&Collection> {
        self.children(None)
    }

    /// Direct children of `parent` (`None` for roots), sorted.
    #[must_use]
    pub fn children(&self, parent: Option<&str>) -> Vec<&Collection> {
        let mut children: Vec<&Collection> = self
            .collections
            .iter()
            .filter(|collection| collection.parent_id.as_deref() == parent)
            .collect();
        children.sort_by(|a, b| {
            a.sort
                .cmp(&b.sort)
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });
        children
    }

    /// Identifiers of the collection and every descendant, root first.
    #[must_use]
    pub fn subtree_ids(&self, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        if !self.contains(id) {
            return out;
        }
        out.push(id.to_string());
        let mut index = 0;
        while index < out.len() {
            let current = out[index].clone();
            let mut children: Vec<&Collection> = self
                .collections
                .iter()
                .filter(|collection| collection.parent_id.as_deref() == Some(current.as_str()))
                .collect();
            children.sort_by_key(|collection| (collection.sort, collection.id.clone()));
            out.extend(children.into_iter().map(|collection| collection.id.clone()));
            index += 1;
        }
        out
    }

    /// Collection path as titles (`Seguridad`, `Hacking`).
    pub fn path_titles(&self, id: &str) -> Result<Vec<String>> {
        let mut titles = Vec::new();
        let mut current = Some(id.to_string());
        let mut seen = std::collections::BTreeSet::new();
        while let Some(cursor) = current {
            if !seen.insert(cursor.clone()) {
                return Err(Error::CollectionCycle { id: id.to_string() });
            }
            let collection = self
                .get(&cursor)
                .ok_or_else(|| Error::CollectionNotFound { id: cursor.clone() })?;
            titles.push(collection.title.clone());
            current = collection.parent_id.clone();
        }
        titles.reverse();
        Ok(titles)
    }

    /// Collection path as a slash-separated string (`Seguridad/Hacking`).
    pub fn path(&self, id: &str) -> Result<String> {
        Ok(self.path_titles(id)?.join("/"))
    }

    /// Whether `candidate` is inside `ancestor` (or is the same collection).
    #[must_use]
    pub fn is_in_subtree(&self, candidate: &str, ancestor: &str) -> bool {
        let mut current = Some(candidate.to_string());
        let mut seen = std::collections::BTreeSet::new();
        while let Some(cursor) = current {
            if cursor == ancestor {
                return true;
            }
            if !seen.insert(cursor.clone()) {
                return false;
            }
            current = self.get(&cursor).and_then(|c| c.parent_id.clone());
        }
        false
    }

    /// Find a direct child by title, case-insensitively.
    #[must_use]
    pub fn child_by_title(&self, parent: Option<&str>, title: &str) -> Option<&Collection> {
        let needle = title.trim().to_lowercase();
        self.children(parent)
            .into_iter()
            .find(|collection| collection.title.trim().to_lowercase() == needle)
    }

    /// Create a collection at the end of its parent.
    pub fn create(
        &mut self,
        title: impl Into<String>,
        parent_id: Option<String>,
    ) -> Result<Collection> {
        self.create_with(title, parent_id, None, None, CollectionView::List)
    }

    /// Create a collection with optional appearance and view.
    pub fn create_with(
        &mut self,
        title: impl Into<String>,
        parent_id: Option<String>,
        icon: Option<String>,
        color: Option<String>,
        view: CollectionView,
    ) -> Result<Collection> {
        if self.collections.len() >= MAX_COLLECTIONS {
            return Err(Error::InvalidArgument(format!(
                "no se pueden crear más de {MAX_COLLECTIONS} colecciones"
            )));
        }
        let title = title.into().trim().to_string();
        if let Some(parent) = &parent_id
            && !self.contains(parent)
        {
            return Err(Error::CollectionNotFound { id: parent.clone() });
        }
        let sort = self
            .children(parent_id.as_deref())
            .last()
            .map_or(0, |last| last.sort.saturating_add(1));
        let mut collection = Collection::new(title, parent_id, sort);
        collection.icon = icon
            .map(|icon| icon.trim().to_string())
            .filter(|icon| !icon.is_empty());
        collection.color = color.map(|color| normalize_color(&color));
        collection.view = view;
        collection.validate_fields()?;
        while self.contains(&collection.id) {
            collection.id = ids::new_prefixed("c_", &format!("{}{}", collection.title, sort));
        }
        self.collections.push(collection.clone());
        Ok(collection)
    }

    /// Insert a collection with its existing identifier, used by imports and by
    /// the migration when the tree was copied from another library.
    pub fn insert(&mut self, mut collection: Collection) -> Result<bool> {
        if self.contains(&collection.id) {
            return Ok(false);
        }
        if let Some(parent) = &collection.parent_id
            && !self.contains(parent)
        {
            return Err(Error::CollectionNotFound { id: parent.clone() });
        }
        collection.title = collection.title.trim().to_string();
        collection.color = collection.color.take().map(|color| normalize_color(&color));
        collection.icon = collection
            .icon
            .take()
            .map(|icon| icon.trim().to_string())
            .filter(|icon| !icon.is_empty());
        collection.validate_fields()?;
        if collection.created_at.trim().is_empty() {
            collection.created_at = time::now_rfc3339();
        }
        collection.updated_at = time::now_rfc3339();
        self.collections.push(collection);
        self.validate()?;
        Ok(true)
    }

    /// Apply a validated patch.
    pub fn update(&mut self, id: &str, patch: CollectionPatch) -> Result<Collection> {
        let index = self
            .collections
            .iter()
            .position(|collection| collection.id == id)
            .ok_or_else(|| Error::CollectionNotFound { id: id.to_string() })?;

        let old_parent = self.collections[index].parent_id.clone();
        let mut updated = self.collections[index].clone();
        if let Some(title) = patch.title {
            updated.title = title.trim().to_string();
        }
        if let Some(parent) = patch.parent_id {
            self.check_parent(id, parent.as_deref())?;
            let parent_changed = parent != updated.parent_id;
            updated.parent_id = parent;
            if parent_changed && patch.sort.is_none() {
                updated.sort = self
                    .children(updated.parent_id.as_deref())
                    .iter()
                    .filter(|collection| collection.id != id)
                    .map(|collection| collection.sort)
                    .max()
                    .map_or(0, |sort| sort.saturating_add(1));
            }
        }
        if let Some(sort) = patch.sort {
            updated.sort = sort;
        }
        if let Some(icon) = patch.icon {
            updated.icon = icon.map(|value| value.trim().to_string());
        }
        if let Some(color) = patch.color {
            updated.color = color.map(|value| value.trim().to_string());
        }
        if let Some(view) = patch.view {
            updated.view = view;
        }
        updated.color = updated.color.map(|color| normalize_color(&color));
        updated.validate_fields()?;
        let new_parent = updated.parent_id.clone();
        self.collections[index] = updated;
        self.validate()?;
        self.compact_siblings(old_parent.as_deref());
        self.compact_siblings(new_parent.as_deref());
        self.collections[index].updated_at = time::now_rfc3339();
        Ok(self.collections[index].clone())
    }

    /// Move a collection under a new parent (or the root) and optionally change
    /// its sibling order. Cycles are rejected.
    pub fn move_to(
        &mut self,
        id: &str,
        parent_id: Option<String>,
        sort: Option<i64>,
    ) -> Result<Collection> {
        self.update(
            id,
            CollectionPatch {
                parent_id: Some(parent_id),
                sort,
                ..CollectionPatch::default()
            },
        )
    }

    /// Rewrite the order of the children of `parent`.
    pub fn reorder(&mut self, parent: Option<&str>, ordered_ids: &[String]) -> Result<()> {
        let children: std::collections::BTreeSet<String> = self
            .children(parent)
            .into_iter()
            .map(|collection| collection.id.clone())
            .collect();
        for id in ordered_ids {
            if !children.contains(id) {
                return Err(Error::InvalidArgument(format!(
                    "«{id}» no es hija de la colección indicada"
                )));
            }
        }
        let mut position = 0i64;
        for id in ordered_ids {
            if let Some(collection) = self.collections.iter_mut().find(|c| &c.id == id) {
                collection.sort = position;
                collection.updated_at = time::now_rfc3339();
            }
            position += 1;
        }
        // Children not listed keep a stable position after the explicit ones.
        let mut rest: Vec<String> = children
            .into_iter()
            .filter(|id| !ordered_ids.contains(id))
            .collect();
        rest.sort_by_key(|id| {
            self.get(id)
                .map_or((i64::MAX, id.clone()), |c| (c.sort, c.id.clone()))
        });
        for id in rest {
            if let Some(collection) = self.collections.iter_mut().find(|c| c.id == id) {
                collection.sort = position;
                collection.updated_at = time::now_rfc3339();
            }
            position += 1;
        }
        Ok(())
    }

    /// Delete a collection and every descendant. Bookmarks are not touched
    /// here; the service moves them to Unsorted.
    pub fn delete_subtree(&mut self, id: &str) -> Result<CollectionDelete> {
        if !self.contains(id) {
            return Err(Error::CollectionNotFound { id: id.to_string() });
        }
        let ids: std::collections::BTreeSet<String> = self.subtree_ids(id).into_iter().collect();
        let parent = self
            .get(id)
            .and_then(|collection| collection.parent_id.clone());
        let removed = self
            .collections
            .iter()
            .filter(|collection| ids.contains(&collection.id))
            .cloned()
            .collect();
        self.collections
            .retain(|collection| !ids.contains(&collection.id));
        self.compact_siblings(parent.as_deref());
        Ok(CollectionDelete { removed })
    }

    /// Find or create every component of a slash-separated path.
    pub fn ensure_path(&mut self, path: &str) -> Result<Collection> {
        let mut parent: Option<String> = None;
        let mut last: Option<Collection> = None;
        for part in path.split('/') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let found = self.child_by_title(parent.as_deref(), part).cloned();
            let collection = match found {
                Some(collection) => collection,
                None => self.create(part, parent.clone())?,
            };
            parent = Some(collection.id.clone());
            last = Some(collection);
        }
        last.ok_or_else(|| Error::InvalidArgument(format!("ruta de colección vacía: «{path}»")))
    }

    /// Count bookmarks per collection. Trash is ignored.
    #[must_use]
    pub fn counts(&self, articles: &[Article]) -> Vec<CollectionCount> {
        let mut direct = std::collections::BTreeMap::<String, usize>::new();
        for article in articles {
            if article.is_trashed() {
                continue;
            }
            if let Some(id) = &article.collection_id {
                *direct.entry(id.clone()).or_insert(0) += 1;
            }
        }
        self.collections
            .iter()
            .map(|collection| {
                let total = self
                    .subtree_ids(&collection.id)
                    .iter()
                    .map(|id| direct.get(id).copied().unwrap_or(0))
                    .sum();
                CollectionCount {
                    id: collection.id.clone(),
                    direct: direct.get(&collection.id).copied().unwrap_or(0),
                    total,
                }
            })
            .collect()
    }

    /// Validate the whole tree: unique ids, existing parents, no cycles.
    pub fn validate(&self) -> Result<()> {
        if self.collections.len() > MAX_COLLECTIONS {
            return Err(Error::InvalidArgument(format!(
                "la biblioteca supera las {MAX_COLLECTIONS} colecciones"
            )));
        }
        let ids: std::collections::BTreeSet<&str> = self
            .collections
            .iter()
            .map(|collection| collection.id.as_str())
            .collect();
        if ids.len() != self.collections.len() {
            return Err(Error::InvalidArgument(
                "hay identificadores de colección duplicados".into(),
            ));
        }
        for collection in &self.collections {
            collection.validate_fields()?;
            if let Some(parent) = &collection.parent_id {
                if !ids.contains(parent.as_str()) {
                    return Err(Error::CollectionNotFound { id: parent.clone() });
                }
                if parent == &collection.id {
                    return Err(Error::CollectionCycle {
                        id: collection.id.clone(),
                    });
                }
            }
        }
        for collection in &self.collections {
            let mut seen = std::collections::BTreeSet::new();
            let mut depth = 0usize;
            let mut current = Some(collection.id.as_str());
            while let Some(cursor) = current {
                if !seen.insert(cursor) {
                    return Err(Error::CollectionCycle {
                        id: collection.id.clone(),
                    });
                }
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(Error::InvalidArgument(format!(
                        "la colección «{}» supera los {MAX_DEPTH} niveles",
                        collection.id
                    )));
                }
                current = self.get(cursor).and_then(|item| item.parent_id.as_deref());
            }
        }
        Ok(())
    }

    /// Rewrite `sort` as `0..n-1` for the children of `parent`.
    fn compact_siblings(&mut self, parent: Option<&str>) {
        let siblings: Vec<String> = self
            .children(parent)
            .into_iter()
            .map(|collection| collection.id.clone())
            .collect();
        for (position, id) in siblings.into_iter().enumerate() {
            if let Some(collection) = self
                .collections
                .iter_mut()
                .find(|collection| collection.id == id)
            {
                collection.sort = i64::try_from(position).unwrap_or(i64::MAX);
            }
        }
    }

    fn check_parent(&self, id: &str, parent: Option<&str>) -> Result<()> {
        if let Some(parent) = parent {
            if !self.contains(parent) {
                return Err(Error::CollectionNotFound {
                    id: parent.to_string(),
                });
            }
            if self.is_in_subtree(parent, id) {
                return Err(Error::CollectionCycle { id: id.to_string() });
            }
        }
        Ok(())
    }

    fn normalize(&mut self) {
        for collection in &mut self.collections {
            collection.title = collection.title.trim().to_string();
            collection.color = collection.color.take().map(|color| normalize_color(&color));
            collection.icon = collection
                .icon
                .take()
                .map(|icon| icon.trim().to_string())
                .filter(|icon| !icon.is_empty());
        }
    }
}

fn normalize_color(value: &str) -> String {
    let value = value.trim().to_lowercase();
    if value.starts_with('#') {
        value
    } else {
        format!("#{value}")
    }
}

/// System collection labels accepted by imports.
#[must_use]
pub fn system_collection(path: &str) -> Option<&'static str> {
    let last = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim()
        .to_lowercase();
    match last.as_str() {
        "unsorted" | "sin clasificar" | "sin carpeta" => Some(UNSORTED_ID),
        "trash" | "papelera" => Some(TRASH_ID),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn tree() -> CollectionTree {
        let mut tree = CollectionTree::new();
        let security = tree.create("Seguridad", None).unwrap();
        let hacking = tree.create("Hacking", Some(security.id.clone())).unwrap();
        tree.create("Herramientas", Some(security.id.clone()))
            .unwrap();
        let dev = tree.create("Desarrollo", None).unwrap();
        tree.create("Rust", Some(dev.id.clone())).unwrap();
        assert_eq!(tree.len(), 5);
        assert_eq!(tree.path(&hacking.id).unwrap(), "Seguridad/Hacking");
        tree
    }

    #[test]
    fn builds_and_sorts_the_tree() {
        let tree = tree();
        let roots: Vec<&str> = tree.roots().iter().map(|c| c.title.as_str()).collect();
        assert_eq!(roots, vec!["Seguridad", "Desarrollo"]);
        let security = tree.roots()[0].clone();
        let children: Vec<&str> = tree
            .children(Some(&security.id))
            .iter()
            .map(|c| c.title.as_str())
            .collect();
        assert_eq!(children, vec!["Hacking", "Herramientas"]);
        assert_eq!(tree.path_titles(&security.id).unwrap(), vec!["Seguridad"]);
    }

    #[test]
    fn prevents_cycles_and_bad_parents() {
        let mut tree = tree();
        let security = tree.roots()[0].id.clone();
        let hacking = tree.children(Some(&security))[0].id.clone();
        let err = tree.move_to(&security, Some(hacking), None).unwrap_err();
        assert_eq!(err.code(), "collection_cycle");
        assert!(
            tree.move_to(&security, Some("missing".into()), None)
                .is_err()
        );
        let err = tree
            .move_to(&security, Some(security.clone()), None)
            .unwrap_err();
        assert_eq!(err.code(), "collection_cycle");
    }

    #[test]
    fn reorder_and_delete_subtree() {
        let mut tree = tree();
        let security = tree.roots()[0].id.clone();
        let children: Vec<String> = tree
            .children(Some(&security))
            .iter()
            .map(|c| c.id.clone())
            .collect();
        let mut reversed = children.clone();
        reversed.reverse();
        tree.reorder(Some(&security), &reversed).unwrap();
        let ordered: Vec<String> = tree
            .children(Some(&security))
            .iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(ordered, reversed);

        let removed = tree.delete_subtree(&security).unwrap();
        assert_eq!(removed.removed.len(), 3);
        assert_eq!(tree.len(), 2);
        assert!(tree.get(&security).is_none());
    }

    #[test]
    fn ensure_path_is_idempotent_and_case_insensitive() {
        let mut tree = CollectionTree::new();
        let first = tree.ensure_path("Seguridad/Hacking").unwrap();
        let again = tree.ensure_path("seguridad/HACKING").unwrap();
        assert_eq!(first.id, again.id);
        assert_eq!(tree.len(), 2);
        assert_eq!(tree.path(&first.id).unwrap(), "Seguridad/Hacking");
    }

    #[test]
    fn json_round_trip_and_validation() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        let tree = tree();
        tree.save(&library).unwrap();
        let loaded = CollectionTree::load(&library).unwrap();
        assert_eq!(loaded, tree);
        assert_eq!(loaded.len(), 5);

        let mut broken = loaded;
        broken.collections[1].parent_id = Some("c_deadbeef".into());
        assert_eq!(
            broken.validate().unwrap_err().code(),
            "collection_not_found"
        );
    }

    #[test]
    fn counts_include_descendants_and_skip_trash() {
        let tree = tree();
        let security = tree.roots()[0].id.clone();
        let hacking = tree.children(Some(&security))[0].id.clone();
        let mut inside = Article::new("https://example.com/a", "A");
        inside.collection_id = Some(hacking.clone());
        let mut parent = Article::new("https://example.com/b", "B");
        parent.collection_id = Some(security.clone());
        let mut trashed = Article::new("https://example.com/c", "C");
        trashed.collection_id = Some(security.clone());
        trashed.trashed_at = Some("2026-01-01T00:00:00Z".into());
        let counts = tree.counts(&[inside, parent, trashed]);
        let parent_count = counts.iter().find(|c| c.id == security).unwrap();
        assert_eq!(parent_count.direct, 1);
        assert_eq!(parent_count.total, 2);
    }

    #[test]
    fn system_names_are_recognized() {
        assert_eq!(system_collection("Unsorted"), Some(UNSORTED_ID));
        assert_eq!(system_collection("Seguridad/Papelera"), Some(TRASH_ID));
        assert_eq!(system_collection("Seguridad"), None);
    }
}
