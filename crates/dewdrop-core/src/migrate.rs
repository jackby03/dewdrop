//! Automatic migration from the flat v1 library to the v2 model.
//!
//! The migration is additive and auditable:
//!
//! 1. a full JSON backup is written under `.dewdrop/backups/`;
//! 2. every `folder` is turned into a node of `collections.json`;
//! 3. `collectionId` is written to every `article.json`, while `folder` stays as
//!    a read-only mirror for v1 clients;
//! 4. `library.json` is bumped to schema 2.
//!
//! Running it twice is a no-op, and a failure on one article is reported as a
//! warning instead of stopping the whole library.

use std::path::PathBuf;

use crate::collections::CollectionTree;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::library::Library;
use crate::model::LibraryMeta;
use crate::time;
use crate::{LIBRARY_SCHEMA_VERSION, VERSION};

/// Directory under `.dewdrop/` holding pre-migration copies.
pub const BACKUP_DIR: &str = "backups";

/// What the migration did.
#[derive(Debug, Clone, Default)]
pub struct MigrationReport {
    /// `false` when the library was already v2.
    pub migrated: bool,
    pub from_version: u32,
    pub to_version: u32,
    /// Where the backup was written, when one was needed.
    pub backup: Option<PathBuf>,
    pub collections: usize,
    pub articles: usize,
    pub warnings: Vec<String>,
}

impl MigrationReport {
    /// One-line summary for the UI and the logs.
    #[must_use]
    pub fn summary(&self) -> String {
        if !self.migrated {
            return "la biblioteca ya usa el formato v2".to_string();
        }
        format!(
            "{} marcadores migrados a {} colecciones (copia en {})",
            self.articles,
            self.collections,
            self.backup
                .as_deref()
                .map_or_else(|| "—".to_string(), |p| p.display().to_string())
        )
    }
}

/// Whether opening this library needs a v1 → v2 migration.
pub fn needs_migration(library: &Library) -> Result<bool> {
    let meta = library.read_meta()?;
    if meta.schema_version < LIBRARY_SCHEMA_VERSION {
        return Ok(true);
    }
    if !library.collections_path().is_file() {
        return Ok(true);
    }
    // `library.json` is updated last by the migration, so a v2 marker means the
    // migration completed. Avoid a full `article.json` scan on every open: that
    // scan was the main cost at 10 000 bookmarks.
    Ok(false)
}

/// Migrate the library when needed. Never touches a library that is already v2.
pub fn ensure_v2(library: &Library) -> Result<MigrationReport> {
    if !needs_migration(library)? {
        return Ok(MigrationReport {
            migrated: false,
            from_version: LIBRARY_SCHEMA_VERSION,
            to_version: LIBRARY_SCHEMA_VERSION,
            ..MigrationReport::default()
        });
    }
    migrate(library)
}

/// Force the v1 → v2 migration. The caller normally uses [`ensure_v2`].
pub fn migrate(library: &Library) -> Result<MigrationReport> {
    let meta = library.read_meta()?;
    let from_version = meta.schema_version;
    let stamp = time::compact_stamp(time::now());
    let backup = write_backup(library, &stamp)?;

    let mut tree = match CollectionTree::load(library) {
        Ok(tree) => tree,
        Err(err) => {
            log::warn!("migración: collections.json ilegible, se reconstruye ({err})");
            CollectionTree::new()
        }
    };

    let articles = library.list();
    let total_articles = articles.len();
    let mut folder_paths: Vec<String> = articles
        .iter()
        .filter_map(|article| article.folder.clone())
        .filter(|folder| !folder.trim().is_empty())
        .collect();
    folder_paths.sort();
    folder_paths.dedup();
    for path in &folder_paths {
        if let Err(err) = tree.ensure_path(path) {
            log::warn!("migración: no se pudo crear la colección «{path}»: {err}");
        }
    }

    let mut report = MigrationReport {
        migrated: true,
        from_version,
        to_version: LIBRARY_SCHEMA_VERSION,
        backup: Some(backup),
        collections: tree.len(),
        ..MigrationReport::default()
    };

    for mut article in articles {
        let mut changed = false;
        if article.collection_id.is_none()
            && let Some(folder) = article.folder.as_deref()
            && let Some(collection) = tree.child_by_path(folder)
        {
            article.collection_id = Some(collection.id.clone());
            changed = true;
        }
        if let Some(id) = article.collection_id.clone()
            && !tree.contains(&id)
        {
            // A previous interrupted migration may have written an id before
            // `collections.json`; the folder still identifies the collection.
            if let Some(folder) = article.folder.as_deref()
                && let Some(collection) = tree.child_by_path(folder)
            {
                article.collection_id = Some(collection.id.clone());
            } else {
                report.warnings.push(format!(
                    "{}: la colección «{id}» no existe; el marcador pasa a Sin clasificar",
                    article.id
                ));
                article.collection_id = None;
            }
            changed = true;
        }
        if changed {
            if let Err(err) = article.validate() {
                report
                    .warnings
                    .push(format!("{}: metadatos inválidos ({err})", article.id));
                continue;
            }
            let path = library.article_meta_path(&article.id)?;
            if let Err(err) = fsutil::write_json_pretty(&path, &article) {
                report
                    .warnings
                    .push(format!("{}: no se pudo escribir ({err})", article.id));
                continue;
            }
        }
    }
    report.articles = total_articles;

    tree.save(library)?;
    report.collections = tree.len();

    let mut meta = meta;
    meta.schema_version = LIBRARY_SCHEMA_VERSION;
    meta.generator = Some(format!("dewdrop/{VERSION}"));
    fsutil::write_json_pretty(&library.meta_path(), &meta)?;

    log::info!("migración: {}", report.summary());
    Ok(report)
}

