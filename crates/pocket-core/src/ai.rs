//! Optional AI assistant for organising bookmarks.
//!
//! Open Pocket does not ship a model: the user brings their own key. The default
//! preset is **OpenCode Go** (`https://opencode.ai/inference/go/v1`), which speaks
//! the OpenAI Chat Completions protocol and exposes its catalogue at
//! `/models`. Any OpenAI-compatible endpoint works through the "custom" preset.
//!
//! The assistant never writes to the library directly: it returns a *plan* that
//! the user reviews and applies. Duplicates are reported, never deleted.

use std::time::Duration;

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::library::Library;
use crate::model::Article;
use crate::service::url_key;
use crate::text;

/// Which endpoint flavour to talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AiProvider {
    /// OpenCode Go: preset base URL and headers.
    #[default]
    OpenCodeGo,
    /// Any server implementing OpenAI's `/chat/completions` and `/models`.
    OpenAiCompatible,
}

impl AiProvider {
    /// Label shown in the settings screen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            AiProvider::OpenCodeGo => "OpenCode Go",
            AiProvider::OpenAiCompatible => "OpenAI compatible",
        }
    }

    /// Base URL used when the user has not typed one.
    #[must_use]
    pub fn default_base_url(self) -> &'static str {
        match self {
            AiProvider::OpenCodeGo => "https://opencode.ai/inference/go/v1",
            AiProvider::OpenAiCompatible => "",
        }
    }
}

/// AI configuration, stored in the app config (never in the library).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    /// Master switch; nothing is sent unless this is on and there is a key.
    pub enabled: bool,
    pub provider: AiProvider,
    /// Base URL of the API (without a trailing slash).
    pub base_url: String,
    /// Bearer token. Kept in the configuration file, not in the library.
    pub api_key: String,
    /// Model id used for organising.
    pub model: String,
    /// How many bookmarks to send in one request.
    pub max_items: usize,
    /// Sampling temperature (kept low: we want JSON, not prose).
    pub temperature: f32,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: AiProvider::OpenCodeGo,
            base_url: AiProvider::OpenCodeGo.default_base_url().to_string(),
            api_key: String::new(),
            model: String::new(),
            max_items: 40,
            temperature: 0.1,
        }
    }
}

impl AiSettings {
    /// Validate and clamp the values before using them.
    pub fn normalize(&mut self) {
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        if self.base_url.is_empty() {
            self.base_url = self.provider.default_base_url().to_string();
        }
        self.max_items = self.max_items.clamp(5, 200);
        self.temperature = self.temperature.clamp(0.0, 1.0);
        self.model = self.model.trim().to_string();
        self.api_key = self.api_key.trim().to_string();
    }

    /// Whether the assistant can be used right now.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.enabled
            && !self.api_key.is_empty()
            && !self.model.is_empty()
            && !self.base_url.is_empty()
    }
}

/// One model offered by the API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModel {
    pub id: String,
    pub name: String,
}

/// The part of a bookmark the model is allowed to see.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AiBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub domain: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl AiBookmark {
    fn from_article(article: &Article) -> Self {
        Self {
            id: article.id.clone(),
            title: article.display_title().to_string(),
            url: article.url.clone(),
            domain: article.domain(),
            folder: article.folder.clone(),
            tags: article.tags.clone(),
        }
    }
}

/// A folder and/or tag assignment proposed for one bookmark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiChange {
    pub id: String,
    pub folder: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// Bookmarks the model thinks are the same page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiDuplicateGroup {
    pub ids: Vec<String>,
    pub reason: String,
}

/// Reviewable proposal returned by the assistant.
#[derive(Debug, Clone, Default)]
pub struct AiPlan {
    pub summary: String,
    pub changes: Vec<AiChange>,
    pub duplicates: Vec<AiDuplicateGroup>,
    /// Raw JSON, kept for debugging when parsing is partial.
    pub raw: String,
}

impl AiPlan {
    /// Nothing to apply.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.duplicates.is_empty()
    }
}

/// Result of applying a plan.
#[derive(Debug, Clone, Default)]
pub struct AiApplyReport {
    pub updated: usize,
    pub folders: usize,
    pub tags: usize,
    pub skipped: usize,
}

/// Blocking client for an OpenAI-compatible endpoint.
pub struct AiClient {
    settings: AiSettings,
    http: reqwest::blocking::Client,
    session: String,
}

