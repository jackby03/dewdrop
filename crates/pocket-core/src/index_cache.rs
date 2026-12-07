//! Persistent search index cache (`redb`).
//!
//! This is always a derived cache: `article.json`, `content.md` and
//! `collections.json` remain the source of truth. The database lives in
//! `.open-pocket/index.redb`, is versioned separately from the library format
//! and is never synchronized.
//!
//! The cache stores the parsed article metadata, the flattened body and the
//! `(mtime, size)` stamps of both files. Reconciliation can therefore compare
//! the directory with the snapshot without reading `content.md` for unchanged
//! bookmarks.

use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil;
use crate::library::Library;
use crate::model::Article;

/// Bump when the cached representation changes.
pub(crate) const CACHE_VERSION: u64 = 1;

const DOCS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("docs");
const META_TABLE: TableDefinition<&str, &str> = TableDefinition::new("meta");

const META_VERSION: &str = "version";
const META_BUILT_AT: &str = "builtAt";
const META_COMPLETE: &str = "complete";

/// Timestamps and sizes used to decide whether a bookmark changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileStamps {
    pub article_mtime: u64,
    pub article_size: u64,
    pub content_mtime: u64,
    pub content_size: u64,
}

impl FileStamps {
    /// Read both files' stamps; a missing file is represented as zeros.
    #[must_use]
    pub(crate) fn capture(library: &Library, id: &str) -> Self {
        let article = library
            .article_meta_path(id)
            .ok()
            .and_then(|path| file_stamp(&path))
            .unwrap_or_default();
        let content = library
            .article_content_path(id)
            .ok()
            .and_then(|path| file_stamp(&path))
            .unwrap_or_default();
        Self {
            article_mtime: article.0,
            article_size: article.1,
            content_mtime: content.0,
            content_size: content.1,
        }
    }
}

fn file_stamp(path: &std::path::Path) -> Option<(u64, u64)> {
    let metadata = std::fs::metadata(path).ok()?;
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX))
        .unwrap_or(0);
    Some((mtime, metadata.len()))
}

/// One document as stored in the cache.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CachedDocument {
    pub article: Article,
    /// Flattened `content.md`; kept here so loading does not read the file.
    pub body: String,
    pub stamps: FileStamps,
}

impl CachedDocument {
    /// Capture a document and the current stamps of its files.
    #[must_use]
    pub(crate) fn capture(library: &Library, article: &Article, body: &str) -> Self {
        Self {
            article: article.clone(),
            body: body.to_string(),
            stamps: FileStamps::capture(library, &article.id),
        }
    }
}

/// Snapshot read from the cache.
#[derive(Debug, Default)]
pub(crate) struct CacheSnapshot {
    pub documents: Vec<CachedDocument>,
    /// Whether the previous build finished (as opposed to being interrupted).
    pub complete: bool,
}

/// Open `redb` cache. The database handle is kept for the process lifetime.
pub(crate) struct IndexCache {
    db: Database,
    path: PathBuf,
}

impl std::fmt::Debug for IndexCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IndexCache")
            .field("path", &self.path)
            .finish()
    }
}

impl IndexCache {
    /// Open the cache, recovering from missing, corrupt or old files.
    pub(crate) fn open(library: &Library) -> Result<Self> {
        fsutil::ensure_dir(&library.artifacts_dir())?;
        let path = library.index_cache_path();
        let db = match Database::create(&path) {
            Ok(db) => db,
            Err(first) => {
                // A live lock must not be broken; any other error is treated as
                // a corrupt cache and recreated from scratch.
                if matches!(
                    first,
                    redb::DatabaseError::DatabaseAlreadyOpen
                        | redb::DatabaseError::LockProtocolMismatch
                ) {
                    return Err(Error::Index(format!(
                        "no se pudo abrir index.redb: {first}"
                    )));
                }
                log::warn!("índice: index.redb ilegible, se recrea ({first})");
                fsutil::remove_if_exists(&path)?;
                Database::create(&path)
                    .map_err(|err| Error::Index(format!("no se pudo recrear index.redb: {err}")))?
            }
        };
        let cache = Self { db, path };
        if !cache.is_current()? {
            cache.clear()?;
            cache.write_meta(false)?;
        }
        Ok(cache)
    }

