//! Application state, background jobs and the frame loop.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Context, Key};
use pocket_core::ai::{AiApplyReport, AiModel, AiPlan, DuplicateReport};
use pocket_core::config::{AppConfig, Theme as ThemeChoice};
use pocket_core::import_export::{ExportSummary, ImportSummary};
use pocket_core::index::{SearchHit, SearchQuery};
use pocket_core::library::{LibraryStats, StoredArticle, TagCount};
use pocket_core::model::Status;
use pocket_core::service::{ArticlePatch, SaveOutcome, SaveRequest, Service};
use pocket_core::service::{DomainCount, FolderCount};
use pocket_core::sync::{SyncOutcome, SyncStatus};
use pocket_server::{ApiServer, ServerInfo};

use crate::fonts::LoadedFonts;
use crate::theme::{self, Look};
use crate::ui;

/// Which slice of the library is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    Archived,
}

impl Filter {
    /// Every filter, in sidebar order.
    pub const ALL: [Filter; 3] = [Filter::All, Filter::Favorites, Filter::Archived];

    /// Label shown in the sidebar.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "Todos",
            Filter::Favorites => "Favoritos",
            Filter::Archived => "Archivados",
        }
    }

    /// Status restriction implied by the filter.
    #[must_use]
    pub fn status(self) -> Option<Status> {
        match self {
            Filter::Archived => Some(Status::Archived),
            Filter::All | Filter::Favorites => None,
        }
    }

    /// Number of bookmarks for this filter.
    #[must_use]
    pub fn count(self, stats: &LibraryStats) -> usize {
        match self {
            Filter::All => stats.articles.saturating_sub(stats.archived),
            Filter::Favorites => stats.favorites,
            Filter::Archived => stats.archived,
        }
    }
}

/// Sections of the settings modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Library,
    Api,
    Sync,
    Ai,
    Extension,
    Reading,
    Data,
}

impl SettingsTab {
    /// Every tab, in display order.
    pub const ALL: [SettingsTab; 7] = [
        SettingsTab::Library,
        SettingsTab::Api,
        SettingsTab::Sync,
        SettingsTab::Ai,
        SettingsTab::Extension,
        SettingsTab::Reading,
        SettingsTab::Data,
    ];

    /// Tab label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Library => "Biblioteca",
            SettingsTab::Api => "API local",
            SettingsTab::Sync => "Sincronización",
            SettingsTab::Ai => "Asistente IA",
            SettingsTab::Extension => "Extensión",
            SettingsTab::Reading => "Apariencia",
            SettingsTab::Data => "Datos",
        }
    }
}

/// State of the reading pane.
#[derive(Debug, Default)]
pub struct ReaderState {
    pub article: Option<StoredArticle>,
    pub notes: String,
    pub notes_dirty: bool,
    pub tags_draft: String,
    pub folder_draft: String,
    /// Request keyboard focus for the folder field on the next frame.
    pub focus_folder: bool,
}

impl ReaderState {
    fn clear(&mut self) {
        self.article = None;
        self.notes.clear();
        self.notes_dirty = false;
        self.tags_draft.clear();
        self.folder_draft.clear();
        self.focus_folder = false;
    }
}

/// Something the user asked for while drawing a frame.
#[derive(Debug, Clone)]
pub enum Action {
    Select(String),
    Archive(String),
    SetFolder(String, String),
    FilterFolder(Option<String>),
    FocusFolder,
    FolderFromTags,
    OrganizeRules,
    FilterDomain(Option<String>),
    FilterTag(Option<String>),
    SetFilter(Filter),
    FilterUnfiled,
    OpenDuplicates,
    CloseDuplicates,
    DeleteIds(Vec<String>),
    OpenAi,
    OpenAiSettings,
    CloseAi,
    AiRun,
    AiApply,
    AiSaveAndModels(Box<pocket_core::ai::AiSettings>),
    AiSaveAndTest(Box<pocket_core::ai::AiSettings>),
    SetAiScope(bool),
    SetAiLimit(usize),
    ToggleFavorite(String),
    AskDelete(String),
    Delete(String),
    SaveNotes(String, String),
    AddTag(String, String),
    RemoveTag(String, String),
    ToggleSyncExcluded(String),
    OpenUrl(String),
    CopyText(String),
    Sync,
    Reindex,
    OpenSettings,
    CloseSettings,
    OpenAdd,
    CancelDelete,
    AddArticle { url: String, tags: Vec<String> },
    CloseAdd,
    ExportJson(PathBuf),
    ExportFolder(PathBuf),
    ExportBookmarks(PathBuf),
    ImportBundle(PathBuf),
    ImportBookmarks(PathBuf),
    ImportBrowser(PathBuf),
    RefreshProfiles,
    OpenDataSettings,
    SaveConfig,
    RestartApi,
    OpenFolder(PathBuf),
    Refresh,
}

/// Result of a background job.
enum Message {
    Saved(Box<pocket_core::Result<SaveOutcome>>),
    Synced(Box<pocket_core::Result<SyncOutcome>>),
    Refreshed(pocket_core::Result<bool>),
    Exported(pocket_core::Result<ExportSummary>),
    Imported(pocket_core::Result<ImportSummary>),
    BrowserImported(pocket_core::Result<ImportSummary>),
    AiModelsLoaded(pocket_core::Result<Vec<AiModel>>),
    AiPlanReady(Box<pocket_core::Result<AiPlan>>),
    AiApplied(pocket_core::Result<AiApplyReport>),
    AiTested(pocket_core::Result<String>),
}

/// A screenshot to take once the window has settled (verification aid).
#[derive(Debug, Clone)]
pub struct ScreenshotRequest {
    path: PathBuf,
    after_frames: u32,
}