fn write_backup(library: &Library, stamp: &str) -> Result<PathBuf> {
    let directory = library.artifacts_dir().join(BACKUP_DIR);
    fsutil::ensure_dir(&directory)?;
    let mut path = directory.join(format!("pre-v2-{stamp}.json"));
    let mut suffix = 1;
    while path.exists() {
        path = directory.join(format!("pre-v2-{stamp}-{suffix}.json"));
        suffix += 1;
    }
    // A self-contained copy: metadata, readable text and the optional HTML.
    let expected = library.list().len();
    let summary = crate::import_export::export_json(library, &path, true)?;
    if summary.articles != expected {
        return Err(Error::InvalidArgument(format!(
            "la copia de seguridad quedó incompleta ({} de {expected} marcadores); no se migra nada",
            summary.articles
        )));
    }
    Ok(path)
}

impl CollectionTree {
    /// Look up a collection by its slash-separated path, case-insensitively.
    #[must_use]
    pub fn child_by_path(&self, path: &str) -> Option<&crate::collections::Collection> {
        let mut parent: Option<String> = None;
        let mut current = None;
        for part in path
            .split('/')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            let found = self.child_by_title(parent.as_deref(), part)?;
            parent = Some(found.id.clone());
            current = Some(found);
        }
        current
    }
}

/// Read the v1 library metadata even when the file is missing.
#[must_use]
pub fn declared_version(meta: &LibraryMeta) -> u32 {
    meta.schema_version
}

