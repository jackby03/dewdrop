//! Raindrop-compatible v2 endpoints.
//!
//! These routes sit next to the v1 article routes and share the same
//! [`pocket_core::service::Service`]. `/v1/articles` stays as an exact alias of
//! the v1 behaviour (including permanent delete); the new surface lives under
//! `/v1/collections`, `/v1/bookmarks`, `/v1/highlights`, `/v1/trash` and
//! `/v1/search`.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use pocket_core::collections::{
    Collection, CollectionCount, CollectionPatch, CollectionTree, CollectionView, TRASH_ID,
    UNSORTED_ID,
};
use pocket_core::error::Error;
use pocket_core::highlights::{
    Highlight, HighlightColor, HighlightEntry, HighlightPatch, HighlightPosition,
};
use pocket_core::index::{SearchHit, SearchQuery};
use pocket_core::model::{Article, ArticleKind, Status};
use pocket_core::service::{ArticlePatch, SaveRequest, Service};
use serde::{Deserialize, Serialize};

use crate::{ApiError, ApiState};

/// Build the v2 routes with the shared state type.
pub fn routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/v1/collections",
            get(list_collections).post(create_collection),
        )
        .route(
            "/v1/collections/{id}",
            patch(update_collection).delete(delete_collection),
        )
        .route("/v1/collections/{id}/bookmarks", get(collection_bookmarks))
        .route("/v1/bookmarks", get(list_bookmarks).post(create_bookmark))
        .route(
            "/v1/bookmarks/{id}",
            get(get_bookmark)
                .patch(patch_bookmark)
                .delete(delete_bookmark),
        )
        .route(
            "/v1/bookmarks/{id}/highlights",
            get(list_bookmark_highlights).post(create_highlight),
        )
        .route("/v1/highlights", get(list_highlights))
        .route(
            "/v1/highlights/{id}",
            patch(update_highlight).delete(delete_highlight),
        )
        .route("/v1/trash", get(list_trash))
        .route("/v1/trash/empty", post(empty_trash))
        .route("/v1/trash/{id}/restore", post(restore_bookmark))
        .route("/v1/search", get(search))
}

