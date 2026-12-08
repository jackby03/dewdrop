//! Integration tests for the persistent `redb` index cache.

use std::path::PathBuf;
use std::time::Duration;

use dewdrop_core::Library;
use dewdrop_core::index::{SearchIndex, SearchQuery};
use dewdrop_core::model::Article;

fn temp_dir() -> tempfile::TempDir {
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/qa-tmp"));
    std::fs::create_dir_all(&base).expect("carpeta temporal");
    tempfile::tempdir_in(base).expect("carpeta temporal")
}

fn library() -> (tempfile::TempDir, Library) {
    let dir = temp_dir();
    let library = Library::create(dir.path().join("lib")).expect("biblioteca");
    (dir, library)
}

fn save(library: &Library, slug: &str, title: &str, body: &str) -> Article {
    let mut article = Article::new(format!("https://example.com/{slug}"), title);
    article.tags = vec!["índice".into()];
    library
        .save_article(&mut article, body, None)
        .expect("guardar");
    article
}

#[test]
fn missing_cache_is_built_and_loaded_on_the_next_open() {
    let (_dir, library) = library();
    save(&library, "uno", "Uno", "cuerpo uno");
    save(&library, "dos", "Dos", "cuerpo dos");

    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.len(), 2);
    assert!(library.index_cache_path().is_file());
    drop(index);

    let hot = SearchIndex::open(&library);
    assert_eq!(hot.len(), 2, "el snapshot se carga al abrir");
    assert!(hot.stats().cache_loaded);
    assert!(hot.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(hot.len(), 2);
}

#[test]
fn stale_content_is_reconciled_without_a_full_rebuild() {
    let (_dir, library) = library();
    let article = save(&library, "cambio", "Cambio", "texto viejo");
    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.search(&SearchQuery::text("viejo")).len(), 1);
    drop(index);

    let mut meta = library.load_meta(&article.id).unwrap();
    meta.notes = "nota nueva".into();
    library
        .save_article(&mut meta, "texto nuevo irrepetible", None)
        .unwrap();

    let index = SearchIndex::open(&library);
    assert_eq!(index.len(), 1);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.search(&SearchQuery::text("irrepetible")).len(), 1);
    assert_eq!(index.search(&SearchQuery::text("viejo")).len(), 0);
    assert_eq!(index.search(&SearchQuery::text("nota nueva")).len(), 1);
}

#[test]
fn deleted_articles_are_removed_from_the_snapshot() {
    let (_dir, library) = library();
    let keep = save(&library, "queda", "Queda", "cuerpo");
    let remove = save(&library, "borra", "Borra", "cuerpo");
    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.len(), 2);
    drop(index);

    library.delete(&remove.id).unwrap();
    let index = SearchIndex::open(&library);
    assert_eq!(index.len(), 2, "el snapshot antiguo se carga primero");
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.len(), 1);
    assert_eq!(
        index
            .search(&SearchQuery::text("Queda"))
            .first()
            .map(|hit| hit.id.as_str()),
        Some(keep.id.as_str())
    );
}

#[test]
fn corrupt_cache_is_recreated() {
    let (_dir, library) = library();
    save(&library, "roto", "Roto", "cuerpo");
    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    drop(index);

    std::fs::write(library.index_cache_path(), b"not a redb database").unwrap();
    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.len(), 1);
    assert!(index.search(&SearchQuery::text("cuerpo")).len() == 1);
}

#[test]
fn moving_the_library_keeps_the_snapshot_valid() {
    let (dir, library) = library();
    save(&library, "movido", "Movido", "cuerpo");
    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    drop(index);

    let moved = dir.path().join("movida");
    std::fs::rename(library.root(), &moved).unwrap();
    let library = Library::open(&moved).unwrap();
    let index = SearchIndex::open(&library);
    assert_eq!(index.len(), 1);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.search(&SearchQuery::text("cuerpo")).len(), 1);
}

#[test]
fn content_md_change_alone_is_reconciled() {
    let (_dir, library) = library();
    let article = save(&library, "contenido", "Contenido", "texto original");
    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    drop(index);

    std::fs::write(
        library.article_content_path(&article.id).unwrap(),
        "# Cambiado\n\nsolo cambia el contenido\n",
    )
    .unwrap();

    let index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.search(&SearchQuery::text("solo cambia")).len(), 1);
    assert_eq!(index.search(&SearchQuery::text("texto original")).len(), 0);
}

#[test]
fn reindex_rebuilds_the_cache_from_scratch() {
    let (_dir, library) = library();
    save(&library, "reindex", "Reindex", "cuerpo");
    let mut index = SearchIndex::open(&library);
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert!(library.index_cache_path().is_file());

    let rebuilt = index.reindex(&library).expect("reindexar");
    assert_eq!(rebuilt, 1);
    assert!(library.index_cache_path().is_file());
    assert!(index.wait_until_ready(Duration::from_secs(30)));
    assert_eq!(index.len(), 1);
}
