//! Golden round-trip tests over the shared Raindrop fixtures.
//!
//! These tests use the same files the app ships for import previews. The JSON
//! case is strict: importing, exporting and importing again must keep every
//! collection path, tag, note and highlight, including trashed bookmarks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dewdrop_core::Library;
use dewdrop_core::collections::CollectionTree;
use dewdrop_core::migrate::ensure_v2;
use dewdrop_core::model::Article;
use dewdrop_core::raindrop::{self, Format};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/fixtures")
}

fn temp_dir() -> tempfile::TempDir {
    // The system TEMP may be restricted; Cargo's target tmp always belongs to
    // the workspace.
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qa-tmp"));
    std::fs::create_dir_all(&base).expect("carpeta temporal");
    tempfile::tempdir_in(base).expect("carpeta temporal")
}

fn import_fixture(library: &Library, name: &str) -> dewdrop_core::import_export::ImportSummary {
    let path = fixtures().join(name);
    let (format, document) = raindrop::read_path(&path).expect("leer fixture");
    assert_ne!(format, Format::Txt);
    raindrop::import(library, &document, false).expect("importar fixture")
}

fn by_url(library: &Library) -> BTreeMap<String, Article> {
    library
        .list()
        .into_iter()
        .map(|article| (article.url.clone(), article))
        .collect()
}

fn collection_paths(library: &Library) -> BTreeSet<String> {
    let tree = CollectionTree::load(library).expect("árbol de colecciones");
    tree.all()
        .iter()
        .map(|collection| tree.path(&collection.id).expect("ruta de colección"))
        .collect()
}

#[test]
fn raindrop_json_survives_a_full_export_import_cycle() {
    let first = temp_dir();
    let library_a = Library::create(first.path().join("a")).expect("biblioteca A");
    let summary = import_fixture(&library_a, "raindrop-export.json");
    assert_eq!(summary.imported, 4, "marcadores importados: {summary:?}");
    assert_eq!(summary.collections, 4, "colecciones: {summary:?}");
    assert_eq!(summary.highlights, 1, "highlights: {summary:?}");

    let exported = first.path().join("export.json");
    let exported_summary = raindrop::export_json(&library_a, &exported).expect("exportar JSON");
    assert_eq!(exported_summary.articles, 4);
    assert_eq!(exported_summary.collections, 4);
    assert_eq!(exported_summary.highlights, 1);

    let second = temp_dir();
    let library_b = Library::create(second.path().join("b")).expect("biblioteca B");
    let (_, document) = raindrop::read_path(&exported).expect("leer export");
    let reimport = raindrop::import(&library_b, &document, false).expect("reimportar");
    assert_eq!(reimport.imported, 4, "reimportados: {reimport:?}");
    assert!(
        reimport.warnings.is_empty(),
        "avisos: {:?}",
        reimport.warnings
    );

    let original = by_url(&library_a);
    let copy = by_url(&library_b);
    assert_eq!(
        original.keys().collect::<Vec<_>>(),
        copy.keys().collect::<Vec<_>>()
    );
    for (url, left) in &original {
        let right = copy.get(url).unwrap_or_else(|| panic!("falta {url}"));
        assert_eq!(left.title, right.title, "título de {url}");
        assert_eq!(left.notes, right.notes, "nota de {url}");
        assert_eq!(left.description, right.description, "descripción de {url}");
        assert_eq!(left.tags, right.tags, "etiquetas de {url}");
        assert_eq!(left.favorite, right.favorite, "favorito de {url}");
        assert_eq!(left.kind, right.kind, "tipo de {url}");
        assert_eq!(left.is_trashed(), right.is_trashed(), "papelera de {url}");
        assert_eq!(left.cover, right.cover, "portada de {url}");

        let left_tree = CollectionTree::load(&library_a).expect("árbol A");
        let right_tree = CollectionTree::load(&library_b).expect("árbol B");
        let left_path = left
            .collection_id
            .as_deref()
            .map(|id| left_tree.path(id).expect("ruta A"));
        let right_path = right
            .collection_id
            .as_deref()
            .map(|id| right_tree.path(id).expect("ruta B"));
        assert_eq!(left_path, right_path, "colección de {url}");

        assert_eq!(
            left.highlights.len(),
            right.highlights.len(),
            "highlights de {url}"
        );
        for (before, after) in left.highlights.iter().zip(right.highlights.iter()) {
            assert_eq!(before.text, after.text, "texto del highlight de {url}");
            assert_eq!(before.note, after.note, "nota del highlight de {url}");
            assert_eq!(before.color, after.color, "color del highlight de {url}");
            assert_eq!(before.position, after.position, "posición de {url}");
        }
    }

    assert_eq!(
        collection_paths(&library_a),
        collection_paths(&library_b),
        "rutas de colecciones"
    );

    // Importing the same export twice must not duplicate anything.
    let again = raindrop::import(&library_b, &document, false).expect("importar dos veces");
    assert_eq!(again.imported, 0);
    assert_eq!(again.skipped, 4);
    assert_eq!(by_url(&library_b).len(), 4);
}