impl ScreenshotRequest {
    /// Request a capture after a few frames, so fonts and layout are ready.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            after_frames: 10,
        }
    }
}

/// The application.
pub struct PocketApp {
    service: Arc<Mutex<Service>>,
    api_state: pocket_server::ApiState,
    ctx: Option<Context>,
    pending_copy_text: Option<String>,
    config: AppConfig,
    config_path: PathBuf,
    server: Option<ApiServer>,
    api_info: ServerInfo,
    api_error: Option<String>,
    look: Look,
    fonts: LoadedFonts,

    query: String,
    filter: Filter,
    selected_tag: Option<String>,
    selected: Option<String>,
    hits: Vec<SearchHit>,
    tags: Vec<TagCount>,
    stats: LibraryStats,

    reader: ReaderState,
    pending_delete: Option<String>,
    show_settings: bool,
    settings_tab: SettingsTab,
    settings_message: Option<(String, bool)>,

    add_open: bool,
    add_url: String,
    add_tags: String,
    add_message: Option<(String, bool)>,
    data_path: String,

    sync: SyncStatus,
    sync_checked_at: Option<Instant>,
    profiles: Vec<pocket_core::browser_bookmarks::Profile>,
    folders: Vec<FolderCount>,
    unfiled: usize,
    tag_folders_ready: usize,
    domains: Vec<DomainCount>,
    domain_total: usize,
    selected_folder: Option<String>,
    selected_unfiled: bool,
    selected_domain: Option<String>,
    duplicates: Option<DuplicateReport>,
    organize_plan: Option<pocket_core::organize::OrganizePlan>,
    show_duplicates: bool,
    show_ai: bool,
    ai_models: Vec<AiModel>,
    ai_plan: Option<AiPlan>,
    ai_error: Option<String>,
    ai_busy: bool,
    ai_scope_unfiled: bool,
    ai_limit: usize,

    jobs: usize,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    actions: Vec<Action>,
    status_line: Option<(String, Instant)>,
    last_refresh: Instant,
    refresh_in_flight: bool,

    screenshot: Option<ScreenshotRequest>,
    pending_screenshot_path: Option<PathBuf>,
    frames: u32,
    close_at_frame: Option<u32>,
    focus_search: bool,
}