/// Convenience for callers that only need to know whether an error is a
/// collection problem.
#[must_use]
pub fn is_collection_error(error: &Error) -> bool {
    matches!(
        error,
        Error::CollectionNotFound { .. } | Error::CollectionCycle { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Article;
    use pretty_assertions::assert_eq;

    fn v1_library() -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        // Put the library back in the v1 shape: no collections file and a v1
        // metadata document.
        std::fs::remove_file(library.collections_path()).unwrap();
        let mut meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(library.meta_path()).unwrap()).unwrap();
        meta["schemaVersion"] = serde_json::json!(1);
        std::fs::write(
            library.meta_path(),
            serde_json::to_string_pretty(&meta).unwrap(),
        )
        .unwrap();
        (dir, library)
    }

    fn save_v1(library: &Library, title: &str, folder: Option<&str>) -> Article {
        let mut article = Article::new(format!("https://example.com/{title}"), title);
        article.schema_version = 1;
        article.folder = folder.map(str::to_string);
        article.collection_id = None;
        library.save_article(&mut article, "cuerpo", None).unwrap();
        // `save_article` writes the current schema version; force v1 on disk.
        article.schema_version = 1;
        fsutil::write_json_pretty(&library.article_meta_path(&article.id).unwrap(), &article)
            .unwrap();
        article
    }

    #[test]
    fn migrates_folders_to_nested_collections_with_a_backup() {
        let (_dir, library) = v1_library();
        let hacking = save_v1(&library, "hacking", Some("Seguridad/Hacking"));
        let rust = save_v1(&library, "rust", Some("Desarrollo/Rust"));
        let loose = save_v1(&library, "suelto", None);
        assert!(needs_migration(&library).unwrap());

        let report = migrate(&library).unwrap();
        assert!(report.migrated);
        assert_eq!(report.from_version, 1);
        assert_eq!(report.to_version, 2);
        assert_eq!(report.articles, 3);
        assert_eq!(report.collections, 4, "two roots and two children");
        assert!(report.backup.as_deref().is_some_and(|p| p.is_file()));
        assert!(report.backup.as_deref().unwrap().exists());

        let tree = CollectionTree::load(&library).unwrap();
        assert_eq!(tree.len(), 4);
        let reloaded = library.load_meta(&hacking.id).unwrap();
        assert_eq!(reloaded.schema_version, 1);
        assert!(reloaded.collection_id.is_some());
        assert_eq!(
            tree.path(reloaded.collection_id.as_deref().unwrap())
                .unwrap(),
            "Seguridad/Hacking"
        );
        assert_eq!(reloaded.folder.as_deref(), Some("Seguridad/Hacking"));
        assert!(library.load_meta(&rust.id).unwrap().collection_id.is_some());
        assert!(
            library
                .load_meta(&loose.id)
                .unwrap()
                .collection_id
                .is_none()
        );

        let meta = library.read_meta().unwrap();
        assert_eq!(meta.schema_version, 2);
        assert!(!needs_migration(&library).unwrap());

        let second = ensure_v2(&library).unwrap();
        assert!(!second.migrated);
        assert!(second.backup.is_none());
    }

    fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let path = entry.path();
            let target = to.join(entry.file_name());
            if path.is_dir() {
                copy_tree(&path, &target);
            } else {
                std::fs::copy(&path, &target).unwrap();
            }
        }
    }

    #[test]
    fn migrates_the_shared_v1_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("biblioteca");
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../shared/fixtures/biblioteca-v1");
        copy_tree(&fixture, &root);
        let library = Library::open(&root).unwrap();
        let report = ensure_v2(&library).unwrap();
        assert!(report.migrated);
        assert_eq!(report.collections, 4);
        assert_eq!(report.articles, 3);
        assert!(report.backup.as_deref().is_some_and(|path| path.is_file()));
        let tree = CollectionTree::load(&library).unwrap();
        assert_eq!(tree.len(), 4);
        assert!(tree.child_by_path("Seguridad/Hacking").is_some());
        assert!(tree.child_by_path("Desarrollo/Rust").is_some());
        let loose = library
            .list()
            .into_iter()
            .find(|article| article.title == "Enlace suelto")
            .unwrap();
        assert!(loose.collection_id.is_none());
    }

    #[test]
    fn an_interrupted_migration_reuses_the_folder() {
        let (_dir, library) = v1_library();
        let mut article = save_v1(&library, "interrumpido", Some("Seguridad/Hacking"));
        article.collection_id = Some("c_deadbeef".into());
        fsutil::write_json_pretty(&library.article_meta_path(&article.id).unwrap(), &article)
            .unwrap();

        let report = migrate(&library).unwrap();
        assert!(report.warnings.is_empty());
        let reloaded = library.load_meta(&article.id).unwrap();
        let tree = CollectionTree::load(&library).unwrap();
        assert_eq!(
            tree.path(reloaded.collection_id.as_deref().unwrap())
                .unwrap(),
            "Seguridad/Hacking"
        );
    }

    #[test]
    fn migrates_the_repository_library_when_present() {
        let root_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Some(source) = ["dewdrop-library", "open-pocket-library"]
            .iter()
            .map(|name| root_dir.join(name))
            .find(|path| path.is_dir())
        else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("real");
        copy_tree(&source, &root);
        let library = Library::open(&root).unwrap();
        let before = library.list();
        let expected_collections = {
            let mut paths = std::collections::BTreeSet::new();
            for article in &before {
                if let Some(folder) = article.folder.as_deref() {
                    let mut prefix = String::new();
                    for part in folder.split('/') {
                        if !prefix.is_empty() {
                            prefix.push('/');
                        }
                        prefix.push_str(part);
                        paths.insert(prefix.clone());
                    }
                }
            }
            paths.len()
        };
        let report = ensure_v2(&library).unwrap();
        assert!(report.migrated);
        assert!(report.backup.as_deref().is_some_and(|path| path.is_file()));
        assert_eq!(library.list().len(), before.len());
        assert_eq!(
            CollectionTree::load(&library).unwrap().len(),
            expected_collections
        );
        for article in before {
            if article.folder.is_some() {
                let migrated = library.load_meta(&article.id).unwrap();
                assert!(migrated.collection_id.is_some(), "{}", article.id);
                assert_eq!(migrated.url, article.url);
            }
        }
    }

    #[test]
    fn an_empty_new_library_needs_no_migration() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        assert!(!needs_migration(&library).unwrap());
        let report = ensure_v2(&library).unwrap();
        assert!(!report.migrated);
    }
}