impl AiClient {
    /// Build the client honouring the configured timeout.
    pub fn new(settings: AiSettings) -> Result<Self> {
        let mut settings = settings;
        settings.normalize();
        if settings.base_url.is_empty() {
            return Err(Error::Config(
                "falta la dirección del servicio de IA".to_string(),
            ));
        }
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(120))
            .connect_timeout(Duration::from_secs(15))
            .user_agent(format!("open-pocket/{}", crate::VERSION))
            .build()
            .map_err(|err| Error::Network(err.to_string()))?;
        Ok(Self {
            settings,
            http,
            session: new_session_id(),
        })
    }

    /// Settings in use (already normalised).
    #[must_use]
    pub fn settings(&self) -> &AiSettings {
        &self.settings
    }

    /// `GET /models`: the catalogue, filtered to chat models when the API says.
    pub fn list_models(&self) -> Result<Vec<AiModel>> {
        let url = format!("{}/models", self.settings.base_url);
        let response = self
            .http
            .get(&url)
            .headers(self.headers(false)?)
            .send()
            .map_err(|err| Error::Network(friendly_network(err)))?;
        let status = response.status();
        let body = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(ai_http_error(status.as_u16(), &body, &url));
        }
        parse_models(&body)
    }

    /// Ask the model to organise the given bookmarks.
    pub fn organize(&self, bookmarks: &[AiBookmark]) -> Result<AiPlan> {
        if bookmarks.is_empty() {
            return Ok(AiPlan::default());
        }
        let system = "Eres un asistente que organiza una biblioteca de marcadores. \
            Devuelves SOLO un objeto JSON válido, sin texto adicional, sin Markdown. \
            Cada carpeta es una ruta con '/' y como máximo 3 niveles. Las etiquetas son \
            minúsculas, sin '#', máximo 3 por marcador. No inventes ids.";
        let user = build_prompt(bookmarks);
        let body = json!({
            "model": self.settings.model,
            "temperature": self.settings.temperature,
            "max_tokens": 3000,
            "response_format": { "type": "json_object" },
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ]
        });

        let mut content = self.chat(body.clone())?;
        if content.trim().is_empty() {
            // Some providers reject `response_format`; retry without it.
            let mut plain = body;
            if let Some(map) = plain.as_object_mut() {
                map.remove("response_format");
            }
            content = self.chat(plain)?;
        }
        parse_plan(&content, bookmarks)
    }

    /// Small round-trip used by the "Probar conexión" button.
    pub fn ping(&self) -> Result<String> {
        let body = json!({
            "model": self.settings.model,
            "temperature": 0.0,
            "max_tokens": 24,
            "messages": [
                { "role": "user", "content": "Responde solo con la palabra: listo" }
            ]
        });
        self.chat(body)
    }

    fn chat(&self, body: Value) -> Result<String> {
        let url = format!("{}/chat/completions", self.settings.base_url);
        let response = self
            .http
            .post(&url)
            .headers(self.headers(true)?)
            .json(&body)
            .send()
            .map_err(|err| Error::Network(friendly_network(err)))?;
        let status = response.status();
        let text = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(ai_http_error(status.as_u16(), &text, &url));
        }
        let parsed: Value = serde_json::from_str(&text).map_err(|err| {
            Error::InvalidArgument(format!("respuesta inesperada del servicio de IA: {err}"))
        })?;
        parsed
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| Error::InvalidArgument("la respuesta no trae contenido".into()))
    }

    fn headers(&self, json_body: bool) -> Result<reqwest::header::HeaderMap> {
        use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
        let mut headers = HeaderMap::new();
        if !self.settings.api_key.is_empty() {
            let value = HeaderValue::from_str(&format!("Bearer {}", self.settings.api_key))
                .map_err(|_| {
                    Error::Config("la clave de IA contiene caracteres inválidos".into())
                })?;
            headers.insert(AUTHORIZATION, value);
        }
        if json_body {
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        }
        if let Ok(value) = HeaderValue::from_str(&self.session) {
            headers.insert("x-opencode-session", value);
        }
        Ok(headers)
    }
}