impl PocketApp {
    /// Build the application state.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        api_state: pocket_server::ApiState,
        config: AppConfig,
        config_path: PathBuf,
        server: Option<ApiServer>,
        api_info: ServerInfo,
        look: Look,
        fonts: LoadedFonts,
        screenshot: Option<ScreenshotRequest>,
        api_error: Option<String>,
        initial_dialog: Option<String>,
    ) -> Self {
        let (sender, receiver) = channel();
        let service = api_state.handle();
        let data_path = config_data_path(&config);
        let dialog = initial_dialog.as_deref();
        let add_open = dialog == Some("add");
        let settings_tab = match dialog {
            Some("settings-data") => SettingsTab::Data,
            Some("settings-ai") => SettingsTab::Ai,
            Some("settings-extension") => SettingsTab::Extension,
            _ => SettingsTab::Library,
        };
        let show_settings = dialog.is_some_and(|value| value.starts_with("settings"));
        let show_duplicates = dialog == Some("duplicates");
        let show_ai = dialog == Some("ai");
        let ai_limit = config.ai.max_items;
        let mut app = Self {
            service,
            api_state,
            ctx: None,
            pending_copy_text: None,
            config,
            config_path,
            server,
            api_info,
            api_error,
            look,
            fonts,
            query: String::new(),
            filter: Filter::All,
            selected_tag: None,
            selected: None,
            hits: Vec::new(),
            tags: Vec::new(),
            stats: LibraryStats::default(),
            reader: ReaderState::default(),
            pending_delete: None,
            show_settings,
            settings_tab,
            settings_message: None,
            add_open,
            add_url: String::new(),
            add_tags: String::new(),
            add_message: None,
            data_path,
            sync: SyncStatus::default(),
            sync_checked_at: None,
            profiles: Vec::new(),
            folders: Vec::new(),
            unfiled: 0,
            tag_folders_ready: 0,
            domains: Vec::new(),
            domain_total: 0,
            selected_folder: None,
            selected_unfiled: false,
            selected_domain: None,
            duplicates: None,
            organize_plan: None,
            show_duplicates,
            show_ai,
            ai_models: Vec::new(),
            ai_plan: None,
            ai_error: None,
            ai_busy: false,
            ai_scope_unfiled: false,
            ai_limit,
            jobs: 0,
            sender,
            receiver,
            actions: Vec::new(),
            status_line: None,
            last_refresh: Instant::now(),
            refresh_in_flight: false,
            screenshot,
            pending_screenshot_path: None,
            frames: 0,
            close_at_frame: None,
            focus_search: false,
        };
        app.reload_summary();
        app.reload_hits();
        app.refresh_sync(true);
        app.profiles = app.with_service(|service| service.browser_profiles());
        if let Some(first) = app.hits.first().map(|hit| hit.id.clone()) {
            app.select(&first);
        }
        app
    }

    // -- service access -----------------------------------------------------

    fn with_service<T>(&self, job: impl FnOnce(&mut Service) -> T) -> T {
        let mut guard = self
            .service
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        job(&mut guard)
    }

    fn spawn(&mut self, job: impl FnOnce(&mut Service) -> Message + Send + 'static) {
        let service = Arc::clone(&self.service);
        let sender = self.sender.clone();
        self.jobs += 1;
        std::thread::Builder::new()
            .name("open-pocket-job".to_string())
            .spawn(move || {
                let mut guard = service
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let message = job(&mut guard);
                let _ = sender.send(message);
            })
            .ok();
    }

    // -- data loading -------------------------------------------------------

    fn search_query(&self) -> SearchQuery {
        SearchQuery {
            text: self.query.clone(),
            tags: self.selected_tag.iter().cloned().collect(),
            folder: self.selected_folder.clone(),
            domain: self.selected_domain.clone(),
            unfiled: self.selected_unfiled,
            status: self.filter.status(),
            favorite: (self.filter == Filter::Favorites).then_some(true),
            hide_archived: self.filter != Filter::Archived,
            limit: 500,
        }
    }

    fn reload_hits(&mut self) {
        let query = self.search_query();
        self.hits = self.with_service(|service| service.search(&query));
    }

    fn reload_summary(&mut self) {
        self.tags = self.with_service(|service| service.tags());
        self.stats = self.with_service(|service| service.library_stats());
        self.folders = self.with_service(|service| service.folders());
        self.unfiled = self.with_service(|service| service.unfiled_count());
        self.tag_folders_ready = self.with_service(|service| service.tag_folder_candidates().len());
        self.domains = self.with_service(|service| service.domains(12));
        self.domain_total = self.with_service(|service| service.domain_count());
    }

    fn reload_all(&mut self) {
        self.reload_summary();
        self.reload_hits();
        self.refresh_sync(true);
        if let Some(id) = self.selected.clone() {
            if self.hits.iter().any(|hit| hit.id == id) {
                self.reload_reader_if_clean();
            } else {
                self.selected = None;
                self.reader.clear();
            }
        } else if let Some(first) = self.hits.first().map(|hit| hit.id.clone()) {
            self.select(&first);
        }
    }

    fn reload_reader_if_clean(&mut self) {
        if self.reader.notes_dirty {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        match self.with_service(|service| service.get(&id)) {
            Ok(stored) => {
                self.reader.notes = stored.meta.notes.clone();
                self.reader.notes_dirty = false;
                self.reader.folder_draft = stored.meta.folder.clone().unwrap_or_default();
                self.reader.article = Some(stored);
            }
            Err(err) => self.note_error(err),
        }
    }

    fn refresh_sync(&mut self, force: bool) {
        let stale = self
            .sync_checked_at
            .is_none_or(|at| at.elapsed() > Duration::from_secs(20));
        if force || stale {
            self.sync = self.with_service(|service| service.sync_status());
            self.sync_checked_at = Some(Instant::now());
        }
    }

    fn focus_first_hit(&mut self) {
        match self.hits.first().map(|hit| hit.id.clone()) {
            Some(first) => self.select(&first),
            None => {
                self.selected = None;
                self.reader.clear();
            }
        }
    }

    fn select(&mut self, id: &str) {
        if self.selected.as_deref() == Some(id) && self.reader.article.is_some() {
            return;
        }
        self.selected = Some(id.to_string());
        self.reader = ReaderState::default();
        self.reload_reader_if_clean();
    }

    // -- feedback -----------------------------------------------------------

    fn note(&mut self, message: impl Into<String>) {
        self.status_line = Some((message.into(), Instant::now()));
    }

    fn note_error(&mut self, error: impl std::fmt::Display) {
        self.status_line = Some((format!("error: {error}"), Instant::now()));
    }

    // -- actions ------------------------------------------------------------

    fn apply(&mut self, action: Action) {
        match action {
            Action::Select(id) => self.select(&id),
            Action::Archive(id) => {
                let loaded = self.with_service(|service| service.get(&id));
                match loaded {
                    Ok(stored) => {
                        let target = if stored.meta.status == Status::Archived {
                            Status::Unread
                        } else {
                            Status::Archived
                        };
                        match self.with_service(|service| service.set_status(&id, target)) {
                            Ok(article) => {
                                self.note(if target == Status::Archived {
                                    "Marcador archivado"
                                } else {
                                    "Marcador desarchivado"
                                });
                                self.after_metadata_change(&article.id);
                            }
                            Err(err) => self.note_error(err),
                        }
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::SetFolder(id, path) => {
                let patch = ArticlePatch {
                    folder: Some(path.clone()),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(article) => {
                        self.note(match article.folder {
                            Some(folder) => format!("Movido a «{folder}»"),
                            None => "Movido a «Sin carpeta»".to_string(),
                        });
                        self.after_metadata_change(&id);
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::FolderFromTags => {
                match self.with_service(|service| service.folder_from_tags()) {
                    Ok(moved) => {
                        self.note(format!(
                            "{moved} marcadores organizados con su primera etiqueta"
                        ));
                        self.reload_all();
                        self.duplicates =
                            Some(self.with_service(|service| service.duplicate_report(40)));
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::FocusFolder => {
                if self.selected.is_some() {
                    self.reader.focus_folder = true;
                } else {
                    self.note("Selecciona un marcador y escribe el nombre de la carpeta");
                }
            }
            Action::FilterFolder(folder) => {
                self.selected_folder = folder;
                self.selected_unfiled = false;
                self.selected_domain = None;
                self.selected_tag = None;
                self.reload_hits();
                self.focus_first_hit();
            }
            Action::SetFilter(filter) => {
                self.selected_tag = None;
                self.selected_folder = None;
                self.selected_unfiled = false;
                self.selected_domain = None;
                self.set_filter(filter);
            }
            Action::FilterUnfiled => {
                self.selected_unfiled = true;
                self.selected_folder = None;
                self.selected_domain = None;
                self.selected_tag = None;
                self.reload_hits();
                self.focus_first_hit();
            }
            Action::FilterTag(tag) => {
                self.selected_tag = tag;
                self.reload_hits();
                self.focus_first_hit();
            }
            Action::FilterDomain(domain) => {
                self.selected_domain = domain;
                self.selected_folder = None;
                self.selected_unfiled = false;
                self.selected_tag = None;
                self.reload_hits();
                self.focus_first_hit();
            }
            Action::OpenDuplicates => {
                self.duplicates = Some(self.with_service(|service| service.duplicate_report(40)));
                self.organize_plan = Some(self.with_service(|service| service.organize_plan()));
                self.show_duplicates = true;
            }
            Action::OrganizeRules => {
                match self.with_service(|service| service.organize_apply(false)) {
                    Ok(applied) => {
                        self.note(format!(
                            "Organización aplicada: {} marcadores movidos",
                            applied.moved
                        ));
                        self.reload_all();
                        self.duplicates =
                            Some(self.with_service(|service| service.duplicate_report(40)));
                        self.organize_plan =
                            Some(self.with_service(|service| service.organize_plan()));
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::CloseDuplicates => self.show_duplicates = false,
            Action::DeleteIds(ids) => {
                match self.with_service(|service| service.delete_many(&ids)) {
                    Ok(removed) => {
                        self.note(format!("{removed} marcador(es) eliminados"));
                        self.reload_all();
                        self.duplicates =
                            Some(self.with_service(|service| service.duplicate_report(40)));
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::OpenAi => {
                if !self.config.ai.is_ready() {
                    self.show_settings = true;
                    self.settings_tab = SettingsTab::Ai;
                    self.settings_message = Some((
                        "Configura el proveedor, la clave y el modelo para usar el asistente."
                            .to_string(),
                        true,
                    ));
                    return;
                }
                self.show_ai = true;
                self.ai_error = None;
                self.ai_plan = None;
            }
            Action::OpenAiSettings => {
                self.show_ai = false;
                self.show_settings = true;
                self.settings_tab = SettingsTab::Ai;
                self.settings_message = None;
            }
            Action::CloseAi => self.show_ai = false,
            Action::SetAiScope(unfiled) => {
                self.ai_scope_unfiled = unfiled;
                self.ai_plan = None;
            }
            Action::SetAiLimit(limit) => self.ai_limit = limit.clamp(5, 200),
            Action::AiSaveAndModels(settings) => {
                self.config.ai = *settings;
                self.save_settings();
                self.ai_busy = true;
                self.ai_error = None;
                self.spawn(|service| Message::AiModelsLoaded(service.ai_models()));
            }
            Action::AiSaveAndTest(settings) => {
                self.config.ai = *settings;
                self.save_settings();
                self.ai_busy = true;
                self.ai_error = None;
                self.spawn(|service| {
                    Message::AiTested(
                        pocket_core::ai::AiClient::new(service.settings().ai.clone())
                            .and_then(|client| client.ping()),
                    )
                });
            }
            Action::AiRun => {
                let limit = self.ai_limit;
                let unfiled = self.ai_scope_unfiled;
                self.ai_busy = true;
                self.ai_error = None;
                self.ai_plan = None;
                self.spawn(move |service| {
                    Message::AiPlanReady(Box::new(service.ai_organize(limit, unfiled)))
                });
            }
            Action::AiApply => {
                let Some(plan) = self.ai_plan.clone() else {
                    return;
                };
                self.ai_busy = true;
                self.ai_error = None;
                self.spawn(move |service| Message::AiApplied(service.ai_apply(&plan)));
            }
            Action::ToggleFavorite(id) => {
                let result = self.with_service(|service| service.toggle_favorite(&id));
                match result {
                    Ok(article) => {
                        self.note(if article.favorite {
                            "Marcado como favorito"
                        } else {
                            "Quitado de favoritos"
                        });
                        self.after_metadata_change(&id);
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::AskDelete(id) => self.pending_delete = Some(id),
            Action::Delete(id) => {
                match self.with_service(|service| service.delete(&id)) {
                    Ok(()) => {
                        self.note("Artículo eliminado");
                        if self.selected.as_deref() == Some(id.as_str()) {
                            self.selected = None;
                            self.reader.clear();
                        }
                        self.reload_all();
                    }
                    Err(err) => self.note_error(err),
                }
                self.pending_delete = None;
            }
            Action::SaveNotes(id, notes) => {
                let patch = ArticlePatch {
                    notes: Some(notes),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(article) => {
                        self.reader.notes = article.notes.clone();
                        self.reader.notes_dirty = false;
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.note("Notas guardadas");
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::AddTag(id, tag) => {
                let mut tags = self
                    .reader
                    .article
                    .as_ref()
                    .map(|stored| stored.meta.tags.clone())
                    .unwrap_or_default();
                tags.push(tag);
                let patch = ArticlePatch {
                    tags: Some(tags),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(article) => {
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.reader.tags_draft.clear();
                        self.reload_summary();
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::RemoveTag(id, tag) => {
                let mut tags = self
                    .reader
                    .article
                    .as_ref()
                    .map(|stored| stored.meta.tags.clone())
                    .unwrap_or_default();
                tags.retain(|existing| existing != &tag);
                let patch = ArticlePatch {
                    tags: Some(tags),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(article) => {
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.reload_summary();
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::ToggleSyncExcluded(id) => {
                let excluded = self
                    .reader
                    .article
                    .as_ref()
                    .map(|stored| stored.meta.sync_excluded)
                    .unwrap_or(false);
                let patch = ArticlePatch {
                    sync_excluded: Some(!excluded),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(article) => {
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.note(if excluded {
                            "El artículo vuelve a sincronizarse"
                        } else {
                            "El artículo queda excluido de la sincronización"
                        });
                        self.refresh_sync(true);
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::OpenUrl(url) => open_external(&url),
            Action::CopyText(text) => {
                self.note("Texto copiado al portapapeles");
                self.pending_copy_text = Some(text);
            }
            Action::Sync => {
                if self.sync.has_remote {
                    self.spawn(|service| Message::Synced(Box::new(service.sync_now())));
                    self.note("Sincronizando…");
                } else {
                    self.show_settings = true;
                    self.settings_tab = SettingsTab::Sync;
                }
            }
            Action::Reindex => match self.with_service(|service| service.reindex()) {
                Ok(count) => {
                    self.reload_all();
                    self.note(format!("Índice reconstruido: {count} artículos"));
                }
                Err(err) => self.note_error(err),
            },
            Action::OpenSettings => {
                self.show_settings = true;
                self.settings_message = None;
            }
            Action::OpenAdd => {
                self.add_open = true;
                self.add_message = None;
            }
            Action::CancelDelete => self.pending_delete = None,
            Action::CloseSettings => {
                self.show_settings = false;
                self.settings_message = None;
            }
            Action::AddArticle { url, tags } => {
                if url.trim().is_empty() {
                    self.add_message = Some(("Escribe una URL".to_string(), true));
                    return;
                }
                let request = SaveRequest {
                    url,
                    tags,
                    ..SaveRequest::default()
                };
                self.spawn(move |service| Message::Saved(Box::new(service.save(request))));
                self.add_message = Some(("Guardando…".to_string(), false));
            }
            Action::CloseAdd => {
                self.add_open = false;
                self.add_message = None;
            }
            Action::ExportJson(path) => {
                self.spawn(move |service| Message::Exported(service.export_json(&path, false)));
                self.note("Exportando…");
            }
            Action::ExportFolder(path) => {
                self.spawn(move |service| {
                    Message::Exported(service.export_directory(&path, false))
                });
                self.note("Exportando…");
            }
            Action::ExportBookmarks(path) => {
                self.spawn(move |service| Message::Exported(service.export_bookmarks(&path)));
                self.note("Exportando…");
            }
            Action::ImportBundle(path) => {
                self.spawn(move |service| Message::Imported(service.import_json(&path, false)));
                self.note("Importando…");
            }
            Action::ImportBookmarks(path) => {
                self.spawn(move |service| Message::Imported(service.import_bookmarks(&path)));
                self.note("Importando marcadores…");
            }
            Action::ImportBrowser(path) => {
                self.spawn(move |service| Message::BrowserImported(service.import_browser(&path)));
                self.note("Importando los marcadores del navegador…");
            }
            Action::RefreshProfiles => {
                self.profiles = self.with_service(|service| service.browser_profiles());
                self.note(format!(
                    "{} perfiles de navegador encontrados",
                    self.profiles.len()
                ));
            }
            Action::OpenDataSettings => {
                self.show_settings = true;
                self.settings_tab = SettingsTab::Data;
                self.settings_message = None;
            }
            Action::SaveConfig => self.save_settings(),
            Action::RestartApi => self.restart_api(),
            Action::OpenFolder(path) => open_folder(&path),
            Action::Refresh => {
                self.reload_all();
                self.note("Biblioteca recargada desde los ficheros");
            }
        }
    }

    fn after_metadata_change(&mut self, id: &str) {
        self.reload_hits();
        self.reload_summary();
        if self.selected.as_deref() == Some(id) {
            self.reload_reader_if_clean();
        }
        self.refresh_sync(true);
    }

    fn save_settings(&mut self) {
        if let Err(err) = self.config.validate() {
            self.settings_message = Some((err.to_string(), true));
            return;
        }
        self.config.normalize();
        let settings = self.config.clone();
        self.with_service(|service| service.replace_settings(settings));
        match self.with_service(|service| service.persist_settings(&self.config_path)) {
            Ok(()) => {
                if let Some(ctx) = self.ctx.clone() {
                    self.look = theme::apply(&ctx, theme_for(self.config.reading.theme));
                    ctx.request_repaint();
                }
                self.settings_message = Some(("Ajustes guardados".to_string(), false));
            }
            Err(err) => self.settings_message = Some((err.to_string(), true)),
        }
    }

    fn restart_api(&mut self) {
        self.server = None;
        if !self.config.api.enabled {
            self.api_error = None;
            self.settings_message = Some(("API local desactivada".to_string(), false));
            return;
        }
        let state = self
            .api_state
            .rebound(&self.config.api.host, self.config.api.port);
        self.api_state = state.clone();
        match pocket_server::spawn(state.clone(), &self.config.api.host, self.config.api.port) {
            Ok(server) => {
                self.api_info = state.info().clone();
                self.server = Some(server);
                self.api_error = None;
                self.settings_message = Some((
                    format!("API escuchando en {}", self.api_info.base_url),
                    false,
                ));
            }
            Err(err) => {
                self.api_error = Some(err.to_string());
                self.settings_message = Some((err.to_string(), true));
            }
        }
    }

    // -- frame --------------------------------------------------------------

    fn handle_messages(&mut self) {
        while let Ok(message) = self.receiver.try_recv() {
            self.jobs = self.jobs.saturating_sub(1);
            match message {
                Message::Saved(result) => {
                    self.add_message = None;
                    match *result {
                        Ok(outcome) => {
                            let title = outcome.article.display_title().to_string();
                            let id = outcome.article.id.clone();
                            if outcome.extraction_error.is_some() {
                                self.note(format!(
                                    "Guardado el enlace de «{title}» sin contenido extraído"
                                ));
                            } else if outcome.already_existed {
                                self.note(format!("«{title}» actualizado"));
                            } else {
                                self.note(format!("«{title}» guardado"));
                            }
                            self.add_open = false;
                            self.add_url.clear();
                            self.add_tags.clear();
                            self.reload_all();
                            self.select(&id);
                        }
                        Err(err) => {
                            self.add_message = Some((err.to_string(), true));
                        }
                    }
                }
                Message::Synced(result) => match *result {
                    Ok(outcome) => {
                        self.note(outcome.message.clone());
                        if !outcome.conflicts.is_empty() {
                            self.settings_message = Some((outcome.message.clone(), true));
                        }
                        self.reload_all();
                        self.refresh_sync(true);
                    }
                    Err(err) => self.note_error(err),
                },
                Message::Refreshed(result) => {
                    self.refresh_in_flight = false;
                    match result {
                        Ok(true) => self.reload_all(),
                        Ok(false) => {}
                        Err(err) => self.note_error(err),
                    }
                }
                Message::Exported(result) => match result {
                    Ok(summary) => self.note(format!(
                        "Exportados {} artículos a {}",
                        summary.articles,
                        summary.destination.display()
                    )),
                    Err(err) => self.note_error(err),
                },
                Message::Imported(result) => match result {
                    Ok(summary) => {
                        self.note(format!(
                            "Importados {} marcadores ({} omitidos)",
                            summary.imported, summary.skipped
                        ));
                        self.reload_all();
                    }
                    Err(err) => self.note_error(err),
                },
                Message::AiModelsLoaded(result) => {
                    self.ai_busy = false;
                    match result {
                        Ok(models) => {
                            if self.config.ai.model.is_empty()
                                && let Some(first) = models.first()
                            {
                                self.config.ai.model = first.id.clone();
                            }
                            self.ai_models = models;
                        }
                        Err(err) => self.ai_error = Some(err.to_string()),
                    }
                }
                Message::AiPlanReady(result) => {
                    self.ai_busy = false;
                    match *result {
                        Ok(plan) => self.ai_plan = Some(plan),
                        Err(err) => self.ai_error = Some(err.to_string()),
                    }
                }
                Message::AiApplied(result) => {
                    self.ai_busy = false;
                    match result {
                        Ok(report) => {
                            self.note(format!(
                                "IA aplicada: {} marcadores ({} carpetas, {} etiquetas)",
                                report.updated, report.folders, report.tags
                            ));
                            self.ai_plan = None;
                            self.reload_all();
                        }
                        Err(err) => self.ai_error = Some(err.to_string()),
                    }
                }
                Message::AiTested(result) => {
                    self.ai_busy = false;
                    match result {
                        Ok(reply) => {
                            self.settings_message =
                                Some((format!("El modelo respondió: {reply}"), false));
                        }
                        Err(err) => self.ai_error = Some(err.to_string()),
                    }
                }
                Message::BrowserImported(result) => match result {
                    Ok(summary) => {
                        self.note(format!(
                            "Importados {} marcadores ({} ya estaban)",
                            summary.imported, summary.skipped
                        ));
                        self.reload_all();
                        self.profiles = self.with_service(|service| service.browser_profiles());
                    }
                    Err(err) => self.note_error(err),
                },
            }
        }
    }

    fn keyboard(&mut self, ctx: &Context) {
        let typing = ctx.wants_keyboard_input();
        let mut focus_search = false;
        let mut open_add = false;
        let mut open_settings = false;
        let mut sync = false;
        let mut escape = false;
        let mut next = false;
        let mut previous = false;

        ctx.input(|input| {
            let command = input.modifiers.command;
            if command && input.key_pressed(Key::K) {
                focus_search = true;
            }
            if command && input.key_pressed(Key::N) {
                open_add = true;
            }
            if command && input.key_pressed(Key::Comma) {
                open_settings = true;
            }
            if command && input.key_pressed(Key::R) {
                sync = true;
            }
            if input.key_pressed(Key::Escape) {
                escape = true;
            }
            if !typing && !command {
                if input.key_pressed(Key::J) {
                    next = true;
                }
                if input.key_pressed(Key::K) {
                    previous = true;
                }
                if input.key_pressed(Key::Slash) {
                    focus_search = true;
                }
            }
        });

        if focus_search {
            self.focus_search = true;
        }
        if open_add {
            self.add_open = true;
            self.add_message = None;
        }
        if open_settings {
            self.show_settings = true;
            self.settings_tab = SettingsTab::Library;
        }
        if sync && !typing {
            self.actions.push(Action::Sync);
        }
        if escape {
            if self.pending_delete.is_some() {
                self.pending_delete = None;
            } else if self.add_open {
                self.actions.push(Action::CloseAdd);
            } else if self.show_settings {
                self.actions.push(Action::CloseSettings);
            } else if !self.query.is_empty() {
                self.query.clear();
                self.reload_hits();
            }
        }
        if next || previous {
            self.step_selection(if next { 1 } else { -1 });
        }
    }

    fn step_selection(&mut self, delta: isize) {
        if self.hits.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|id| self.hits.iter().position(|hit| &hit.id == id));
        let next = match (current, delta.is_negative()) {
            (Some(index), false) => (index + 1).min(self.hits.len() - 1),
            (Some(index), true) => index.saturating_sub(1),
            (None, false) => 0,
            (None, true) => self.hits.len() - 1,
        };
        if let Some(id) = self.hits.get(next).map(|hit| hit.id.clone()) {
            self.select(&id);
        }
    }

    fn periodic_refresh(&mut self, ctx: &Context) {
        if self.refresh_in_flight || self.jobs > 0 {
            return;
        }
        if self.last_refresh.elapsed() < Duration::from_secs(4) {
            return;
        }
        self.last_refresh = Instant::now();
        self.refresh_in_flight = true;
        ctx.request_repaint_after(Duration::from_secs(4));
        self.spawn(|service| Message::Refreshed(service.refresh()));
    }

    fn screenshot_tick(&mut self, ctx: &Context) {
        let captured = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = captured {
            if let Some(path) = self.pending_screenshot_path.take()
                && let Err(err) = save_screenshot(&path, &image)
            {
                eprintln!("no se pudo guardar la captura: {err}");
            }
            self.close_at_frame = Some(self.frames + 2);
        }

        if let Some(request) = self.screenshot.clone()
            && self.frames >= request.after_frames
        {
            self.pending_screenshot_path = Some(request.path.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.screenshot = None;
        }

        if let Some(frame) = self.close_at_frame
            && self.frames >= frame
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for PocketApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        self.ctx = Some(ctx.clone());
        let actions = std::mem::take(&mut self.actions);
        for action in actions {
            self.apply(action);
        }
        self.handle_messages();
        self.keyboard(ctx);
        self.periodic_refresh(ctx);
        self.screenshot_tick(ctx);
        if let Some(text) = self.pending_copy_text.take() {
            ctx.copy_text(text);
        }

        let paper = self.look.palette.paper;
        let frame = egui::Frame::NONE.fill(paper);

        egui::TopBottomPanel::top("toolbar")
            .exact_height(64.0)
            .frame(egui::Frame::NONE.fill(paper).inner_margin(egui::Margin {
                left: 20,
                right: 20,
                top: 12,
                bottom: 10,
            }))
            .show(ctx, |ui| {
                ui::toolbar(ui, self);
            });

        egui::TopBottomPanel::bottom("status")
            .exact_height(30.0)
            .frame(
                egui::Frame::NONE
                    .fill(self.look.palette.paper_alt)
                    .inner_margin(egui::Margin::symmetric(20, 6)),
            )
            .show(ctx, |ui| {
                ui::status_bar(ui, self);
            });

        egui::SidePanel::left("filters")
            .resizable(false)
            .exact_width(252.0)
            .frame(
                egui::Frame::NONE
                    .fill(self.look.palette.paper_alt)
                    .inner_margin(egui::Margin::symmetric(14, 18)),
            )
            .show(ctx, |ui| {
                ui::filters(ui, self);
            });

        egui::SidePanel::left("articles")
            .resizable(true)
            .default_width(336.0)
            .width_range(280.0..=460.0)
            .frame(
                egui::Frame::NONE
                    .fill(self.look.palette.paper)
                    .inner_margin(egui::Margin::symmetric(0, 0)),
            )
            .show(ctx, |ui| {
                ui::article_list(ui, self);
            });

        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            ui::details(ui, self);
        });

        if self.add_open {
            ui::add_dialog(ctx, self);
        }
        if self.show_settings {
            ui::settings(ctx, self);
        }
        if self.show_duplicates {
            ui::duplicates(ctx, self);
        }
        if self.show_ai {
            ui::ai(ctx, self);
        }
        if self.pending_delete.is_some() {
            ui::delete_dialog(ctx, self);
        }

        if self.jobs > 0 {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self.status_line.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}

// -- helpers used by the UI modules -----------------------------------------

impl PocketApp {
    pub(crate) fn look(&self) -> &Look {
        &self.look
    }

    pub(crate) fn config(&self) -> &AppConfig {
        &self.config
    }

    pub(crate) fn config_mut(&mut self) -> &mut AppConfig {
        &mut self.config
    }

    pub(crate) fn config_path(&self) -> &Path {
        &self.config_path
    }

    pub(crate) fn fonts(&self) -> &LoadedFonts {
        &self.fonts
    }

    pub(crate) fn hits(&self) -> &[SearchHit] {
        &self.hits
    }

    pub(crate) fn tags(&self) -> &[TagCount] {
        &self.tags
    }

    pub(crate) fn stats(&self) -> &LibraryStats {
        &self.stats
    }

    pub(crate) fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub(crate) fn reader(&mut self) -> &mut ReaderState {
        &mut self.reader
    }

    pub(crate) fn query_mut(&mut self) -> &mut String {
        &mut self.query
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    pub(crate) fn filter(&self) -> Filter {
        self.filter
    }

    pub(crate) fn selected_tag(&self) -> Option<&str> {
        self.selected_tag.as_deref()
    }

    pub(crate) fn sync(&self) -> &SyncStatus {
        &self.sync
    }

    pub(crate) fn api_info(&self) -> &ServerInfo {
        &self.api_info
    }

    pub(crate) fn api_error(&self) -> Option<&str> {
        self.api_error.as_deref()
    }

    pub(crate) fn api_enabled(&self) -> bool {
        self.config.api.enabled
    }

    pub(crate) fn browser_profiles(&self) -> &[pocket_core::browser_bookmarks::Profile] {
        &self.profiles
    }

    pub(crate) fn folders(&self) -> &[FolderCount] {
        &self.folders
    }

    pub(crate) fn unfiled_count(&self) -> usize {
        self.unfiled
    }

    pub(crate) fn tag_folders_ready(&self) -> usize {
        self.tag_folders_ready
    }

    pub(crate) fn organize_changes(&self) -> usize {
        self.organize_plan
            .as_ref()
            .map_or(0, |plan| plan.summary.changed)
    }

    pub(crate) fn organize_folders(&self) -> usize {
        self.organize_plan
            .as_ref()
            .map_or(0, |plan| plan.summary.by_folder.len())
    }

    pub(crate) fn domains(&self) -> &[DomainCount] {
        &self.domains
    }

    pub(crate) fn domain_total(&self) -> usize {
        self.domain_total
    }

    pub(crate) fn selected_folder(&self) -> Option<&str> {
        self.selected_folder.as_deref()
    }

    pub(crate) fn selected_domain(&self) -> Option<&str> {
        self.selected_domain.as_deref()
    }

    pub(crate) fn selected_unfiled(&self) -> bool {
        self.selected_unfiled
    }

    /// Title of one bookmark, for dialogs that only carry ids.
    pub(crate) fn bookmark_title(&self, id: &str) -> String {
        self.with_service(|service| {
            service
                .get(id)
                .map(|stored| stored.meta.display_title().to_string())
        })
        .unwrap_or_else(|_| id.to_string())
    }

    /// Best guess for the built extension folder.
    pub(crate) fn extension_dir(&self) -> std::path::PathBuf {
        let mut candidates = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("extension").join("dist"));
            candidates.push(cwd.join("extension"));
        }
        if let Ok(exe) = std::env::current_exe() {
            let mut dir = exe.parent().map(std::path::Path::to_path_buf);
            for _ in 0..4 {
                if let Some(current) = dir.clone() {
                    candidates.push(current.join("extension").join("dist"));
                    dir = current.parent().map(std::path::Path::to_path_buf);
                }
            }
        }
        candidates
            .into_iter()
            .find(|path| path.is_dir())
            .unwrap_or_else(|| std::path::PathBuf::from("extension/dist"))
    }

    pub(crate) fn duplicates(&self) -> Option<&DuplicateReport> {
        self.duplicates.as_ref()
    }

    pub(crate) fn ai_state(&self) -> (bool, Option<&AiPlan>, Option<&str>, bool, bool, usize) {
        (
            self.ai_busy,
            self.ai_plan.as_ref(),
            self.ai_error.as_deref(),
            self.ai_scope_unfiled,
            self.config.ai.enabled,
            self.ai_limit,
        )
    }

    pub(crate) fn ai_models(&self) -> &[AiModel] {
        &self.ai_models
    }

    pub(crate) fn status_line(&self) -> Option<&(String, Instant)> {
        self.status_line.as_ref()
    }

    pub(crate) fn settings_tab(&self) -> SettingsTab {
        self.settings_tab
    }

    pub(crate) fn settings_message(&self) -> Option<&(String, bool)> {
        self.settings_message.as_ref()
    }

    pub(crate) fn add_state(&self) -> (&str, &str, Option<&(String, bool)>) {
        (&self.add_url, &self.add_tags, self.add_message.as_ref())
    }

    pub(crate) fn add_url_mut(&mut self) -> &mut String {
        &mut self.add_url
    }

    pub(crate) fn add_tags_mut(&mut self) -> &mut String {
        &mut self.add_tags
    }

    pub(crate) fn pending_delete_title(&self) -> Option<String> {
        let id = self.pending_delete.as_ref()?;
        let stored = self.with_service(|service| service.get(id).ok())?;
        Some(stored.meta.display_title().to_string())
    }

    pub(crate) fn jobs(&self) -> usize {
        self.jobs
    }

    pub(crate) fn push(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub(crate) fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.reload_hits();
        if let Some(first) = self.hits.first().map(|hit| hit.id.clone()) {
            self.select(&first);
        } else {
            self.selected = None;
            self.reader.clear();
        }
    }

    pub(crate) fn set_query(&mut self, query: String) {
        self.query = query;
        self.reload_hits();
    }

    pub(crate) fn consume_focus_search(&mut self) -> bool {
        std::mem::take(&mut self.focus_search)
    }

    pub(crate) fn set_settings_tab(&mut self, tab: SettingsTab) {
        if self.settings_tab != tab {
            self.settings_message = None;
        }
        self.settings_tab = tab;
    }

    pub(crate) fn pending_delete_id(&self) -> Option<String> {
        self.pending_delete.clone()
    }

    pub(crate) fn data_path_mut(&mut self) -> &mut String {
        &mut self.data_path
    }
}

fn config_data_path(config: &AppConfig) -> String {
    let parent = config
        .library_path()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    parent
        .join("open-pocket-export.json")
        .to_string_lossy()
        .into_owned()
}

fn theme_for(choice: ThemeChoice) -> egui::ThemePreference {
    match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
    }
}

/// Open a URL with the system browser.
pub(crate) fn open_external(url: &str) {
    let result = if cfg!(target_os = "windows") {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(err) = result {
        log::warn!("no se pudo abrir {url}: {err}");
    }
}

/// Reveal a directory in the system file manager.
pub(crate) fn open_folder(path: &Path) {
    let result = if cfg!(target_os = "windows") {
        std::process::Command::new("explorer").arg(path).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(path).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(path).spawn()
    };
    if let Err(err) = result {
        log::warn!("no se pudo abrir {}: {err}", path.display());
    }
}

fn save_screenshot(path: &Path, image: &egui::ColorImage) -> anyhow::Result<()> {
    let width = u32::try_from(image.size[0])?;
    let height = u32::try_from(image.size[1])?;
    let mut data = Vec::with_capacity(image.pixels.len() * 4);
    for pixel in &image.pixels {
        data.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_count_the_right_buckets() {
        let stats = LibraryStats {
            articles: 10,
            unread: 4,
            read: 6,
            archived: 3,
            favorites: 2,
            words: 0,
            tags: 5,
        };
        assert_eq!(Filter::All.count(&stats), 7);
        assert_eq!(Filter::Favorites.count(&stats), 2);
        assert_eq!(Filter::Archived.count(&stats), 3);
        assert_eq!(Filter::All.label(), "Todos");
        assert!(Filter::Favorites.status().is_none());
        assert_eq!(Filter::Archived.status(), Some(Status::Archived));
    }

    #[test]
    fn all_filters_are_unique() {
        let mut seen = Vec::new();
        for filter in Filter::ALL {
            assert!(!seen.contains(&filter.label()));
            seen.push(filter.label());
        }
    }
}
