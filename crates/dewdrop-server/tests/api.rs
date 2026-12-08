//! Integration tests for the local API.
//!
//! The router is exercised in-process through `tower::ServiceExt::oneshot`, so no
//! port is opened and no network is needed.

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
    fn fetch(&self, url: &str) -> Result<FetchedPage> {
        if url.contains("caida") {
            return Err(Error::Network("sin conexión simulada".into()));
        }
        Ok(FetchedPage {
            url: url.to_string(),
            html: PAGE.to_string(),
            status: 200,
            content_type: Some("text/html; charset=utf-8".into()),
        })
    }
}

const PAGE: &str = r#"<!doctype html>
<html lang="es"><head>
<title>Artículo de prueba | Sitio</title>
<meta property="og:title" content="Artículo de prueba">
<meta property="og:site_name" content="Sitio">
<meta name="author" content="Ada">
</head><body>
<nav>Inicio</nav>
<article><h1>Artículo de prueba</h1>
<p>Primer párrafo con contenido suficiente para que la extracción lo considere el cuerpo del
artículo y no descarte el candidato por falta de texto.</p>
<p>Segundo párrafo con más detalle sobre el tema tratado.</p>
</article><footer>Pie</footer>
</body></html>"#;

fn app() -> (tempfile::TempDir, Router) {
    // Keep fixtures under Cargo's target directory: the system TEMP may be
    // restricted for the test process.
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
    settings.network.offline = false;
    // These tests exercise the extraction pipeline with a stubbed fetcher;
    // production defaults to bookmark-only saves.
    settings.network.fetch_content = true;
    let service = Service::open_with_fetcher(settings, Box::new(StubFetcher)).expect("servicio");
    let state = ApiState::new(service, "127.0.0.1", 47821);
    (dir, router(state))
}