    /// Whether the stored cache version is the one understood by this build.
    fn is_current(&self) -> Result<bool> {
        let txn = self
            .db
            .begin_read()
            .map_err(|err| Error::Index(err.to_string()))?;
        let table = match txn.open_table(META_TABLE) {
            Ok(table) => table,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(false),
            Err(err) => return Err(Error::Index(err.to_string())),
        };
        let version = table
            .get(META_VERSION)
            .map_err(|err| Error::Index(err.to_string()))?
            .and_then(|value| value.value().parse::<u64>().ok());
        Ok(version == Some(CACHE_VERSION))
    }

    /// Read all cached documents.
    pub(crate) fn load(&self) -> Result<CacheSnapshot> {
        let txn = self
            .db
            .begin_read()
            .map_err(|err| Error::Index(err.to_string()))?;
        let complete = match txn.open_table(META_TABLE) {
            Ok(table) => table
                .get(META_COMPLETE)
                .map_err(|err| Error::Index(err.to_string()))?
                .is_some_and(|value| value.value() == "1"),
            Err(redb::TableError::TableDoesNotExist(_)) => false,
            Err(err) => return Err(Error::Index(err.to_string())),
        };
        let table = match txn.open_table(DOCS_TABLE) {
            Ok(table) => table,
            Err(redb::TableError::TableDoesNotExist(_)) => {
                return Ok(CacheSnapshot {
                    documents: Vec::new(),
                    complete: false,
                });
            }
            Err(err) => return Err(Error::Index(err.to_string())),
        };
        let mut documents = Vec::new();
        for entry in table.iter().map_err(|err| Error::Index(err.to_string()))? {
            let (_, value) = entry.map_err(|err| Error::Index(err.to_string()))?;
            let document: CachedDocument = serde_json::from_str(value.value())
                .map_err(|err| Error::Index(format!("documento de índice inválido: {err}")))?;
            documents.push(document);
        }
        Ok(CacheSnapshot {
            documents,
            complete,
        })
    }

    /// Insert or replace a batch of documents without forcing a flush. Used by
    /// background reconciliation and full rebuilds, which end with
    /// [`IndexCache::write_meta`].
    pub(crate) fn put_many(&self, documents: &[CachedDocument]) -> Result<()> {
        self.put_many_with_durability(documents, false)
    }

    /// Insert or replace documents from a foreground write and flush them.
    pub(crate) fn put_many_durable(&self, documents: &[CachedDocument]) -> Result<()> {
        self.put_many_with_durability(documents, true)
    }

    fn put_many_with_durability(&self, documents: &[CachedDocument], durable: bool) -> Result<()> {
        if documents.is_empty() {
            return Ok(());
        }
        let mut txn = self
            .db
            .begin_write()
            .map_err(|err| Error::Index(err.to_string()))?;
        if !durable {
            txn.set_durability(redb::Durability::None)
                .map_err(|err| Error::Index(err.to_string()))?;
        }
        {
            let mut table = txn
                .open_table(DOCS_TABLE)
                .map_err(|err| Error::Index(err.to_string()))?;
            for document in documents {
                let json =
                    serde_json::to_string(document).map_err(|err| Error::Index(err.to_string()))?;
                table
                    .insert(document.article.id.as_str(), json.as_str())
                    .map_err(|err| Error::Index(err.to_string()))?;
            }
        }
        txn.commit().map_err(|err| Error::Index(err.to_string()))
    }

    /// Remove ids from the cache without forcing a flush.
    pub(crate) fn remove_many(&self, ids: &[String]) -> Result<()> {
        self.remove_many_with_durability(ids, false)
    }

    /// Remove ids from a foreground write and flush them.
    pub(crate) fn remove_many_durable(&self, ids: &[String]) -> Result<()> {
        self.remove_many_with_durability(ids, true)
    }