#[test]
fn raindrop_html_and_csv_fixtures_import_their_collections() {
    for (name, expected) in [
        ("raindrop-export.html", 5usize),
        ("raindrop-export.csv", 4usize),
    ] {
        let dir = temp_dir();
        let library = Library::create(dir.path().join("library")).expect("biblioteca");
        let summary = import_fixture(&library, name);
        assert_eq!(summary.imported, expected, "{name}: {summary:?}");
        assert_eq!(by_url(&library).len(), expected, "{name}");
        assert!(
            collection_paths(&library).contains("Desarrollo/Rust"),
            "{name}: falta Desarrollo/Rust en {:?}",
            collection_paths(&library)
        );
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("crear copia");
    for entry in std::fs::read_dir(from).expect("leer origen") {
        let entry = entry.expect("entrada");
        let destination = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            std::fs::copy(entry.path(), destination).expect("copiar fichero");
        }
    }
}

/// Migration gate promised by F1: the current 275 bookmark library becomes
/// nested collections with no loss. The repository library is local data and
/// ignored by Git, so the test is skipped when it is absent (CI).
#[test]
fn the_v1_library_migrates_every_folder_without_loss() {
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Some(source) = ["dewdrop-library", "open-pocket-library"]
        .iter()
        .map(|name| root_dir.join(name))
        .find(|path| path.is_dir())
    else {
        eprintln!("sin biblioteca local de ejemplo; migración real omitida");
        return;
    };
    let dir = temp_dir();
    let root = dir.path().join("real");
    copy_tree(&source, &root);

    let library = Library::open(&root).expect("abrir copia v1");
    let before = library.list();
    assert!(before.len() > 100, "biblioteca inesperadamente pequeña");
    let mut expected_collections = BTreeSet::new();
    for article in &before {
        if let Some(folder) = article.folder.as_deref() {
            let mut prefix = String::new();
            for part in folder.split('/').filter(|part| !part.trim().is_empty()) {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part.trim());
                expected_collections.insert(prefix.clone());
            }
        }
    }

    let report = ensure_v2(&library).expect("migrar");
    assert!(report.migrated, "la copia debería ser v1");
    assert!(
        report.backup.as_deref().is_some_and(Path::is_file),
        "falta la copia de seguridad"
    );
    assert!(report.warnings.is_empty(), "avisos: {:?}", report.warnings);
    assert_eq!(report.articles, before.len());

    let after = library.list();
    assert_eq!(after.len(), before.len(), "se perdieron marcadores");
    let tree = CollectionTree::load(&library).expect("árbol migrado");
    assert_eq!(
        tree.len(),
        expected_collections.len(),
        "colecciones esperadas: {expected_collections:?}"
    );
    for article in &before {
        let migrated = library.load_meta(&article.id).expect("marcador migrado");
        assert_eq!(migrated.url, article.url);
        assert_eq!(migrated.title, article.title);
        assert_eq!(migrated.notes, article.notes);
        assert_eq!(migrated.tags, article.tags);
        assert_eq!(migrated.favorite, article.favorite);
        assert_eq!(migrated.saved_at, article.saved_at);
        match article.folder.as_deref().map(str::trim) {
            Some(folder) if !folder.is_empty() => {
                let id = migrated.collection_id.as_deref().unwrap_or_else(|| {
                    panic!("{} se quedó sin colección (era {folder})", article.id)
                });
                assert_eq!(
                    tree.path(id).expect("ruta"),
                    folder.trim_matches('/'),
                    "{}",
                    article.id
                );
            }
            _ => assert!(migrated.collection_id.is_none(), "{}", article.id),
        }
    }

    let again = ensure_v2(&library).expect("segunda migración");
    assert!(!again.migrated, "la migración no es idempotente");
    assert_eq!(library.list().len(), before.len());
    assert_eq!(
        CollectionTree::load(&library).expect("árbol").len(),
        tree.len()
    );
}
