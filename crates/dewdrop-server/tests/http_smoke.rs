//! End-to-end smoke test over a real TCP socket.
//!
//! The tests in `api.rs` and `v2.rs` exercise the routes in process. This one
//! starts the actual server on an ephemeral port and checks the wire contract
//! the browser extension depends on: bearer token, CORS preflight for extension
//! origins, the private-network header and a few round trips.

use axum::http::{Method, StatusCode, header};
use dewdrop_core::config::AppConfig;
use dewdrop_core::error::{Error, Result};
use dewdrop_core::extract::{FetchedPage, Fetcher};
use dewdrop_core::service::Service;
use dewdrop_server::{ApiServer, ApiState, spawn};
use serde_json::{Value, json};

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";
const ORIGIN: &str = "chrome-extension://abcdefghijklmnopabcdefghijklmnop";

/// The smoke test never fetches: every save carries the HTML.
struct NoFetch;

impl Fetcher for NoFetch {
    fn fetch(&self, url: &str) -> Result<FetchedPage> {
        Err(Error::Network(format!("unexpected network fetch: {url}")))
    }
}

fn start_server() -> (tempfile::TempDir, ApiServer) {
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
    let service = Service::open_with_fetcher(settings, Box::new(NoFetch)).expect("service");
    let state = ApiState::new(service, "127.0.0.1", 0);
    let server = spawn(state, "127.0.0.1", 0).expect("server");
    (dir, server)
}

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("client")
}

fn request(
    client: &reqwest::blocking::Client,
    method: Method,
    url: &str,
    token: Option<&str>,
    origin: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, reqwest::header::HeaderMap, Value) {
    let mut builder = client.request(method, url);
    if let Some(token) = token {
        builder = builder.bearer_auth(token);
    }
    if let Some(origin) = origin {
        builder = builder.header(header::ORIGIN.as_str(), origin);
    }
    if let Some(body) = body {
        builder = builder.json(&body);
    }
    let response = builder.send().expect("request");
    let status = response.status();
    let headers = response.headers().clone();
    let text = response.text().expect("body");
    let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
    (status, headers, value)
}

const PAGE: &str = r#"<!doctype html><html><head><title>Smoke</title></head><body>
<article><h1>Smoke</h1>
<p>Primer párrafo con suficiente texto para que la extracción lo considere el cuerpo del artículo
y no descarte el candidato por falta de contenido.</p></article></body></html>"#;