    fn remove_many_with_durability(&self, ids: &[String], durable: bool) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut txn = self
            .db
            .begin_write()
            .map_err(|err| Error::Index(err.to_string()))?;
        if !durable {
            txn.set_durability(redb::Durability::None)
                .map_err(|err| Error::Index(err.to_string()))?;
        }
        {
            let mut table = txn
                .open_table(DOCS_TABLE)
                .map_err(|err| Error::Index(err.to_string()))?;
            for id in ids {
                table
                    .remove(id.as_str())
                    .map_err(|err| Error::Index(err.to_string()))?;
            }
        }
        txn.commit().map_err(|err| Error::Index(err.to_string()))
    }

    /// Remove every document and mark the cache incomplete.
    pub(crate) fn clear(&self) -> Result<()> {
        let txn = self
            .db
            .begin_write()
            .map_err(|err| Error::Index(err.to_string()))?;
        let _ = txn.delete_table(DOCS_TABLE);
        let _ = txn.delete_table(META_TABLE);
        txn.commit().map_err(|err| Error::Index(err.to_string()))?;
        self.write_meta(false)
    }

    /// Write version and completion markers.
    pub(crate) fn write_meta(&self, complete: bool) -> Result<()> {
        let txn = self
            .db
            .begin_write()
            .map_err(|err| Error::Index(err.to_string()))?;
        {
            let mut table = txn
                .open_table(META_TABLE)
                .map_err(|err| Error::Index(err.to_string()))?;
            let version = CACHE_VERSION.to_string();
            table
                .insert(META_VERSION, version.as_str())
                .map_err(|err| Error::Index(err.to_string()))?;
            let now = crate::time::now_rfc3339();
            table
                .insert(META_BUILT_AT, now.as_str())
                .map_err(|err| Error::Index(err.to_string()))?;
            table
                .insert(META_COMPLETE, if complete { "1" } else { "0" })
                .map_err(|err| Error::Index(err.to_string()))?;
        }
        txn.commit().map_err(|err| Error::Index(err.to_string()))
    }

    /// Delete the cache file. The caller must have dropped every handle.
    pub(crate) fn delete_file(library: &Library) -> Result<()> {
        fsutil::remove_if_exists(&library.index_cache_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        (dir, library)
    }

    #[test]
    fn round_trip_and_version_recovery() {
        let (_dir, library) = library();
        let article = Article::new("https://example.com/a", "A");
        let cache = IndexCache::open(&library).unwrap();
        cache
            .put_many(&[CachedDocument::capture(&library, &article, "cuerpo")])
            .unwrap();
        cache.write_meta(true).unwrap();
        drop(cache);

        let cache = IndexCache::open(&library).unwrap();
        let snapshot = cache.load().unwrap();
        assert!(snapshot.complete);
        assert_eq!(snapshot.documents.len(), 1);
        assert_eq!(snapshot.documents[0].article.id, article.id);
        assert_eq!(snapshot.documents[0].body, "cuerpo");
    }

    #[test]
    fn corrupt_file_is_recreated() {
        let (_dir, library) = library();
        std::fs::write(library.index_cache_path(), b"not a redb file").unwrap();
        let cache = IndexCache::open(&library).unwrap();
        assert!(cache.load().unwrap().documents.is_empty());
    }

    #[test]
    fn version_mismatch_is_cleared_and_upgraded() {
        let (_dir, library) = library();
        let article = Article::new("https://example.com/a", "A");
        {
            let cache = IndexCache::open(&library).unwrap();
            cache
                .put_many(&[CachedDocument::capture(&library, &article, "cuerpo")])
                .unwrap();
            cache.write_meta(true).unwrap();
            let txn = cache.db.begin_write().unwrap();
            {
                let mut table = txn.open_table(META_TABLE).unwrap();
                table.insert(META_VERSION, "999").unwrap();
            }
            txn.commit().unwrap();
        }
        let cache = IndexCache::open(&library).unwrap();
        let snapshot = cache.load().unwrap();
        assert!(snapshot.documents.is_empty());
        assert!(!snapshot.complete);
    }

    #[test]
    fn clear_removes_documents_and_marks_incomplete() {
        let (_dir, library) = library();
        let article = Article::new("https://example.com/a", "A");
        let cache = IndexCache::open(&library).unwrap();
        cache
            .put_many(&[CachedDocument::capture(&library, &article, "cuerpo")])
            .unwrap();
        cache.write_meta(true).unwrap();
        cache.clear().unwrap();
        let snapshot = cache.load().unwrap();
        assert!(snapshot.documents.is_empty());
        assert!(!snapshot.complete);
    }
}
