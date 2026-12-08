//! Integration tests for the Raindrop-compatible v2 API.
//!
//! Same in-process router as `api.rs`: no port is opened and no network is
//! needed. The tests cover the full v2 flow (collections, bookmarks,
//! highlights, trash and the search grammar) and the v1 alias.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use dewdrop_core::config::AppConfig;
use dewdrop_core::error::{Error, Result};
use dewdrop_core::extract::{FetchedPage, Fetcher};
use dewdrop_core::service::Service;
use dewdrop_server::{ApiState, router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

struct StubFetcher;

impl Fetcher for StubFetcher {
    fn fetch(&self, _url: &str) -> Result<FetchedPage> {
        Err(Error::Network("sin red en las pruebas".into()))
    }
}

const PAGE: &str = r#"<!doctype html>
<html lang="es"><head><title>Página de prueba</title></head>
<body><article><h1>Página de prueba</h1>
<p>Texto suficiente para que la extracción considere este bloque el cuerpo del artículo
y no lo descarte por falta de contenido real en la página.</p>
</article></body></html>"#;

fn app() -> (tempfile::TempDir, Router) {
    // The test binary may run with a restricted system TEMP; keep the fixture
    // under Cargo's own target directory instead.
    let base = option_env!("CARGO_TARGET_TMPDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&base).expect("target tmp");
    let dir = tempfile::tempdir_in(base).expect("temp dir");
    let mut settings = AppConfig {
        library_dir: dir.path().join("library"),
        ..AppConfig::default()
    };
    settings.api.token = TOKEN.to_string();
    settings.network.offline = true;
    settings.network.fetch_content = false;
    let service = Service::open_with_fetcher(settings, Box::new(StubFetcher)).expect("servicio");
    let state = ApiState::new(service, "127.0.0.1", 47821);
    (dir, router(state))
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
    let request = match body {
        Some(value) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(value.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.expect("respuesta");
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, value)
}

async fn save(app: &Router, body: Value) -> Value {
    let (status, saved) = call(app, "POST", "/v1/bookmarks", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
    saved
}

fn create_collection_body(title: &str, parent: Option<&str>) -> Value {
    match parent {
        Some(parent) => json!({ "title": title, "parentId": parent }),
        None => json!({ "title": title }),
    }
}

#[tokio::test]
async fn collections_crud_tree_and_cycle_guard() {
    let (_dir, app) = app();

    let (status, security) = call(
        &app,
        "POST",
        "/v1/collections",
        Some(create_collection_body("Seguridad", None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{security}");
    assert_eq!(security["path"], "Seguridad");
    assert_eq!(security["totalCount"], 0);
    let security_id = security["id"].as_str().unwrap();

    let (status, hacking) = call(
        &app,
        "POST",
        "/v1/collections",
        Some(create_collection_body("Hacking", Some(security_id))),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{hacking}");
    assert_eq!(hacking["path"], "Seguridad/Hacking");
    let hacking_id = hacking["id"].as_str().unwrap();

    let (status, list) = call(&app, "GET", "/v1/collections", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["count"], 2);
    assert_eq!(list["unsorted"]["id"], "-1");
    assert_eq!(list["trash"]["count"], 0);
    assert_eq!(list["collections"].as_array().unwrap().len(), 2);

    let (status, renamed) = call(
        &app,
        "PATCH",
        &format!("/v1/collections/{security_id}"),
        Some(json!({ "title": "Security", "color": "#e5484d", "view": "grid" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["title"], "Security");
    assert_eq!(renamed["color"], "#e5484d");
    assert_eq!(renamed["view"], "grid");

    let (status, error) = call(
        &app,
        "PATCH",
        &format!("/v1/collections/{security_id}"),
        Some(json!({ "parentId": hacking_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["error"]["code"], "collection_cycle");

    let (status, error) = call(
        &app,
        "PATCH",
        "/v1/collections/c_missing",
        Some(json!({ "title": "Nada" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"]["code"], "collection_not_found");

    let (status, deleted) = call(
        &app,
        "DELETE",
        &format!("/v1/collections/{security_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["removed"], 2);
    assert_eq!(deleted["movedToUnsorted"], 0);

    let (_, list) = call(&app, "GET", "/v1/collections", None).await;
    assert_eq!(list["count"], 0);
}

#[tokio::test]
async fn bookmarks_use_collections_and_v2_fields() {
    let (_dir, app) = app();
    let (_, collection) = call(
        &app,
        "POST",
        "/v1/collections",
        Some(create_collection_body("Lectura", None)),
    )
    .await;
    let collection_id = collection["id"].as_str().unwrap();

    let saved = save(
        &app,
        json!({
            "url": "https://example.com/rust",
            "html": PAGE,
            "title": "Rust en paz",
            "collectionId": collection_id,
            "description": "Descripción del usuario",
            "type": "article",
            "tags": ["Rust", "Datos"]
        }),
    )
    .await;
    assert_eq!(saved["collectionId"], collection_id);
    assert_eq!(saved["description"], "Descripción del usuario");
    assert_eq!(saved["type"], "article");
    assert!(
        saved["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tag| tag == "datos")
    );
    assert!(
        saved["tags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tag| tag == "rust")
    );
    let id = saved["id"].as_str().unwrap().to_string();

    let (status, list) = call(
        &app,
        "GET",
        &format!("/v1/bookmarks?collectionId={collection_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["description"], "Descripción del usuario");
    assert_eq!(list["items"][0]["collectionId"], collection_id);

    let (_, collections) = call(&app, "GET", "/v1/collections", None).await;
    let entry = collections["collections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"] == collection_id)
        .unwrap();
    assert_eq!(entry["directCount"], 1);
    assert_eq!(entry["totalCount"], 1);

    let (status, page) = call(
        &app,
        "GET",
        &format!("/v1/collections/{collection_id}/bookmarks?includeChildren=true"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page["total"], 1);
    assert_eq!(page["collection"]["path"], "Lectura");

    let (status, patched) = call(
        &app,
        "PATCH",
        &format!("/v1/bookmarks/{id}"),
        Some(json!({ "collectionId": null, "description": "Otra" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert!(patched["collectionId"].is_null());
    assert_eq!(patched["description"], "Otra");

    let (_, unsorted) = call(&app, "GET", "/v1/bookmarks?collectionId=-1", None).await;
    assert_eq!(unsorted["total"], 1);

    let (_, moved) = call(
        &app,
        "PATCH",
        &format!("/v1/bookmarks/{id}"),
        Some(json!({ "collectionId": collection_id })),
    )
    .await;
    assert_eq!(moved["collectionId"], collection_id);

    // Raindrop represents Unsorted as `-1` as well as `null`.
    let (_, cleared) = call(
        &app,
        "PATCH",
        &format!("/v1/bookmarks/{id}"),
        Some(json!({ "collectionId": -1 })),
    )
    .await;
    assert!(cleared["collectionId"].is_null());

    let (status, trashed) = call(
        &app,
        "PATCH",
        &format!("/v1/bookmarks/{id}"),
        Some(json!({ "trashed": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{trashed}");
    assert!(trashed["trashedAt"].is_string());

    let (_, active) = call(&app, "GET", "/v1/bookmarks", None).await;
    assert_eq!(active["total"], 0);
    let (_, trash) = call(&app, "GET", "/v1/bookmarks?trash=true", None).await;
    assert_eq!(trash["total"], 1);
    let (_, trash_page) = call(&app, "GET", "/v1/trash", None).await;
    assert_eq!(trash_page.as_array().unwrap().len(), 1);

    let (status, restored) = call(&app, "POST", &format!("/v1/trash/{id}/restore"), None).await;
    assert_eq!(status, StatusCode::OK, "{restored}");
    assert!(restored["trashedAt"].is_null());

    let (_, collections) = call(&app, "GET", "/v1/collections", None).await;
    assert_eq!(collections["unsorted"]["count"], 1);
}

#[tokio::test]
async fn deleting_a_collection_moves_bookmarks_or_sends_them_to_trash() {
    let (_dir, app) = app();
    let (_, first) = call(
        &app,
        "POST",
        "/v1/collections",
        Some(create_collection_body("Primera", None)),
    )
    .await;
    let first_id = first["id"].as_str().unwrap().to_string();
    let saved = save(
        &app,
        json!({
            "url": "https://example.com/uno",
            "html": PAGE,
            "collectionId": first_id
        }),
    )
    .await;
    let bookmark_id = saved["id"].as_str().unwrap().to_string();

    let (status, deleted) =
        call(&app, "DELETE", &format!("/v1/collections/{first_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["movedToUnsorted"], 1);
    let (_, bookmark) = call(&app, "GET", &format!("/v1/bookmarks/{bookmark_id}"), None).await;
    assert!(bookmark["collectionId"].is_null());

    let (_, second) = call(
        &app,
        "POST",
        "/v1/collections",
        Some(create_collection_body("Segunda", None)),
    )
    .await;
    let second_id = second["id"].as_str().unwrap();
    let (_, moved) = call(
        &app,
        "PATCH",
        &format!("/v1/bookmarks/{bookmark_id}"),
        Some(json!({ "collectionId": second_id })),
    )
    .await;
    assert_eq!(moved["collectionId"], second_id);

    let (_, deleted) = call(
        &app,
        "DELETE",
        &format!("/v1/collections/{second_id}?strategy=trash"),
        None,
    )
    .await;
    assert_eq!(deleted["movedToTrash"], 1);

    let (_, trash) = call(&app, "GET", "/v1/bookmarks?trash=true", None).await;
    assert_eq!(trash["total"], 1);

    let (status, emptied) = call(&app, "POST", "/v1/trash/empty", None).await;
    assert_eq!(status, StatusCode::OK, "{emptied}");
    assert_eq!(emptied["removed"], 1);
    let (status, _) = call(&app, "GET", &format!("/v1/bookmarks/{bookmark_id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn highlights_are_embedded_and_globally_listed() {
    let (_dir, app) = app();
    let saved = save(
        &app,
        json!({ "url": "https://example.com/highlight", "html": PAGE }),
    )
    .await;
    let id = saved["id"].as_str().unwrap().to_string();

    let (status, highlight) = call(
        &app,
        "POST",
        &format!("/v1/bookmarks/{id}/highlights"),
        Some(json!({
            "text": "El texto importante",
            "note": "Mi nota",
            "color": "blue"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{highlight}");
    assert_eq!(highlight["color"], "blue");
    let highlight_id = highlight["id"].as_str().unwrap().to_string();

    let (_, rows) = call(&app, "GET", &format!("/v1/bookmarks/{id}/highlights"), None).await;
    assert_eq!(rows.as_array().unwrap().len(), 1);

    let (status, global) = call(&app, "GET", "/v1/highlights?q=importante", None).await;
    assert_eq!(status, StatusCode::OK, "{global}");
    assert_eq!(global["total"], 1);
    assert_eq!(global["items"][0]["articleId"], id);
    assert_eq!(global["items"][0]["highlight"]["note"], "Mi nota");

    let (status, patched) = call(
        &app,
        "PATCH",
        &format!("/v1/highlights/{highlight_id}"),
        Some(json!({ "note": "Nota editada", "color": "red" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(patched["note"], "Nota editada");
    assert_eq!(patched["color"], "red");

    let (_, detail) = call(&app, "GET", &format!("/v1/bookmarks/{id}"), None).await;
    assert_eq!(detail["highlights"][0]["color"], "red");
    assert_eq!(detail["description"], "");

    let (status, error) = call(
        &app,
        "PATCH",
        "/v1/highlights/h_missing",
        Some(json!({ "note": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"]["code"], "highlight_not_found");

    let (status, _) = call(
        &app,
        "DELETE",
        &format!("/v1/highlights/{highlight_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, global) = call(&app, "GET", "/v1/highlights", None).await;
    assert_eq!(global["total"], 0);
}

#[tokio::test]
async fn search_grammar_combines_filters() {
    let (_dir, app) = app();
    let (_, collection) = call(
        &app,
        "POST",
        "/v1/collections",
        Some(create_collection_body("Seguridad", None)),
    )
    .await;
    let collection_id = collection["id"].as_str().unwrap().to_string();

    save(
        &app,
        json!({
            "url": "https://github.com/rust-lang/rust",
            "html": PAGE,
            "title": "Repositorio de Rust",
            "collectionId": collection_id,
            "type": "link",
            "tags": ["rust", "codigo"]
        }),
    )
    .await;
    save(
        &app,
        json!({
            "url": "https://vimeo.com/123",
            "html": PAGE,
            "title": "Charla sobre Rust",
            "type": "video",
            "tags": ["rust"]
        }),
    )
    .await;

    let (_, hits) = call(&app, "GET", "/v1/search?q=%23rust", None).await;
    assert_eq!(hits["total"], 2);

    let (_, hits) = call(&app, "GET", "/v1/search?q=type%3Avideo", None).await;
    assert_eq!(hits["total"], 1);
    assert_eq!(hits["items"][0]["type"], "video");

    let (_, hits) = call(&app, "GET", "/v1/search?q=collection%3ASeguridad", None).await;
    assert_eq!(hits["total"], 1);
    assert_eq!(hits["items"][0]["collectionId"], collection_id);

    let (_, hits) = call(&app, "GET", "/v1/search?q=domain%3Agithub.com%20rust", None).await;
    assert_eq!(hits["total"], 1);

    let (_, hits) = call(&app, "GET", "/v1/search?q=is%3Afavorite", None).await;
    assert_eq!(hits["total"], 0);

    // Free text still works through the old listing route.
    let (_, list) = call(&app, "GET", "/v1/bookmarks?q=Charla", None).await;
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["title"], "Charla sobre Rust");
}

#[tokio::test]
async fn v2_routes_keep_the_token_and_origin_guard() {
    let (_dir, app) = app();

    let request = Request::builder()
        .method("GET")
        .uri("/v1/collections")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let request = Request::builder()
        .method("OPTIONS")
        .uri("/v1/bookmarks")
        .header(header::ORIGIN, "chrome-extension://abcdefghijklmnop")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "chrome-extension://abcdefghijklmnop"
    );

    let request = Request::builder()
        .method("GET")
        .uri("/v1/collections")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::ORIGIN, "https://example.com")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_bad_collection_does_not_half_save_the_bookmark() {
    let (_dir, app) = app();
    let (status, error) = call(
        &app,
        "POST",
        "/v1/bookmarks",
        Some(json!({
            "url": "https://example.com/nada",
            "html": PAGE,
            "collectionId": "c_no_existe"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error["error"]["code"], "collection_not_found");

    let (_, list) = call(&app, "GET", "/v1/bookmarks", None).await;
    assert_eq!(list["total"], 0);
}

#[tokio::test]
async fn saving_the_same_url_again_keeps_the_readable_copy() {
    let (_dir, app) = app();
    let first = save(
        &app,
        json!({ "url": "https://example.com/repetido", "html": PAGE }),
    )
    .await;
    let id = first["id"].as_str().unwrap().to_string();
    let (_, before) = call(&app, "GET", &format!("/v1/bookmarks/{id}"), None).await;
    assert!(
        before["content"]
            .as_str()
            .unwrap()
            .contains("Texto suficiente")
    );

    // A bookmark-only save (no HTML, offline) must not wipe content.md.
    let again = save(&app, json!({ "url": "https://example.com/repetido" })).await;
    assert_eq!(again["id"], id);
    assert_eq!(again["alreadyExisted"], true);

    let (_, after) = call(&app, "GET", &format!("/v1/bookmarks/{id}"), None).await;
    assert!(
        after["content"]
            .as_str()
            .unwrap()
            .contains("Texto suficiente")
    );
    assert!(after["wordCount"].as_u64().unwrap() > 3);
}

#[tokio::test]
async fn v1_articles_remains_an_alias_with_permanent_delete() {
    let (_dir, app) = app();
    let (status, saved) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(json!({ "url": "https://example.com/v1", "html": PAGE })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
    let id = saved["id"].as_str().unwrap().to_string();

    let (status, detail) = call(&app, "GET", &format!("/v1/bookmarks/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["url"], "https://example.com/v1");

    let (status, banned) = call(&app, "DELETE", &format!("/v1/articles/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(banned.is_null());
    let (status, _) = call(&app, "GET", &format!("/v1/bookmarks/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let saved = save(
        &app,
        json!({ "url": "https://example.com/basura", "html": PAGE }),
    )
    .await;
    let id = saved["id"].as_str().unwrap().to_string();
    let (status, deleted) = call(
        &app,
        "DELETE",
        &format!("/v1/bookmarks/{id}?permanent=true"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{deleted}");
    assert_eq!(deleted["deleted"], true);
    let (status, _) = call(&app, "GET", &format!("/v1/bookmarks/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