#[test]
fn extension_contract_over_a_real_socket() {
    let (_dir, server) = start_server();
    let base = server.base_url();
    let client = client();

    // Health with the token.
    let (status, _, health) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/health"),
        Some(TOKEN),
        None,
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");
    assert_eq!(health["tokenRequired"], true);

    // Without a token.
    let (status, _, _) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/health"),
        None,
        None,
        None,
    );
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // CORS preflight from an extension origin.
    let preflight = client
        .request(Method::OPTIONS, format!("{base}/v1/articles"))
        .header(header::ORIGIN.as_str(), ORIGIN)
        .header("Access-Control-Request-Method", "POST")
        .header(
            "Access-Control-Request-Headers",
            "authorization,content-type",
        )
        .send()
        .expect("preflight");
    assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        preflight
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        ORIGIN
    );
    assert_eq!(
        preflight
            .headers()
            .get("access-control-allow-private-network")
            .unwrap(),
        "true"
    );

    // A regular website cannot use the API.
    let forbidden = client
        .request(Method::OPTIONS, format!("{base}/v1/health"))
        .header(header::ORIGIN.as_str(), "https://malicious.example")
        .send()
        .expect("forbidden");
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    // Save exactly like the extension does.
    let (status, _, saved) = request(
        &client,
        Method::POST,
        &format!("{base}/v1/articles"),
        Some(TOKEN),
        Some(ORIGIN),
        Some(json!({
            "url": "https://cuaderno.example/desde-extension-smoke",
            "title": "Guardado desde la extensión",
            "html": PAGE,
            "tags": ["extension", "smoke"],
        })),
    );
    assert_eq!(status, StatusCode::CREATED, "{saved}");
    assert!(!saved["id"].as_str().unwrap_or_default().is_empty());
    assert_eq!(saved["extractionFailed"], false, "{saved}");

    // The v1 alias sees the saved article.
    let (status, _, list) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/articles?q=extension"),
        Some(TOKEN),
        None,
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert!(list["count"].as_u64().unwrap() >= 1, "{list}");

    // Nested collections.
    let (status, _, parent) = request(
        &client,
        Method::POST,
        &format!("{base}/v1/collections"),
        Some(TOKEN),
        None,
        Some(json!({ "title": "QA smoke", "color": "#3b82f6", "view": "grid" })),
    );
    assert_eq!(status, StatusCode::CREATED, "{parent}");
    let parent_id = parent["id"].as_str().unwrap().to_string();
    assert_eq!(parent["path"], "QA smoke");

    let (status, _, child) = request(
        &client,
        Method::POST,
        &format!("{base}/v1/collections"),
        Some(TOKEN),
        None,
        Some(json!({ "title": "Rust smoke", "parentId": parent_id, "view": "list" })),
    );
    assert_eq!(status, StatusCode::CREATED, "{child}");
    let child_id = child["id"].as_str().unwrap().to_string();
    assert_eq!(child["path"], "QA smoke/Rust smoke");

    // Save a v2 bookmark inside the child collection.
    let (status, _, bookmark) = request(
        &client,
        Method::POST,
        &format!("{base}/v1/bookmarks"),
        Some(TOKEN),
        Some(ORIGIN),
        Some(json!({
            "url": "https://cuaderno.example/raindrop-smoke",
            "title": "Marcador v2 del smoke test",
            "description": "Descripción escrita por el usuario",
            "html": PAGE,
            "tags": ["v2-smoke", "rapidez"],
            "collectionId": child_id,
            "type": "article",
            "favorite": true,
        })),
    );
    assert_eq!(status, StatusCode::CREATED, "{bookmark}");
    assert_eq!(bookmark["collectionId"], child_id.as_str());
    assert_eq!(
        bookmark["description"],
        "Descripción escrita por el usuario"
    );
    let bookmark_id = bookmark["id"].as_str().unwrap().to_string();

    // The parent collection lists the bookmark from its subtree.
    let (status, _, subtree) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/collections/{parent_id}/bookmarks?includeChildren=true"),
        Some(TOKEN),
        None,
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert!(subtree["total"].as_u64().unwrap() >= 1, "{subtree}");

    // Search grammar with tag and favourite.
    let (status, _, found) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/search?q=%23v2-smoke%20is:favorite"),
        Some(TOKEN),
        None,
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert!(found["total"].as_u64().unwrap() >= 1, "{found}");

    // Highlight: create, list globally, edit.
    let (status, _, highlight) = request(
        &client,
        Method::POST,
        &format!("{base}/v1/bookmarks/{bookmark_id}/highlights"),
        Some(TOKEN),
        None,
        Some(json!({
            "text": "texto resaltado del smoke",
            "note": "nota del highlight",
            "color": "blue",
            "position": { "start": 3, "end": 20 },
        })),
    );
    assert_eq!(status, StatusCode::CREATED, "{highlight}");
    assert_eq!(highlight["color"], "blue");
    let highlight_id = highlight["id"].as_str().unwrap().to_string();

    let (_, _, highlights) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/highlights?q=resaltado"),
        Some(TOKEN),
        None,
        None,
    );
    assert!(highlights["total"].as_u64().unwrap() >= 1, "{highlights}");

    let (status, _, edited) = request(
        &client,
        Method::PATCH,
        &format!("{base}/v1/highlights/{highlight_id}"),
        Some(TOKEN),
        None,
        Some(json!({ "note": "nota editada" })),
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited["note"], "nota editada");

    // Trash: move, list and restore.
    let (status, _, deleted) = request(
        &client,
        Method::DELETE,
        &format!("{base}/v1/bookmarks/{bookmark_id}"),
        Some(TOKEN),
        None,
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deleted["trashed"], true);

    let (_, _, trash) = request(
        &client,
        Method::GET,
        &format!("{base}/v1/trash"),
        Some(TOKEN),
        None,
        None,
    );
    assert!(
        trash
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == bookmark_id.as_str()),
        "{trash}"
    );

    let (status, _, restored) = request(
        &client,
        Method::POST,
        &format!("{base}/v1/trash/{bookmark_id}/restore"),
        Some(TOKEN),
        None,
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert!(restored["trashedAt"].is_null(), "{restored}");
}