fn build_prompt(bookmarks: &[AiBookmark]) -> String {
    let payload = serde_json::to_string_pretty(bookmarks).unwrap_or_default();
    format!(
        "Estos son marcadores de una biblioteca personal (JSON).\n\
         Agrupa los que tengan sentido en carpetas estables y útiles (por ejemplo \
         \"Desarrollo/Rust\", \"Diseño/Referencias\", \"Trabajo/Clientes\") y añade etiquetas \
         cortas cuando aporten valor. Marca como duplicados solo enlaces que apunten a la \
         misma página o al mismo contenido con otra URL.\n\n\
         Devuelve exactamente este JSON:\n\
         {{\"summary\":\"una frase\",\"changes\":[{{\"id\":\"<id>\",\"folder\":\"Carpeta/Sub\",\
         \"tags\":[\"rust\"]}}],\"duplicates\":[{{\"ids\":[\"<id>\",\"<id>\"],\"reason\":\"...\"}}]}}\n\n\
         Marcadores:\n{payload}"
    )
}

fn parse_models(body: &str) -> Result<Vec<AiModel>> {
    let value: Value = serde_json::from_str(body)
        .map_err(|err| Error::InvalidArgument(format!("lista de modelos inválida: {err}")))?;
    let items = value
        .get("data")
        .or_else(|| value.get("models"))
        .and_then(Value::as_array)
        .ok_or_else(|| {
            Error::InvalidArgument("la respuesta no trae una lista de modelos".into())
        })?;

    let mut models: Vec<AiModel> = Vec::new();
    for item in items {
        let id = item
            .get("id")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let kind = item.get("type").and_then(Value::as_str).unwrap_or("chat");
        if kind != "chat" && kind != "text" {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_string();
        models.push(AiModel { id, name });
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

/// Parse the model answer. Tolerates code fences and surrounding prose.
fn parse_plan(content: &str, bookmarks: &[AiBookmark]) -> Result<AiPlan> {
    let raw = extract_json(content).ok_or_else(|| {
        Error::InvalidArgument("el modelo no devolvió un objeto JSON reconocible".into())
    })?;
    let value: Value = serde_json::from_str(&raw)
        .map_err(|err| Error::InvalidArgument(format!("JSON del modelo inválido: {err}")))?;

    let known: std::collections::HashSet<&str> = bookmarks
        .iter()
        .map(|bookmark| bookmark.id.as_str())
        .collect();
    let mut changes = Vec::new();
    for change in value
        .get("changes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = change.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !known.contains(id) {
            continue;
        }
        let folder = change
            .get("folder")
            .and_then(Value::as_str)
            .and_then(text::normalize_folder);
        let tags = change.get("tags").and_then(Value::as_array).map(|tags| {
            text::normalize_tags(
                tags.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>(),
            )
        });
        if folder.is_none() && tags.as_ref().is_none_or(Vec::is_empty) {
            continue;
        }
        changes.push(AiChange {
            id: id.to_string(),
            folder,
            tags,
        });
    }

    let mut duplicates = Vec::new();
    for group in value
        .get("duplicates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let ids: Vec<String> = group
            .get("ids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|id| known.contains(id))
            .map(str::to_string)
            .collect();
        if ids.len() < 2 {
            continue;
        }
        duplicates.push(AiDuplicateGroup {
            ids,
            reason: group
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("posible duplicado")
                .to_string(),
        });
    }

    Ok(AiPlan {
        summary: value
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        changes,
        duplicates,
        raw,
    })
}

fn extract_json(content: &str) -> Option<String> {
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    (end > start).then(|| content[start..=end].to_string())
}

/// Apply a reviewed plan to the library.
pub fn apply_plan(library: &Library, plan: &AiPlan) -> Result<AiApplyReport> {
    let mut report = AiApplyReport::default();
    let mut tree = crate::collections::CollectionTree::load(library).unwrap_or_default();
    for change in &plan.changes {
        let Ok(mut article) = library.load_meta(&change.id) else {
            report.skipped += 1;
            continue;
        };
        let mut touched = false;
        if let Some(folder) = &change.folder
            && let Ok(collection) = tree.ensure_path(folder)
            && article.collection_id.as_deref() != Some(collection.id.as_str())
        {
            article.set_collection(Some(collection.id));
            report.folders += 1;
            touched = true;
        }
        if let Some(tags) = &change.tags
            && !tags.is_empty()
        {
            let before = article.tags.clone();
            article.set_tags(
                before
                    .iter()
                    .cloned()
                    .chain(tags.iter().cloned())
                    .collect::<Vec<_>>(),
            );
            if article.tags != before {
                report.tags += 1;
                touched = true;
            }
        }
        if touched {
            library.save_metadata(&mut article)?;
            report.updated += 1;
        }
    }
    if report.folders > 0 {
        tree.save(library)?;
    }
    Ok(report)
}

/// Groups of bookmarks that look like the same page or the same site.
#[derive(Debug, Clone, Default)]
pub struct DuplicateReport {
    /// Same page saved with different URLs (or twice with the same one).
    pub same_url: Vec<DuplicateGroup>,
    /// Domains with more than one bookmark.
    pub same_domain: Vec<DomainGroup>,
    /// Bookmarks without any folder, useful before organising.
    pub without_folder: usize,
    /// Bookmarks without tags.
    pub without_tags: usize,
}

/// Several bookmarks pointing at the same page.
#[derive(Debug, Clone)]
pub struct DuplicateGroup {
    /// Normalised URL used to group them.
    pub key: String,
    pub articles: Vec<Article>,
}

/// Every bookmark of one domain.
#[derive(Debug, Clone)]
pub struct DomainGroup {
    pub domain: String,
    pub articles: Vec<Article>,
}

/// Build the report from a library (bounded: at most `max_groups` domains).
#[must_use]
pub fn duplicate_report(library: &Library, max_groups: usize) -> DuplicateReport {
    let articles = library.list();
    let mut by_url: std::collections::BTreeMap<String, Vec<Article>> =
        std::collections::BTreeMap::new();
    let mut by_domain: std::collections::BTreeMap<String, Vec<Article>> =
        std::collections::BTreeMap::new();
    let mut report = DuplicateReport::default();

    for article in articles {
        if article.collection_id.is_none() && article.folder.is_none() {
            report.without_folder += 1;
        }
        if article.tags.is_empty() {
            report.without_tags += 1;
        }
        if let Some(key) = url_key(&article.url) {
            by_url.entry(key).or_default().push(article.clone());
        }
        let domain = article.domain();
        if !domain.is_empty() {
            by_domain.entry(domain).or_default().push(article);
        }
    }

    report.same_url = by_url
        .into_iter()
        .filter(|(_, group)| group.len() > 1)
        .map(|(key, articles)| DuplicateGroup { key, articles })
        .collect();

    let mut domains: Vec<DomainGroup> = by_domain
        .into_iter()
        .filter(|(_, group)| group.len() > 1)
        .map(|(domain, articles)| DomainGroup { domain, articles })
        .collect();
    domains.sort_by(|a, b| b.articles.len().cmp(&a.articles.len()));
    domains.truncate(max_groups);
    report.same_domain = domains;
    report
}

fn friendly_network(err: reqwest::Error) -> String {
    if err.is_timeout() {
        "el servicio de IA tardó demasiado en responder".to_string()
    } else if err.is_connect() {
        "no se pudo conectar con el servicio de IA".to_string()
    } else {
        format!("error de red con el servicio de IA: {err}")
    }
}

fn ai_http_error(status: u16, body: &str, url: &str) -> Error {
    let detail = error_message(body);
    match status {
        401 => Error::Config("la clave de IA no es válida o ha caducado (HTTP 401)".to_string()),
        403 => Error::Config(format!(
            "la clave de IA no tiene permiso para esta operación (HTTP 403). {detail}"
        )),
        404 => Error::Config(format!(
            "la ruta no existe en el servicio de IA ({url}). Revisa la dirección base."
        )),
        429 => Error::Network("el servicio de IA ha limitado las peticiones (HTTP 429)".into()),
        _ => Error::Network(format!(
            "el servicio de IA respondió HTTP {status}: {}",
            truncate(&detail, 300)
        )),
    }
}

fn error_message(body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .pointer("/error/message")
                .or_else(|| value.get("message"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| body.to_string())
}

fn truncate(value: &str, max: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max).collect();
    out.push('…');
    out
}

fn new_session_id() -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default()
        .hash(&mut hasher);
    std::process::id().hash(&mut hasher);
    format!("open-pocket-{:016x}", hasher.finish())
}

/// Small helper used by the CLI to print the plan.
#[derive(Debug, Clone)]
pub struct AiRequest {
    pub bookmarks: Vec<AiBookmark>,
}

impl AiRequest {
    /// Select the bookmarks to send, newest first, up to `limit`.
    #[must_use]
    pub fn from_library(library: &Library, limit: usize, only_unorganised: bool) -> Self {
        let mut articles = library.list();
        if only_unorganised {
            articles.retain(|article| article.collection_id.is_none() && article.folder.is_none());
        }
        articles.truncate(limit);
        let tree = crate::collections::CollectionTree::load(library).unwrap_or_default();
        Self {
            bookmarks: articles
                .iter()
                .map(|article| {
                    let mut bookmark = AiBookmark::from_article(article);
                    if bookmark.folder.is_none()
                        && let Some(path) = article
                            .collection_id
                            .as_deref()
                            .and_then(|id| tree.path(id).ok())
                    {
                        bookmark.folder = Some(path);
                    }
                    bookmark
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn bookmark(id: &str, url: &str) -> AiBookmark {
        AiBookmark {
            id: id.to_string(),
            title: format!("Título {id}"),
            url: url.to_string(),
            domain: Article::new(url, "x").domain(),
            folder: None,
            tags: Vec::new(),
        }
    }

    #[test]
    fn parses_openai_model_list() {
        let body = r#"{"object":"list","data":[
            {"id":"deepseek-v4-flash","name":"DeepSeek V4 Flash","type":"chat"},
            {"id":"text-embedding-3-small","name":"Embeddings","type":"embedding"},
            {"id":"glm-5","name":"GLM 5"}
        ]}"#;
        let models = parse_models(body).unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "deepseek-v4-flash");
        assert_eq!(models[1].name, "GLM 5");
    }

    #[test]
    fn rejects_malformed_model_lists() {
        assert!(parse_models("{}").is_err());
        assert!(parse_models("nope").is_err());
    }

    #[test]
    fn parses_plan_with_code_fences_and_ignores_unknown_ids() {
        let content = r#"Aquí tienes:
```json
{"summary":"agrupado","changes":[
  {"id":"a","folder":"Desarrollo/Rust","tags":["Rust","rust"]},
  {"id":"desconocido","folder":"X"},
  {"id":"b","folder":"","tags":[]}
],"duplicates":[{"ids":["a","b"],"reason":"misma página"},{"ids":["a"]}]}
```"#;
        let plan = parse_plan(
            content,
            &[
                bookmark("a", "https://x.test/1"),
                bookmark("b", "https://x.test/2"),
            ],
        )
        .unwrap();
        assert_eq!(plan.summary, "agrupado");
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(plan.changes[0].folder.as_deref(), Some("Desarrollo/Rust"));
        assert_eq!(
            plan.changes[0].tags.as_deref(),
            Some(&["rust".to_string()][..])
        );
        assert_eq!(plan.duplicates.len(), 1);
        assert_eq!(plan.duplicates[0].ids, vec!["a", "b"]);
    }

    #[test]
    fn rejects_answers_without_json() {
        let err = parse_plan("no puedo ayudarte", &[bookmark("a", "https://x.test")]).unwrap_err();
        assert_eq!(err.code(), "invalid_argument");
    }

    #[test]
    fn applies_plan_to_the_library() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        let mut a = Article::new("https://example.com/a", "A");
        let mut b = Article::new("https://example.com/b", "B");
        library.save_article(&mut a, "", None).unwrap();
        library.save_article(&mut b, "", None).unwrap();

        let plan = AiPlan {
            summary: String::new(),
            changes: vec![
                AiChange {
                    id: a.id.clone(),
                    folder: Some("Desarrollo/Rust".into()),
                    tags: Some(vec!["rust".into()]),
                },
                AiChange {
                    id: b.id.clone(),
                    folder: None,
                    tags: Some(vec!["lectura".into()]),
                },
                AiChange {
                    id: "missing".into(),
                    folder: Some("X".into()),
                    tags: None,
                },
            ],
            duplicates: Vec::new(),
            raw: String::new(),
        };
        let report = apply_plan(&library, &plan).unwrap();
        assert_eq!(report.updated, 2);
        assert_eq!(report.folders, 1);
        assert_eq!(report.tags, 2);
        assert_eq!(report.skipped, 1);

        let stored = library.load_meta(&a.id).unwrap();
        let tree = crate::collections::CollectionTree::load(&library).unwrap();
        assert_eq!(
            tree.path(stored.collection_id.as_deref().unwrap()).unwrap(),
            "Desarrollo/Rust"
        );
        assert!(stored.folder.is_none());
        assert_eq!(stored.tags, vec!["rust"]);
    }

    #[test]
    fn duplicate_report_groups_urls_and_domains() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        for url in [
            "https://www.example.com/a",
            "https://example.com/a/",
            "https://example.com/otra",
            "https://other.test/x",
        ] {
            let mut article = Article::new(url, "t");
            library.save_article(&mut article, "", None).unwrap();
        }
        let report = duplicate_report(&library, 10);
        assert_eq!(report.same_url.len(), 1);
        assert_eq!(report.same_url[0].articles.len(), 2);
        assert_eq!(report.same_domain.len(), 1);
        assert_eq!(report.same_domain[0].domain, "example.com");
        assert_eq!(report.same_domain[0].articles.len(), 3);
        assert_eq!(report.without_folder, 4);
        assert_eq!(report.without_tags, 4);
    }

    #[test]
    fn readiness_requires_key_model_and_switch() {
        let mut settings = AiSettings::default();
        assert!(!settings.is_ready());
        settings.enabled = true;
        settings.api_key = "k".into();
        settings.model = "m".into();
        assert!(settings.is_ready());
        settings.base_url.clear();
        settings.normalize();
        assert!(settings.base_url.starts_with("https://opencode.ai"));
    }

    #[test]
    fn request_selects_unorganised_bookmarks() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library::create(dir.path().join("lib")).unwrap();
        let mut organised = Article::new("https://a.test/1", "A");
        organised.folder = Some("Dev".into());
        library.save_article(&mut organised, "", None).unwrap();
        let mut loose = Article::new("https://b.test/2", "B");
        library.save_article(&mut loose, "", None).unwrap();

        let request = AiRequest::from_library(&library, 10, true);
        assert_eq!(request.bookmarks.len(), 1);
        assert_eq!(request.bookmarks[0].id, loose.id);
    }

    fn serve_once(
        body: &'static str,
        status: &'static str,
    ) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 16384];
            let _ = stream.read(&mut buffer);
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        });
        (format!("http://{addr}/v1"), handle)
    }

    fn client(base_url: String) -> AiClient {
        AiClient::new(AiSettings {
            enabled: true,
            provider: AiProvider::OpenAiCompatible,
            base_url,
            api_key: "test-key".into(),
            model: "modelo-de-prueba".into(),
            max_items: 10,
            temperature: 0.0,
        })
        .unwrap()
    }

    #[test]
    fn lists_models_against_an_openai_compatible_server() {
        let (base, handle) = serve_once(
            r#"{"object":"list","data":[{"id":"m1","type":"chat"},{"id":"m2","name":"Modelo 2"}]}"#,
            "200 OK",
        );
        let models = client(base).list_models().unwrap();
        handle.join().unwrap();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "m1");
    }

    #[test]
    fn organize_hits_chat_completions_and_parses_the_plan() {
        let plan = r#"{\"summary\":\"agrupado\",\"changes\":[{\"id\":\"a\",\"folder\":\"Dev\"}],\"duplicates\":[]}"#;
        let body = format!(r#"{{"choices":[{{"message":{{"content":"{plan}"}}}}]}}"#);
        // `serve_once` needs a 'static body; leak the small string on purpose in the test.
        let body: &'static str = Box::leak(body.into_boxed_str());
        let (base, handle) = serve_once(body, "200 OK");
        let request = [bookmark("a", "https://example.com/a")];
        let parsed = client(base).organize(&request).unwrap();
        handle.join().unwrap();
        assert_eq!(parsed.changes.len(), 1);
        assert_eq!(parsed.changes[0].folder.as_deref(), Some("Dev"));
    }

    #[test]
    fn unauthorized_responses_map_to_a_config_error() {
        let (base, handle) = serve_once(
            r#"{"error":{"type":"EntitlementError","message":"Go subscription required."}}"#,
            "403 Forbidden",
        );
        let err = client(base).list_models().unwrap_err();
        handle.join().unwrap();
        assert_eq!(err.code(), "config");
        assert!(err.to_string().contains("403"));
    }

    #[test]
    fn session_ids_look_stable_and_unique() {
        let first = new_session_id();
        let second = new_session_id();
        assert!(first.starts_with("open-pocket-"));
        assert_ne!(first, second);
    }
}