async fn call(
    app: &Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = match body {
        Some(value) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(value.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.expect("respuesta");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, headers, value)
}

#[tokio::test]
async fn requests_without_token_are_rejected() {
    let (_dir, app) = app();
    let (status, _, body) = call(&app, "GET", "/v1/health", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "unauthorized");

    let (status, _, _) = call(&app, "GET", "/v1/health", Some("token-incorrecto"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn health_reports_library_and_version() {
    let (_dir, app) = app();
    let (status, _, body) = call(&app, "GET", "/v1/health", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["name"], "dewdrop");
    assert_eq!(body["articles"], 0);
    assert_eq!(body["tokenRequired"], true);
    assert_eq!(body["version"], dewdrop_core::VERSION);
}

#[tokio::test]
async fn saves_an_article_and_returns_its_metadata() {
    let (_dir, app) = app();
    let (status, _, body) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(json!({ "url": "https://example.com/articulo", "tags": ["Lectura"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["title"], "Artículo de prueba");
    assert_eq!(body["status"], "unread");
    assert_eq!(body["tags"][0], "lectura");
    assert_eq!(body["alreadyExisted"], false);
    assert_eq!(body["extractionFailed"], false);
    assert!(body["wordCount"].as_u64().unwrap() > 10);

    let id = body["id"].as_str().unwrap();
    let (status, _, article) = call(
        &app,
        "GET",
        &format!("/v1/articles/{id}"),
        Some(TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        article["content"]
            .as_str()
            .unwrap()
            .contains("Primer párrafo")
    );
    assert!(!article["content"].as_str().unwrap().contains("Inicio"));
}

#[tokio::test]
async fn saving_the_same_url_twice_updates_instead_of_duplicating() {
    let (_dir, app) = app();
    let payload = json!({ "url": "https://example.com/repetido" });
    let (_, _, first) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(payload.clone()),
    )
    .await;
    let (status, _, second) = call(&app, "POST", "/v1/articles", Some(TOKEN), Some(payload)).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(second["alreadyExisted"], true);
    assert_eq!(first["id"], second["id"]);
    assert!(
        second["message"]
            .as_str()
            .unwrap()
            .contains("already saved")
    );

    let (_, _, list) = call(&app, "GET", "/v1/articles", Some(TOKEN), None).await;
    assert_eq!(list["count"], 1);
}

#[tokio::test]
async fn saves_the_link_even_when_extraction_fails() {
    let (_dir, app) = app();
    let (status, _, body) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(json!({ "url": "https://example.com/caida" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["extractionFailed"], true);
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("could not be extracted")
    );
}

#[tokio::test]
async fn invalid_urls_are_rejected_with_a_machine_readable_code() {
    let (_dir, app) = app();
    let (status, _, body) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(json!({ "url": "javascript:alert(1)" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "invalid_url");
}

#[tokio::test]
async fn html_from_the_extension_is_used_without_fetching() {
    let (_dir, app) = app();
    let (status, _, body) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(json!({
            "url": "https://example.com/desde-navegador",
            "title": "Título de la pestaña",
            "html": PAGE,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["title"], "Título de la pestaña");
    assert_eq!(body["extractionFailed"], false);
}

#[tokio::test]
async fn search_filters_and_metadata_updates_work() {
    let (_dir, app) = app();
    for (url, tag) in [
        ("https://example.com/rust", "rust"),
        ("https://example.com/cafe", "cocina"),
    ] {
        call(
            &app,
            "POST",
            "/v1/articles",
            Some(TOKEN),
            Some(json!({ "url": url, "tags": [tag] })),
        )
        .await;
    }

    let (_, _, all) = call(&app, "GET", "/v1/articles", Some(TOKEN), None).await;
    assert_eq!(all["count"], 2);

    let (_, _, tagged) = call(&app, "GET", "/v1/articles?tag=rust", Some(TOKEN), None).await;
    assert_eq!(tagged["count"], 1);
    assert_eq!(tagged["items"][0]["tags"][0], "rust");

    let (_, _, searched) = call(
        &app,
        "GET",
        "/v1/articles?q=p%C3%A1rrafo",
        Some(TOKEN),
        None,
    )
    .await;
    assert_eq!(searched["count"], 2);

    let (_, _, tags) = call(&app, "GET", "/v1/tags", Some(TOKEN), None).await;
    assert_eq!(tags.as_array().unwrap().len(), 2);

    let id = all["items"][0]["id"].as_str().unwrap().to_string();
    let (status, _, patched) = call(
        &app,
        "PATCH",
        &format!("/v1/articles/{id}"),
        Some(TOKEN),
        Some(json!({ "status": "read", "favorite": true, "notes": "mis notas" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["status"], "read");
    assert_eq!(patched["favorite"], true);
    assert_eq!(patched["notes"], "mis notas");

    let (_, _, read) = call(&app, "GET", "/v1/articles?status=read", Some(TOKEN), None).await;
    assert_eq!(read["count"], 1);

    let (status, _, _) = call(
        &app,
        "PATCH",
        &format!("/v1/articles/{id}"),
        Some(TOKEN),
        Some(json!({ "status": "inventado" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn deleting_an_article_removes_it_everywhere() {
    let (_dir, app) = app();
    let (_, _, body) = call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(json!({ "url": "https://example.com/borrar" })),
    )
    .await;
    let id = body["id"].as_str().unwrap().to_string();

    let (status, _, _) = call(
        &app,
        "DELETE",
        &format!("/v1/articles/{id}"),
        Some(TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _, body) = call(
        &app,
        "GET",
        &format!("/v1/articles/{id}"),
        Some(TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");

    let (_, _, list) = call(&app, "GET", "/v1/articles", Some(TOKEN), None).await;
    assert_eq!(list["count"], 0);
}

#[tokio::test]
async fn cors_preflight_only_accepts_extension_origins() {
    let (_dir, app) = app();
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/v1/articles")
        .header(header::ORIGIN, "chrome-extension://abcdefghijklmnop")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .header(
            header::ACCESS_CONTROL_REQUEST_HEADERS,
            "authorization,content-type",
        )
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
    assert_eq!(
        response
            .headers()
            .get("access-control-allow-private-network")
            .unwrap(),
        "true"
    );

    let request = Request::builder()
        .method("OPTIONS")
        .uri("/v1/articles")
        .header(header::ORIGIN, "https://sitio-malicioso.example")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn web_pages_cannot_call_the_api_even_with_a_token() {
    let (_dir, app) = app();
    let request = Request::builder()
        .method("GET")
        .uri("/v1/health")
        .header(header::ORIGIN, "https://sitio-malicioso.example")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn sync_status_is_reported_without_a_remote() {
    let (_dir, app) = app();
    let (status, _, body) = call(&app, "GET", "/v1/sync", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["hasRemote"], false);
    assert!(body["gitAvailable"].as_bool().unwrap());
    assert!(body["summary"].as_str().unwrap().contains("Sin remoto"));
}

#[tokio::test]
async fn sync_without_remote_explains_what_is_missing() {
    let (_dir, app) = app();
    let (status, _, body) = call(&app, "POST", "/v1/sync", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["pushed"], false);
    assert!(body["message"].as_str().unwrap().contains("No hay remoto"));
}

#[tokio::test]
async fn reindex_reports_the_number_of_articles() {
    let (_dir, app) = app();
    call(
        &app,
        "POST",
        "/v1/articles",
        Some(TOKEN),
        Some(json!({ "url": "https://example.com/uno" })),
    )
    .await;
    let (status, _, body) = call(&app, "POST", "/v1/index", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["articles"], 1);
}

#[tokio::test]
async fn unknown_routes_return_the_api_error_shape() {
    let (_dir, app) = app();
    let (status, _, body) = call(&app, "GET", "/v1/nada", Some(TOKEN), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}