// ---------------------------------------------------------------------------
// Collections
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CollectionResponse {
    id: String,
    title: String,
    parent_id: Option<String>,
    sort: i64,
    icon: Option<String>,
    color: Option<String>,
    view: &'static str,
    path: String,
    direct_count: usize,
    total_count: usize,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemCollectionResponse {
    id: &'static str,
    title: &'static str,
    path: &'static str,
    count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CollectionsResponse {
    schema_version: u32,
    collections: Vec<CollectionResponse>,
    unsorted: SystemCollectionResponse,
    trash: SystemCollectionResponse,
    count: usize,
}

fn collection_response(
    collection: &Collection,
    counts: &HashMap<String, CollectionCount>,
    tree: &CollectionTree,
) -> CollectionResponse {
    let count = counts.get(&collection.id);
    CollectionResponse {
        id: collection.id.clone(),
        title: collection.title.clone(),
        parent_id: collection.parent_id.clone(),
        sort: collection.sort,
        icon: collection.icon.clone(),
        color: collection.color.clone(),
        view: collection.view.as_str(),
        path: tree.path(&collection.id).unwrap_or_default(),
        direct_count: count.map_or(0, |count| count.direct),
        total_count: count.map_or(0, |count| count.total),
        created_at: collection.created_at.clone(),
        updated_at: collection.updated_at.clone(),
    }
}

async fn list_collections(
    State(state): State<ApiState>,
) -> std::result::Result<Json<CollectionsResponse>, ApiError> {
    let service = state.lock();
    let tree = service.collections();
    let counts: HashMap<String, CollectionCount> = service
        .collection_counts()
        .into_iter()
        .map(|count| (count.id.clone(), count))
        .collect();
    let articles = service.library().list();
    let unsorted = articles
        .iter()
        .filter(|article| article.is_unsorted())
        .count();
    let trashed = articles
        .iter()
        .filter(|article| article.is_trashed())
        .count();
    Ok(Json(CollectionsResponse {
        schema_version: pocket_core::collections::COLLECTIONS_VERSION,
        collections: tree
            .all()
            .iter()
            .map(|collection| collection_response(collection, &counts, tree))
            .collect(),
        unsorted: SystemCollectionResponse {
            id: UNSORTED_ID,
            title: "Sin clasificar",
            path: "Sin clasificar",
            count: unsorted,
        },
        trash: SystemCollectionResponse {
            id: TRASH_ID,
            title: "Papelera",
            path: "Papelera",
            count: trashed,
        },
        count: tree.len(),
    }))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CreateCollectionBody {
    title: String,
    parent_id: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    view: Option<String>,
}

fn parse_view(value: Option<&str>) -> std::result::Result<CollectionView, ApiError> {
    match value {
        Some(value) => CollectionView::parse(value).ok_or_else(|| {
            ApiError(Error::InvalidArgument(format!(
                "vista desconocida: «{value}» (list, simple, grid o masonry)"
            )))
        }),
        None => Ok(CollectionView::List),
    }
}

async fn create_collection(
    State(state): State<ApiState>,
    Json(body): Json<CreateCollectionBody>,
) -> std::result::Result<(StatusCode, Json<CollectionResponse>), ApiError> {
    let view = match body.view.as_deref() {
        Some(value) => Some(parse_view(Some(value))?),
        None => None,
    };
    let collection = crate::blocking(state, move |service| {
        let mut collection = service.create_collection(&body.title, body.parent_id.as_deref())?;
        if body.icon.is_some() || body.color.is_some() || view.is_some() {
            collection = service.update_collection(
                &collection.id,
                CollectionPatch {
                    icon: body.icon.map(Some),
                    color: body.color.map(Some),
                    view,
                    ..CollectionPatch::default()
                },
            )?;
        }
        let tree = service.collections();
        let counts: HashMap<String, CollectionCount> = service
            .collection_counts()
            .into_iter()
            .map(|count| (count.id.clone(), count))
            .collect();
        Ok(collection_response(&collection, &counts, tree))
    })
    .await?;
    Ok((StatusCode::CREATED, Json(collection)))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PatchCollectionBody {
    title: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    parent_id: Option<Option<String>>,
    sort: Option<i64>,
    #[serde(default, deserialize_with = "double_option")]
    icon: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    color: Option<Option<String>>,
    view: Option<String>,
}

async fn update_collection(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<PatchCollectionBody>,
) -> std::result::Result<Json<CollectionResponse>, ApiError> {
    let view = match body.view.as_deref() {
        Some(value) => Some(parse_view(Some(value))?),
        None => None,
    };
    let patch = CollectionPatch {
        title: body.title,
        parent_id: body.parent_id,
        sort: body.sort,
        icon: body.icon,
        color: body.color,
        view,
    };
    let collection = crate::blocking(state, move |service| {
        let collection = service.update_collection(&id, patch)?;
        let tree = service.collections();
        let counts: HashMap<String, CollectionCount> = service
            .collection_counts()
            .into_iter()
            .map(|count| (count.id.clone(), count))
            .collect();
        Ok(collection_response(&collection, &counts, tree))
    })
    .await?;
    Ok(Json(collection))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct DeleteCollectionQuery {
    strategy: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeleteCollectionResponse {
    removed: usize,
    moved_to_unsorted: usize,
    moved_to_trash: usize,
}

async fn delete_collection(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Query(query): Query<DeleteCollectionQuery>,
) -> std::result::Result<Json<DeleteCollectionResponse>, ApiError> {
    let trash = match query.strategy.as_deref().map(str::trim) {
        None | Some("") | Some("unsorted") => false,
        Some("trash") => true,
        Some(other) => {
            return Err(ApiError(Error::InvalidArgument(format!(
                "estrategia desconocida: «{other}» (unsorted o trash)"
            ))));
        }
    };
    let report =
        crate::blocking(state, move |service| service.delete_collection(&id, trash)).await?;
    Ok(Json(DeleteCollectionResponse {
        removed: report.removed,
        moved_to_unsorted: report.moved_to_unsorted,
        moved_to_trash: report.trashed,
    }))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CollectionBookmarksQuery {
    include_children: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CollectionBookmarksResponse {
    collection: serde_json::Value,
    children: Vec<CollectionResponse>,
    items: Vec<BookmarkSummary>,
    count: usize,
    total: usize,
    offset: usize,
    limit: usize,
}

async fn collection_bookmarks(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Query(query): Query<CollectionBookmarksQuery>,
) -> std::result::Result<Json<CollectionBookmarksResponse>, ApiError> {
    let include_children = query.include_children.unwrap_or(false);
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let service = state.lock();

    let tree = service.collections();
    let counts: HashMap<String, CollectionCount> = service
        .collection_counts()
        .into_iter()
        .map(|count| (count.id.clone(), count))
        .collect();

    let (collection, children) = match id.as_str() {
        UNSORTED_ID => (
            serde_json::json!({
                "id": UNSORTED_ID,
                "title": "Sin clasificar",
                "path": "Sin clasificar",
                "parentId": null,
                "count": service.library().list().iter().filter(|a| a.is_unsorted()).count(),
            }),
            Vec::new(),
        ),
        TRASH_ID => (
            serde_json::json!({
                "id": TRASH_ID,
                "title": "Papelera",
                "path": "Papelera",
                "parentId": null,
                "count": service.library().list().iter().filter(|a| a.is_trashed()).count(),
            }),
            Vec::new(),
        ),
        _ => {
            let collection = tree
                .get(&id)
                .ok_or_else(|| ApiError(Error::CollectionNotFound { id: id.clone() }))?;
            (
                serde_json::to_value(collection_response(collection, &counts, tree))
                    .unwrap_or(serde_json::Value::Null),
                tree.children(Some(&id))
                    .into_iter()
                    .map(|child| collection_response(child, &counts, tree))
                    .collect(),
            )
        }
    };

    let articles = match id.as_str() {
        TRASH_ID => service
            .library()
            .list()
            .into_iter()
            .filter(Article::is_trashed)
            .collect(),
        UNSORTED_ID => service.collection_bookmarks(None, false),
        _ => service.collection_bookmarks(Some(&id), include_children),
    };
    let total = articles.len();
    let items = articles
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|article| BookmarkSummary::from_article(&article))
        .collect();
    Ok(Json(CollectionBookmarksResponse {
        collection,
        children,
        items,
        count: total,
        total,
        offset,
        limit,
    }))
}

// ---------------------------------------------------------------------------
// Bookmarks
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BookmarkSummary {
    id: String,
    title: String,
    url: String,
    domain: String,
    description: String,
    excerpt: Option<String>,
    notes: String,
    status: &'static str,
    #[serde(rename = "type")]
    kind: ArticleKind,
    tags: Vec<String>,
    favorite: bool,
    collection_id: Option<String>,
    folder: Option<String>,
    cover: Option<String>,
    favicon: Option<String>,
    highlight_count: usize,
    trashed: bool,
    trashed_at: Option<String>,
    broken: bool,
    saved_at: String,
    updated_at: String,
    word_count: u32,
    reading_minutes: u32,
}

impl BookmarkSummary {
    fn from_article(article: &Article) -> Self {
        Self {
            id: article.id.clone(),
            title: article.display_title().to_string(),
            url: article.url.clone(),
            domain: article.domain(),
            description: article.description.clone(),
            excerpt: article.excerpt.clone(),
            notes: article.notes.clone(),
            status: article.status.as_str(),
            kind: article.kind,
            tags: article.tags.clone(),
            favorite: article.favorite,
            collection_id: article.collection_id.clone(),
            folder: article.folder.clone(),
            cover: article.cover.clone(),
            favicon: article.favicon.clone(),
            highlight_count: article.highlight_count(),
            trashed: article.is_trashed(),
            trashed_at: article.trashed_at.clone(),
            broken: article.broken,
            saved_at: article.saved_at.clone(),
            updated_at: article.updated_at.clone(),
            word_count: article.word_count.unwrap_or(0),
            reading_minutes: article.reading_minutes.unwrap_or(0),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CreateBookmarkBody {
    url: String,
    title: Option<String>,
    html: Option<String>,
    selection: Option<String>,
    tags: Vec<String>,
    notes: String,
    favorite: bool,
    /// `Some(None)` explicitly asks for Unsorted; `None` keeps the default.
    #[serde(default, deserialize_with = "double_option")]
    collection_id: Option<Option<CollectionIdValue>>,
    description: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SaveBookmarkResponse {
    id: String,
    title: String,
    url: String,
    status: &'static str,
    #[serde(rename = "type")]
    kind: ArticleKind,
    tags: Vec<String>,
    collection_id: Option<String>,
    description: String,
    favorite: bool,
    highlights: usize,
    word_count: u32,
    reading_minutes: u32,
    saved_at: String,
    already_existed: bool,
    extraction_failed: bool,
    message: String,
}

fn parse_kind(value: Option<&str>) -> std::result::Result<Option<ArticleKind>, ApiError> {
    match value {
        Some(value) if !value.trim().is_empty() => {
            ArticleKind::parse(value).map(Some).ok_or_else(|| {
                ApiError(Error::InvalidArgument(format!(
                    "tipo desconocido: «{value}» (link, article, image, video, document o audio)"
                )))
            })
        }
        _ => Ok(None),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum CollectionIdValue {
    String(String),
    Integer(i64),
}

impl CollectionIdValue {
    fn into_id(self) -> String {
        match self {
            CollectionIdValue::String(value) => value,
            CollectionIdValue::Integer(value) => value.to_string(),
        }
    }
}

/// Raindrop uses `-1` for Unsorted; the store represents it as `null`.
fn normalize_collection_target(target: Option<String>) -> Option<String> {
    match target {
        Some(id) if id.trim().is_empty() || id == UNSORTED_ID => None,
        other => other,
    }
}

async fn create_bookmark(
    State(state): State<ApiState>,
    Json(body): Json<CreateBookmarkBody>,
) -> std::result::Result<(StatusCode, Json<SaveBookmarkResponse>), ApiError> {
    let kind = parse_kind(body.kind.as_deref())?;
    let description = body.description.clone();
    if description
        .as_deref()
        .is_some_and(|text| text.chars().count() > 10_000)
    {
        return Err(ApiError(Error::InvalidArgument(
            "la descripción supera los 10 000 caracteres".into(),
        )));
    }
    let collection_id = body
        .collection_id
        .clone()
        .map(|target: Option<CollectionIdValue>| target.map(CollectionIdValue::into_id))
        .map(normalize_collection_target);
    let target_collection = collection_id.clone().flatten();
    let has_v2 = description.is_some() || collection_id.is_some() || kind.is_some();
    let request = SaveRequest {
        url: body.url,
        title: body.title,
        html: body.html,
        selection: body.selection,
        tags: body.tags,
        notes: body.notes,
        description: None,
        collection_id: None,
        kind: None,
        favorite: body.favorite,
    };
    let outcome = crate::blocking(state, move |service| {
        // Validate the destination before writing anything: a bad collection id
        // must not leave a half-saved bookmark.
        if let Some(collection) = target_collection.as_deref()
            && collection != UNSORTED_ID
            && !service.collections().contains(collection)
        {
            return Err(Error::CollectionNotFound {
                id: collection.to_string(),
            });
        }
        let mut outcome = service.save(request)?;
        if has_v2 {
            outcome.article = service.update(
                &outcome.article.id,
                ArticlePatch {
                    description,
                    collection_id,
                    kind,
                    ..ArticlePatch::default()
                },
            )?;
        }
        Ok(outcome)
    })
    .await?;

    let extraction_failed = outcome.extraction_error.is_some();
    let message = if extraction_failed {
        format!(
            "Guardado el enlace, pero no se pudo extraer el contenido: {}",
            outcome.extraction_error.unwrap_or_default()
        )
    } else if outcome.already_existed {
        "Ese marcador ya estaba guardado; se ha actualizado".to_string()
    } else {
        "Marcador guardado".to_string()
    };
    let article = outcome.article;
    let response = SaveBookmarkResponse {
        id: article.id.clone(),
        title: article.display_title().to_string(),
        url: article.url.clone(),
        status: article.status.as_str(),
        kind: article.kind,
        tags: article.tags.clone(),
        collection_id: article.collection_id.clone(),
        description: article.description.clone(),
        favorite: article.favorite,
        highlights: article.highlight_count(),
        word_count: article.word_count.unwrap_or(0),
        reading_minutes: article.reading_minutes.unwrap_or(0),
        saved_at: article.saved_at.clone(),
        already_existed: outcome.already_existed,
        extraction_failed,
        message,
    };
    Ok((StatusCode::CREATED, Json(response)))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct BookmarkListQuery {
    q: Option<String>,
    collection_id: Option<String>,
    tag: Option<String>,
    domain: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    status: Option<String>,
    favorite: Option<bool>,
    trash: Option<bool>,
    include_archived: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BookmarkListResponse {
    items: Vec<SearchHit>,
    count: usize,
    total: usize,
    offset: usize,
    limit: usize,
    query: String,
}

fn bookmark_query(body: &BookmarkListQuery) -> std::result::Result<SearchQuery, ApiError> {
    let mut query = match body.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        Some(input) => pocket_core::search::parse(input)?,
        None => SearchQuery::all(),
    };
    if let Some(collection) = body.collection_id.as_deref() {
        match collection {
            UNSORTED_ID => {
                query.collection = None;
                query.unfiled = true;
            }
            TRASH_ID => {
                query.trash = Some(true);
            }
            id => query.collection = Some(id.to_string()),
        }
    }
    if let Some(tag) = &body.tag {
        query.tags.push(tag.clone());
    }
    if let Some(domain) = &body.domain {
        query.domain = Some(domain.clone());
    }
    if let Some(kind) = body.kind.as_deref() {
        query.kind = parse_kind(Some(kind))?;
    }
    if let Some(status) = body.status.as_deref() {
        query.status = Some(Status::parse(status).ok_or_else(|| {
            ApiError(Error::InvalidArgument(format!(
                "estado desconocido: {status} (unread, read o archived)"
            )))
        })?);
    }
    if let Some(favorite) = body.favorite {
        query.favorite = Some(favorite);
    }
    if let Some(trash) = body.trash {
        query.trash = Some(trash);
    }
    query.hide_archived = !body.include_archived.unwrap_or(false);
    // The index truncates; fetch everything and paginate here so `total` is real.
    query.limit = usize::MAX;
    Ok(query)
}

fn paginate(mut hits: Vec<SearchHit>, offset: usize, limit: usize) -> (Vec<SearchHit>, usize) {
    let total = hits.len();
    if offset >= total {
        return (Vec::new(), total);
    }
    hits.drain(..offset);
    hits.truncate(limit);
    (hits, total)
}

async fn list_bookmarks(
    State(state): State<ApiState>,
    Query(body): Query<BookmarkListQuery>,
) -> std::result::Result<Json<BookmarkListResponse>, ApiError> {
    let offset = body.offset.unwrap_or(0);
    let limit = body.limit.unwrap_or(100).clamp(1, 500);
    let query_text = body.q.clone().unwrap_or_default();
    let query = bookmark_query(&body)?;
    let service = state.lock();
    let (items, total) = paginate(service.search(&query), offset, limit);
    let count = items.len();
    Ok(Json(BookmarkListResponse {
        items,
        count,
        total,
        offset,
        limit,
        query: query_text,
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BookmarkDetailResponse {
    #[serde(flatten)]
    article: Article,
    content: String,
    preview: String,
}

async fn get_bookmark(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> std::result::Result<Json<BookmarkDetailResponse>, ApiError> {
    let service = state.lock();
    let stored = service.get(&id)?;
    let preview = pocket_core::library::preview(&stored.content, 400);
    Ok(Json(BookmarkDetailResponse {
        article: stored.meta,
        content: stored.content,
        preview,
    }))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PatchBookmarkBody {
    title: Option<String>,
    status: Option<String>,
    favorite: Option<bool>,
    tags: Option<Vec<String>>,
    notes: Option<String>,
    description: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    collection_id: Option<Option<CollectionIdValue>>,
    #[serde(rename = "type")]
    kind: Option<String>,
    trashed: Option<bool>,
    sync_excluded: Option<bool>,
}

async fn patch_bookmark(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<PatchBookmarkBody>,
) -> std::result::Result<Json<Article>, ApiError> {
    let status = match body
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(value) => Some(Status::parse(value).ok_or_else(|| {
            ApiError(Error::InvalidArgument(format!(
                "estado desconocido: {value} (unread, read o archived)"
            )))
        })?),
        None => None,
    };
    let kind = parse_kind(body.kind.as_deref())?;
    let collection_id = body
        .collection_id
        .map(|target: Option<CollectionIdValue>| target.map(CollectionIdValue::into_id))
        .map(normalize_collection_target);
    let patch = ArticlePatch {
        title: body.title,
        status,
        favorite: body.favorite,
        tags: body.tags,
        notes: body.notes,
        description: body.description,
        kind,
        sync_excluded: body.sync_excluded,
        collection_id,
        folder: None,
    };
    let trashed = body.trashed;
    let article = crate::blocking(state, move |service| {
        let mut article = service.update(&id, patch)?;
        match trashed {
            Some(true) => article = service.trash(&id)?,
            Some(false) => article = service.restore(&id)?,
            None => {}
        }
        Ok(article)
    })
    .await?;
    Ok(Json(article))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct DeleteBookmarkQuery {
    permanent: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DeleteBookmarkResponse {
    id: String,
    trashed: bool,
    deleted: bool,
}

async fn delete_bookmark(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Query(query): Query<DeleteBookmarkQuery>,
) -> std::result::Result<Json<DeleteBookmarkResponse>, ApiError> {
    let permanent = query.permanent.unwrap_or(false);
    let response = crate::blocking(state, move |service| {
        if permanent {
            service.delete(&id)?;
            Ok(DeleteBookmarkResponse {
                id,
                trashed: false,
                deleted: true,
            })
        } else {
            service.trash(&id)?;
            Ok(DeleteBookmarkResponse {
                id,
                trashed: true,
                deleted: false,
            })
        }
    })
    .await?;
    Ok(Json(response))
}

// ---------------------------------------------------------------------------
// Highlights
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CreateHighlightBody {
    text: String,
    note: String,
    color: Option<String>,
    position: Option<HighlightPosition>,
}

async fn create_highlight(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<CreateHighlightBody>,
) -> std::result::Result<(StatusCode, Json<Highlight>), ApiError> {
    let color = body
        .color
        .as_deref()
        .map(HighlightColor::parse)
        .unwrap_or_default();
    let mut highlight = Highlight::new(body.text.trim(), body.note.trim(), color);
    highlight.position = body.position;
    let created = highlight.clone();
    let highlight = crate::blocking(state, move |service| {
        service.add_highlight(&id, highlight)?;
        Ok(created)
    })
    .await?;
    Ok((StatusCode::CREATED, Json(highlight)))
}

async fn list_bookmark_highlights(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> std::result::Result<Json<Vec<Highlight>>, ApiError> {
    let service = state.lock();
    let article = service.library().load_meta(&id)?;
    Ok(Json(article.highlights))
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct HighlightListQuery {
    q: Option<String>,
    article_id: Option<String>,
    collection_id: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct HighlightListResponse {
    items: Vec<HighlightEntry>,
    count: usize,
    total: usize,
    offset: usize,
    limit: usize,
}

async fn list_highlights(
    State(state): State<ApiState>,
    Query(query): Query<HighlightListQuery>,
) -> Json<HighlightListResponse> {
    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let service = state.lock();
    let mut rows = service.highlights();
    if let Some(needle) = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        let needle = needle.to_lowercase();
        rows.retain(|entry| entry.search_text().to_lowercase().contains(&needle));
    }
    if let Some(article_id) = query.article_id.as_deref() {
        rows.retain(|entry| entry.article_id == article_id);
    }
    if let Some(collection) = query.collection_id.as_deref() {
        if collection == UNSORTED_ID {
            rows.retain(|entry| entry.collection_id.is_none());
        } else {
            let ids = service.collections().subtree_ids(collection);
            rows.retain(|entry| {
                entry
                    .collection_id
                    .as_deref()
                    .is_some_and(|id| ids.iter().any(|wanted| wanted == id))
            });
        }
    }
    let total = rows.len();
    let items: Vec<HighlightEntry> = rows.into_iter().skip(offset).take(limit).collect();
    Json(HighlightListResponse {
        count: items.len(),
        items,
        total,
        offset,
        limit,
    })
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PatchHighlightBody {
    text: Option<String>,
    note: Option<String>,
    color: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    position: Option<Option<HighlightPosition>>,
}

async fn update_highlight(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(body): Json<PatchHighlightBody>,
) -> std::result::Result<Json<Highlight>, ApiError> {
    let patch = HighlightPatch {
        text: body.text,
        note: body.note,
        color: body.color.as_deref().map(HighlightColor::parse),
        position: body.position,
    };
    let highlight = crate::blocking(state, move |service| {
        let article_id = find_highlight_article(service, &id)?;
        let article = service.update_highlight(&article_id, &id, patch)?;
        article
            .highlights
            .into_iter()
            .find(|highlight| highlight.id == id)
            .ok_or_else(|| Error::HighlightNotFound { id: id.clone() })
    })
    .await?;
    Ok(Json(highlight))
}

async fn delete_highlight(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> std::result::Result<StatusCode, ApiError> {
    crate::blocking(state, move |service| {
        let article_id = find_highlight_article(service, &id)?;
        service.delete_highlight(&article_id, &id)
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Trash
// ---------------------------------------------------------------------------

async fn list_trash(
    State(state): State<ApiState>,
) -> std::result::Result<Json<Vec<BookmarkSummary>>, ApiError> {
    let service = state.lock();
    let items = service
        .library()
        .list()
        .into_iter()
        .filter(Article::is_trashed)
        .map(|article| BookmarkSummary::from_article(&article))
        .collect();
    Ok(Json(items))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EmptyTrashResponse {
    removed: usize,
}

async fn empty_trash(
    State(state): State<ApiState>,
) -> std::result::Result<Json<EmptyTrashResponse>, ApiError> {
    let removed = crate::blocking(state, |service| service.empty_trash()).await?;
    Ok(Json(EmptyTrashResponse { removed }))
}

async fn restore_bookmark(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> std::result::Result<Json<Article>, ApiError> {
    let article = crate::blocking(state, move |service| service.restore(&id)).await?;
    Ok(Json(article))
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct SearchBody {
    q: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
    include_archived: Option<bool>,
}

async fn search(
    State(state): State<ApiState>,
    Query(body): Query<SearchBody>,
) -> std::result::Result<Json<BookmarkListResponse>, ApiError> {
    let offset = body.offset.unwrap_or(0);
    let limit = body.limit.unwrap_or(100).clamp(1, 500);
    let input = body.q.unwrap_or_default();
    let mut query = if input.trim().is_empty() {
        SearchQuery::all()
    } else {
        pocket_core::search::parse(&input)?
    };
    query.hide_archived = !body.include_archived.unwrap_or(false);
    query.limit = usize::MAX;
    let service = state.lock();
    let (items, total) = paginate(service.search(&query), offset, limit);
    let count = items.len();
    Ok(Json(BookmarkListResponse {
        items,
        count,
        total,
        offset,
        limit,
        query: input,
    }))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Deserialize a field where `null` is meaningful: absent leaves `None`,
/// `null` becomes `Some(None)` and a value becomes `Some(Some(value))`.
fn double_option<'de, D, T>(deserializer: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Locate the bookmark that owns a highlight id.
fn find_highlight_article(
    service: &Service,
    highlight_id: &str,
) -> std::result::Result<String, Error> {
    service
        .library()
        .list()
        .into_iter()
        .find(|article| {
            article
                .highlights
                .iter()
                .any(|highlight| highlight.id == highlight_id)
        })
        .map(|article| article.id)
        .ok_or_else(|| Error::HighlightNotFound {
            id: highlight_id.to_string(),
        })
}
