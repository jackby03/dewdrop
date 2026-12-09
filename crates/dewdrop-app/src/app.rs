//! Application state, background jobs and the frame loop.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dewdrop_core::ai::{AiApplyReport, AiModel, AiPlan, DuplicateReport};
use dewdrop_core::collections::{
    Collection, CollectionCount, CollectionPatch, CollectionTree, CollectionView,
};
use dewdrop_core::config::{AppConfig, Theme as ThemeChoice};
use dewdrop_core::highlights::{Highlight, HighlightColor, HighlightEntry, HighlightPatch};
use dewdrop_core::import_export::{ExportSummary, ImportSummary};
use dewdrop_core::index::{SearchHit, SearchQuery};
use dewdrop_core::library::{LibraryStats, StoredArticle, TagCount};
use dewdrop_core::migrate::MigrationReport;
use dewdrop_core::model::Status;
use dewdrop_core::service::{ArticlePatch, SaveOutcome, SaveRequest, Service};
use dewdrop_core::sync::{SyncOutcome, SyncStatus};
use dewdrop_server::{ApiServer, ServerInfo};
use egui::{Context, Key, TextureHandle};

use crate::fonts::LoadedFonts;
use crate::theme::{self, Look};
use crate::ui;

/// Page size of the bookmark list. "Load more" increases the page.
pub const PAGE_SIZE: usize = 60;

/// Which slice of the library is visible in the content panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    All,
    Unsorted,
    Favorites,
    Highlights,
    Trash,
    Collection(String),
    Tag(String),
    Domain(String),
}

impl View {
    /// Simple label; collections and tags need their own name.
    pub fn label(&self) -> String {
        match self {
            View::All => "All".to_string(),
            View::Unsorted => "Unsorted".to_string(),
            View::Favorites => "Favorites".to_string(),
            View::Highlights => "Highlights".to_string(),
            View::Trash => "Trash".to_string(),
            View::Collection(id) => format!("Collection {id}"),
            View::Tag(tag) => format!("#{tag}"),
            View::Domain(domain) => domain.clone(),
        }
    }

    /// Whether the trash rules apply (restore instead of trash).
    pub fn is_trash(&self) -> bool {
        matches!(self, View::Trash)
    }
}

/// How the bookmark list is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    List,
    Simple,
    Grid,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::List, ViewMode::Simple, ViewMode::Grid];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::List => "Lista",
            ViewMode::Simple => "Simple",
            ViewMode::Grid => "Grid",
        }
    }

    pub fn from_collection(view: CollectionView) -> Self {
        match view {
            CollectionView::Simple => ViewMode::Simple,
            CollectionView::Grid | CollectionView::Masonry => ViewMode::Grid,
            CollectionView::List => ViewMode::List,
        }
    }

    pub fn to_collection(self) -> CollectionView {
        match self {
            ViewMode::List => CollectionView::List,
            ViewMode::Simple => CollectionView::Simple,
            ViewMode::Grid => CollectionView::Grid,
        }
    }
}

/// Order of the bookmark list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Relevance,
    Saved,
    Title,
    Domain,
}

impl SortKey {
    pub const ALL: [SortKey; 4] = [
        SortKey::Relevance,
        SortKey::Saved,
        SortKey::Title,
        SortKey::Domain,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortKey::Relevance => "Relevancia",
            SortKey::Saved => "Date saved",
            SortKey::Title => "Title",
            SortKey::Domain => "Dominio",
        }
    }

    /// Compact label for the header button.
    pub fn short_label(self) -> &'static str {
        match self {
            SortKey::Relevance => "Relevancia",
            SortKey::Saved => "Date",
            SortKey::Title => "Title",
            SortKey::Domain => "Dominio",
        }
    }
}

/// Payload used by the sidebar and the list to drag bookmarks or collections.
#[derive(Debug, Clone)]
pub enum DragItem {
    Bookmarks(Vec<String>),
    Collection(String),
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
    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Library => "Library",
            SettingsTab::Api => "API local",
            SettingsTab::Sync => "Sync",
            SettingsTab::Ai => "Asistente IA",
            SettingsTab::Extension => "Extension",
            SettingsTab::Reading => "Apariencia",
            SettingsTab::Data => "Datos",
        }
    }
}

/// State of the details pane: one bookmark plus its pending edits.
#[derive(Debug, Default)]
pub struct ReaderState {
    pub article: Option<StoredArticle>,
    pub title: String,
    pub description: String,
    pub notes: String,
    pub tags_draft: String,
    pub dirty: bool,
    pub focus_title: bool,
    /// Highlight being composed at the bottom of the list.
    pub highlight_text: String,
    pub highlight_note: String,
    pub highlight_color: HighlightColor,
    pub adding_highlight: bool,
    /// Highlight open in the inline editor, with its draft fields.
    pub edit_id: Option<String>,
    pub edit_text: String,
    pub edit_note: String,
    pub edit_color: HighlightColor,
}

impl ReaderState {
    fn clear(&mut self) {
        *self = ReaderState::default();
    }
}

/// Dialog to create or rename a collection.
#[derive(Debug, Clone)]
pub struct CollectionDialog {
    /// `None` creates a new collection.
    pub id: Option<String>,
    pub parent: Option<String>,
    pub title: String,
    pub color: Option<String>,
    pub error: Option<String>,
}

/// Destructive action waiting for confirmation.
#[derive(Debug, Clone)]
pub enum Confirm {
    DeleteBookmarks(Vec<String>),
    DeleteCollection(String),
    EmptyTrash,
    DeleteHighlight {
        article_id: String,
        highlight_id: String,
    },
}

/// Something the user asked for while drawing a frame.
#[derive(Debug, Clone)]
pub enum Action {
    // Navigation and selection
    SetView(View),
    SetViewMode(ViewMode),
    SetSort(SortKey),
    ToggleSortDir,
    ClearQuery,
    LoadMore,
    FilterDomain(Option<String>),
    FolderFromTags,
    ToggleExpand(String),
    ExpandAll,
    CollapseAll,
    Select(String),
    ToggleSelect(String),
    SelectRange(String),
    SelectAll,
    ClearSelection,
    ToggleDetails,
    ToggleSidebar,
    OpenHighlight(String),

    // Collections
    NewCollection,
    NewSubcollection(String),
    EditCollection(String),
    AskDeleteCollection(String),
    SaveCollection {
        id: Option<String>,
        parent: Option<String>,
        title: String,
        color: Option<String>,
    },
    CloseCollectionDialog,
    MoveCollection {
        id: String,
        parent: Option<String>,
    },
    ReorderCollection {
        id: String,
        delta: i8,
    },
    SetCollectionColor {
        id: String,
        color: Option<String>,
    },

    // Bookmarks
    MoveSelection(Option<String>),
    MoveBookmarks(Vec<String>, Option<String>),
    TagSelection(String),
    FavoriteSelection(bool),
    TrashSelection,
    AskDeleteBookmarks(Vec<String>),
    DeleteBookmarks(Vec<String>),
    DeleteIds(Vec<String>),
    Restore(String),
    ToggleFavorite(String),
    Archive(String),
    Trash(String),
    SaveDetail {
        id: String,
        title: String,
        description: String,
        notes: String,
    },
    ReloadDetail,
    SetArticleCollection {
        id: String,
        collection: Option<String>,
    },
    AddTag(String, String),
    RemoveTag(String, String),
    SetCoverFromUrl {
        id: String,
        url: String,
    },
    ClearCover(String),

    // Highlights
    AddHighlight {
        article_id: String,
        text: String,
        note: String,
        color: HighlightColor,
    },
    StartEditHighlight {
        article_id: String,
        highlight_id: String,
    },
    UpdateHighlight {
        article_id: String,
        highlight_id: String,
        text: String,
        note: String,
        color: HighlightColor,
    },
    CancelEditHighlight,
    AskDeleteHighlight {
        article_id: String,
        highlight_id: String,
    },
    DeleteHighlight {
        article_id: String,
        highlight_id: String,
    },
    SetHighlightQuery(String),

    // Collections maintenance
    AskEmptyTrash,
    EmptyTrash,
    Confirm,
    CancelConfirm,

    // Generic
    OpenUrl(String),
    CopyText(String),
    Sync,
    Reindex,
    OpenSettings,
    CloseSettings,
    CloseOnboarding,
    LoadSampleLibrary,
    OpenAdd,
    CloseAdd,
    AddArticle {
        url: String,
        title: String,
        tags: Vec<String>,
        notes: String,
        description: String,
        collection_id: Option<String>,
        favorite: bool,
    },
    ExportJson(PathBuf),
    ExportFolder(PathBuf),
    ExportBookmarks(PathBuf),
    ImportBundle(PathBuf),
    Backup(PathBuf),
    RestoreBackup(PathBuf),
    ImportBookmarks(PathBuf),
    ImportBrowser(PathBuf),
    ImportRaindrop(PathBuf),
    ExportRaindropJson(PathBuf),
    ExportRaindropCsv(PathBuf),
    ExportRaindropTxt(PathBuf),
    RefreshProfiles,
    OpenDataSettings,
    SaveConfig,
    RestartApi,
    OpenFolder(PathBuf),
    Refresh,

    // AI and duplicate reports (kept from the previous shell)
    OpenDuplicates,
    CloseDuplicates,
    OrganizeRules,
    OpenAi,
    OpenAiSettings,
    CloseAi,
    AiRun,
    AiApply,
    AiSaveAndModels(Box<dewdrop_core::ai::AiSettings>),
    AiSaveAndTest(Box<dewdrop_core::ai::AiSettings>),
    SetAiScope(bool),
    SetAiLimit(usize),

    // Dialogs
    ToggleShortcuts,
    CloseShortcuts,
    OpenCoverDialog(String),
    CloseCoverDialog,
}

/// Result of a background job.
enum Message {
    Saved(Box<dewdrop_core::Result<SaveOutcome>>),
    Synced(Box<dewdrop_core::Result<SyncOutcome>>),
    Refreshed(dewdrop_core::Result<bool>),
    Exported(dewdrop_core::Result<ExportSummary>),
    Imported(dewdrop_core::Result<ImportSummary>),
    BrowserImported(dewdrop_core::Result<ImportSummary>),
    AiModelsLoaded(dewdrop_core::Result<Vec<AiModel>>),
    AiPlanReady(Box<dewdrop_core::Result<AiPlan>>),
    AiApplied(dewdrop_core::Result<AiApplyReport>),
    AiTested(dewdrop_core::Result<String>),
}

/// A screenshot to take once the window has settled (verification aid).
#[derive(Debug, Clone)]
pub struct ScreenshotRequest {
    pub path: PathBuf,
    pub after_frames: u32,
}

impl ScreenshotRequest {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            after_frames: 40,
        }
    }
}

/// The desktop application.
pub struct DewdropApp {
    service: Arc<Mutex<Service>>,
    api_state: dewdrop_server::ApiState,
    ctx: Option<Context>,
    pending_copy_text: Option<String>,
    config: AppConfig,
    config_path: PathBuf,
    server: Option<ApiServer>,
    api_info: ServerInfo,
    api_error: Option<String>,
    look: Look,
    fonts: LoadedFonts,

    // Navigation
    pub(crate) query: String,
    pub(crate) query_error: Option<String>,
    search_edited_at: Option<Instant>,
    pub(crate) view: View,
    pub(crate) view_mode: ViewMode,
    pub(crate) sort: SortKey,
    pub(crate) sort_desc: bool,
    pub(crate) page: usize,
    pub(crate) show_details: bool,
    pub(crate) sidebar_open: bool,
    pub(crate) show_tags_all: bool,
    pub(crate) expanded: BTreeSet<String>,

    // Data
    pub(crate) hits: Vec<SearchHit>,
    pub(crate) tags: Vec<TagCount>,
    pub(crate) stats: LibraryStats,
    pub(crate) collections: CollectionTree,
    pub(crate) collection_counts: Vec<CollectionCount>,
    pub(crate) migration: Option<MigrationReport>,
    pub(crate) migration_visible: bool,
    pub(crate) selected: Option<String>,
    pub(crate) selected_ids: BTreeSet<String>,
    pub(crate) anchor: Option<String>,
    pub(crate) reader: ReaderState,
    pub(crate) batch_tag: String,

    // Highlights page
    pub(crate) highlight_query: String,
    pub(crate) highlight_entries: Vec<HighlightEntry>,

    // Dialogs
    pub(crate) show_settings: bool,
    pub(crate) show_onboarding: bool,
    pub(crate) settings_tab: SettingsTab,
    settings_message: Option<(String, bool)>,
    pub(crate) add_open: bool,
    pub(crate) add_url: String,
    pub(crate) add_title: String,
    pub(crate) add_tags: String,
    pub(crate) add_notes: String,
    pub(crate) add_description: String,
    pub(crate) add_collection: Option<String>,
    pub(crate) add_favorite: bool,
    pub(crate) add_message: Option<(String, bool)>,
    data_path: String,
    pub(crate) collection_dialog: Option<CollectionDialog>,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) shortcuts_open: bool,
    pub(crate) cover_target: Option<String>,
    pub(crate) cover_url: String,

    // Sidebar extras
    pub(crate) sync: SyncStatus,
    sync_checked_at: Option<Instant>,
    profiles: Vec<dewdrop_core::browser_bookmarks::Profile>,
    tag_folders_ready: usize,
    duplicates: Option<DuplicateReport>,
    organize_plan: Option<dewdrop_core::organize::OrganizePlan>,
    pub(crate) show_duplicates: bool,
    pub(crate) show_ai: bool,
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

    textures: HashMap<String, Option<TextureHandle>>,

    screenshot: Option<ScreenshotRequest>,
    pending_screenshot_path: Option<PathBuf>,
    frames: u32,
    close_at_frame: Option<u32>,
    focus_search: bool,
}

impl DewdropApp {
    /// Build the application state.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        api_state: dewdrop_server::ApiState,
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
        let sidebar_open = config.ui.sidebar_open;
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
            query_error: None,
            search_edited_at: None,
            view: View::All,
            view_mode: ViewMode::List,
            sort: SortKey::Saved,
            sort_desc: true,
            page: 1,
            show_details: true,
            sidebar_open,
            show_tags_all: false,
            expanded: BTreeSet::new(),
            hits: Vec::new(),
            tags: Vec::new(),
            stats: LibraryStats::default(),
            collections: CollectionTree::default(),
            collection_counts: Vec::new(),
            migration: None,
            migration_visible: true,
            selected: None,
            selected_ids: BTreeSet::new(),
            anchor: None,
            reader: ReaderState::default(),
            batch_tag: String::new(),
            highlight_query: String::new(),
            highlight_entries: Vec::new(),
            show_settings,
            show_onboarding: false,
            settings_tab,
            settings_message: None,
            add_open,
            add_url: String::new(),
            add_title: String::new(),
            add_tags: String::new(),
            add_notes: String::new(),
            add_description: String::new(),
            add_collection: None,
            add_favorite: false,
            add_message: None,
            data_path,
            collection_dialog: None,
            confirm: None,
            shortcuts_open: false,
            cover_target: None,
            cover_url: String::new(),
            sync: SyncStatus::default(),
            sync_checked_at: None,
            profiles: Vec::new(),
            tag_folders_ready: 0,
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
            textures: HashMap::new(),
            screenshot,
            pending_screenshot_path: None,
            frames: 0,
            close_at_frame: None,
            focus_search: false,
        };
        app.reload_summary();
        app.show_onboarding = dialog.is_none() && app.stats.articles == 0;
        app.reload_collections();
        app.migration = app.with_service(|service| service.migration_report().cloned());
        app.reload_hits();
        app.refresh_sync(true);
        app.profiles = app.with_service(|service| service.browser_profiles());
        if let Some(first) = app.hits.first().map(|hit| hit.id.clone()) {
            app.select_only(&first);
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
            .name("dewdrop-job".to_string())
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

    /// Query represented by the sidebar view plus the search box.
    fn search_query(&self) -> SearchQuery {
        let mut query = if self.query.trim().is_empty() {
            SearchQuery::default()
        } else {
            match dewdrop_core::search::parse(&self.query) {
                Ok(parsed) => parsed,
                Err(_) => SearchQuery::text(self.query.clone()),
            }
        };

        match &self.view {
            View::All => {}
            View::Unsorted => query.unfiled = true,
            View::Favorites => {
                if query.favorite.is_none() {
                    query.favorite = Some(true);
                }
            }
            View::Highlights => query.has_highlight = true,
            View::Trash => query.trash = Some(true),
            View::Collection(id) => {
                if query.collection.is_none() {
                    // The index matches collection identifiers exactly and
                    // collection paths by prefix; using the path is what makes
                    // a parent show the bookmarks of its subcollections.
                    query.collection =
                        Some(self.collections.path(id).unwrap_or_else(|_| id.clone()));
                }
            }
            View::Tag(tag) => {
                if !query.tags.iter().any(|active| active == tag) {
                    query.tags.push(tag.clone());
                }
            }
            View::Domain(domain) => {
                if query.domain.is_none() {
                    query.domain = Some(domain.clone());
                }
            }
        }

        if !self.view.is_trash() && query.trash.is_none() {
            query.trash = Some(false);
        }
        query.limit = PAGE_SIZE.saturating_mul(self.page.max(1));
        query
    }

    fn reload_hits(&mut self) {
        let query = self.search_query();
        self.query_error = if self.query.trim().is_empty() {
            None
        } else {
            dewdrop_core::search::parse(&self.query)
                .err()
                .map(|err| err.to_string())
        };
        self.hits = self.with_service(|service| service.search(&query));
        self.sort_hits();
    }

    fn sort_hits(&mut self) {
        if self.sort == SortKey::Relevance && !self.query.trim().is_empty() {
            return;
        }
        let desc = self.sort_desc;
        match self.sort {
            SortKey::Relevance | SortKey::Saved => {
                self.hits.sort_by(|a, b| a.saved_at.cmp(&b.saved_at));
            }
            SortKey::Title => self.hits.sort_by(|a, b| {
                a.title
                    .to_lowercase()
                    .cmp(&b.title.to_lowercase())
                    .then_with(|| a.saved_at.cmp(&b.saved_at))
            }),
            SortKey::Domain => self.hits.sort_by(|a, b| {
                a.domain
                    .to_lowercase()
                    .cmp(&b.domain.to_lowercase())
                    .then_with(|| a.saved_at.cmp(&b.saved_at))
            }),
        }
        if desc {
            self.hits.reverse();
        }
    }

    fn reload_summary(&mut self) {
        self.tags = self.with_service(|service| service.tags());
        self.stats = self.with_service(|service| service.library_stats());
        self.tag_folders_ready = self.with_service(|service| service.tag_folder_candidates().len());
    }

    fn reload_collections(&mut self) {
        self.collections = self.with_service(|service| service.collections().clone());
        self.collection_counts = self.with_service(|service| service.collection_counts());
    }

    fn reload_all(&mut self) {
        self.reload_summary();
        self.reload_collections();
        self.reload_hits();
        if self.view == View::Highlights {
            self.reload_highlights();
        }
        self.refresh_sync(true);
        let visible: BTreeSet<String> = self.hits.iter().map(|hit| hit.id.clone()).collect();
        self.selected_ids
            .retain(|id| visible.contains(id) || Some(id.as_str()) == self.selected.as_deref());
        if let Some(id) = self.selected.clone() {
            if self.hits.iter().any(|hit| hit.id == id) {
                self.reload_reader_if_clean();
            } else {
                self.selected = None;
                self.selected_ids.remove(&id);
                self.reader.clear();
            }
        }
    }

    fn load_sample_library(&mut self) {
        let result = self.with_service(|service| -> dewdrop_core::Result<()> {
            let readings = service.create_collection("Readings", None)?;
            let resources = service.create_collection("Resources", None)?;
            let samples = [
                (
                    "https://www.rust-lang.org/",
                    "The Rust Programming Language",
                    "Fast, safe, and concurrent systems programming language.",
                    vec!["rust".to_string(), "languages".to_string()],
                    Some(resources.id.clone()),
                ),
                (
                    "https://docs.rs/egui/latest/egui/",
                    "egui — Immediate mode GUI in Rust",
                    "egui documentation for building desktop interfaces.",
                    vec!["rust".to_string(), "gui".to_string()],
                    Some(resources.id),
                ),
                (
                    "https://raindrop.io/",
                    "Raindrop.io — All-in-one bookmark manager",
                    "Inspiration for organizing bookmarks, collections, and highlights.",
                    vec!["bookmarks".to_string(), "productivity".to_string()],
                    Some(readings.id),
                ),
            ];
            for (url, title, description, tags, collection_id) in samples {
                let request = SaveRequest {
                    url: url.to_string(),
                    title: Some(title.to_string()),
                    description: Some(description.to_string()),
                    tags,
                    collection_id,
                    ..SaveRequest::default()
                };
                service.save(request)?;
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                self.reload_all();
                if let Some(first) = self.hits.first().map(|hit| hit.id.clone()) {
                    self.select_only(&first);
                }
                self.status_line = Some(("Sample library loaded".to_string(), Instant::now()));
            }
            Err(err) => self.note_error(err),
        }
    }

    fn reload_reader_if_clean(&mut self) {
        if self.reader.dirty {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        match self.with_service(|service| service.get(&id)) {
            Ok(stored) => self.load_reader(stored),
            Err(err) => self.note_error(err),
        }
    }

    fn load_reader(&mut self, stored: StoredArticle) {
        self.reader.title = stored.meta.title.clone();
        self.reader.description = stored.meta.description.clone();
        self.reader.notes = stored.meta.notes.clone();
        self.reader.tags_draft.clear();
        self.reader.dirty = false;
        self.reader.edit_id = None;
        self.reader.article = Some(stored);
    }

    fn reload_highlights(&mut self) {
        self.highlight_entries = self.with_service(|service| {
            if self.highlight_query.trim().is_empty() {
                service.highlights()
            } else {
                service.search_highlights(&self.highlight_query)
            }
        });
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
            Some(first) => self.select_only(&first),
            None => {
                self.selected = None;
                self.selected_ids.clear();
                self.reader.clear();
            }
        }
    }

    fn select(&mut self, id: &str) {
        if self.selected.as_deref() == Some(id) && self.reader.article.is_some() {
            return;
        }
        self.flush_detail();
        self.selected = Some(id.to_string());
        self.reader = ReaderState::default();
        self.reload_reader_if_clean();
    }

    /// Save pending edits before the selection moves away, so switching rows
    /// never loses a description or a note.
    fn flush_detail(&mut self) {
        if !self.reader.dirty {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        let patch = ArticlePatch {
            title: Some(self.reader.title.trim().to_string()),
            description: Some(self.reader.description.clone()),
            notes: Some(self.reader.notes.clone()),
            ..ArticlePatch::default()
        };
        match self.with_service(|service| service.update(&id, patch)) {
            Ok(_) => {
                self.reader.dirty = false;
                self.reload_hits();
            }
            Err(err) => self.note_error(err),
        }
    }

    fn select_only(&mut self, id: &str) {
        self.selected_ids.clear();
        self.selected_ids.insert(id.to_string());
        self.anchor = Some(id.to_string());
        self.show_details = true;
        self.select(id);
    }

    fn toggle_select(&mut self, id: &str) {
        if self.selected_ids.contains(id) {
            self.selected_ids.remove(id);
            if self.selected_ids.is_empty() {
                // Keep the details pane on the row but with no batch selection.
                return;
            }
            if self.selected.as_deref() == Some(id)
                && let Some(next) = self.selected_ids.iter().next().cloned()
            {
                self.select(&next);
            }
        } else {
            self.selected_ids.insert(id.to_string());
            self.anchor = Some(id.to_string());
            self.select(id);
        }
    }

    fn select_range(&mut self, id: &str) {
        let Some(anchor) = self.anchor.clone() else {
            self.select_only(id);
            return;
        };
        let from = self.hits.iter().position(|hit| hit.id == anchor);
        let to = self.hits.iter().position(|hit| hit.id == id);
        match (from, to) {
            (Some(from), Some(to)) => {
                let (low, high) = if from <= to { (from, to) } else { (to, from) };
                self.selected_ids = self.hits[low..=high]
                    .iter()
                    .map(|hit| hit.id.clone())
                    .collect();
                self.select(id);
            }
            _ => self.select_only(id),
        }
    }

    fn select_all(&mut self) {
        self.selected_ids = self.hits.iter().map(|hit| hit.id.clone()).collect();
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
            Action::SetView(view) => self.set_view(view),
            Action::SetViewMode(mode) => {
                self.view_mode = mode;
                if let View::Collection(id) = self.view.clone() {
                    let patch = CollectionPatch {
                        view: Some(mode.to_collection()),
                        ..CollectionPatch::default()
                    };
                    if let Err(err) =
                        self.with_service(|service| service.update_collection(&id, patch))
                    {
                        self.note_error(err);
                    }
                    self.reload_collections();
                }
            }
            Action::SetSort(sort) => {
                if self.sort == sort {
                    self.sort_desc = !self.sort_desc;
                } else {
                    self.sort = sort;
                    self.sort_desc = !matches!(sort, SortKey::Title | SortKey::Domain);
                }
                self.sort_hits();
            }
            Action::ToggleSortDir => {
                self.sort_desc = !self.sort_desc;
                self.sort_hits();
            }
            Action::ClearQuery => {
                self.query.clear();
                self.query_error = None;
                self.page = 1;
                self.reload_hits();
                self.focus_first_hit();
            }
            Action::LoadMore => {
                self.page += 1;
                self.reload_hits();
            }
            Action::FilterDomain(domain) => match domain {
                Some(domain) => self.actions.push(Action::SetView(View::Domain(domain))),
                None => self.actions.push(Action::SetView(View::All)),
            },
            Action::FolderFromTags => {
                match self.with_service(|service| service.folder_from_tags()) {
                    Ok(moved) => {
                        self.note(format!("{moved} bookmarks organized by their first tag"));
                        self.reload_all();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::ToggleExpand(id) => {
                if !self.expanded.remove(&id) {
                    self.expanded.insert(id);
                }
            }
            Action::ExpandAll => {
                self.expanded = self
                    .collections
                    .all()
                    .iter()
                    .map(|collection| collection.id.clone())
                    .collect();
            }
            Action::CollapseAll => self.expanded.clear(),
            Action::Select(id) => self.select_only(&id),
            Action::ToggleSelect(id) => self.toggle_select(&id),
            Action::SelectRange(id) => self.select_range(&id),
            Action::SelectAll => self.select_all(),
            Action::ClearSelection => {
                self.selected_ids.clear();
                self.anchor = None;
            }
            Action::ToggleDetails => self.show_details = !self.show_details,
            Action::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            Action::OpenHighlight(article_id) => {
                self.view = View::All;
                self.page = 1;
                self.reload_hits();
                self.select_only(&article_id);
            }

            Action::NewCollection => {
                self.collection_dialog = Some(CollectionDialog {
                    id: None,
                    parent: match self.view {
                        View::Collection(ref id) => Some(id.clone()),
                        _ => None,
                    },
                    title: String::new(),
                    color: None,
                    error: None,
                });
            }
            Action::NewSubcollection(parent) => {
                self.expanded.insert(parent.clone());
                self.collection_dialog = Some(CollectionDialog {
                    id: None,
                    parent: Some(parent),
                    title: String::new(),
                    color: None,
                    error: None,
                });
            }
            Action::EditCollection(id) => {
                if let Some(collection) = self.collections.get(&id).cloned() {
                    self.collection_dialog = Some(CollectionDialog {
                        id: Some(id),
                        parent: collection.parent_id,
                        title: collection.title,
                        color: collection.color,
                        error: None,
                    });
                }
            }
            Action::AskDeleteCollection(id) => self.confirm = Some(Confirm::DeleteCollection(id)),
            Action::SaveCollection {
                id,
                parent,
                title,
                color,
            } => {
                let result = match &id {
                    Some(id) => {
                        let patch = CollectionPatch {
                            title: Some(title.trim().to_string()),
                            parent_id: Some(parent.clone()),
                            color: Some(color.clone()),
                            ..CollectionPatch::default()
                        };
                        self.with_service(|service| service.update_collection(id, patch))
                    }
                    None => {
                        let created = self.with_service(|service| {
                            service.create_collection(title.trim(), parent.as_deref())
                        });
                        match created {
                            Ok(collection) if color.is_some() => {
                                let patch = CollectionPatch {
                                    color: Some(color.clone()),
                                    ..CollectionPatch::default()
                                };
                                service_update_color(&mut self.service, &collection.id, patch)
                            }
                            other => other,
                        }
                    }
                };
                match result {
                    Ok(collection) => {
                        if let Some(parent) = &collection.parent_id {
                            self.expanded.insert(parent.clone());
                        }
                        self.note(if id.is_some() {
                            format!("Collection \"{}\" updated", collection.title)
                        } else {
                            format!("Collection \"{}\" created", collection.title)
                        });
                        self.collection_dialog = None;
                        self.reload_collections();
                        self.reload_hits();
                    }
                    Err(err) => {
                        if let Some(dialog) = &mut self.collection_dialog {
                            dialog.error = Some(err.to_string());
                        } else {
                            self.note_error(err);
                        }
                    }
                }
            }
            Action::CloseCollectionDialog => self.collection_dialog = None,
            Action::MoveCollection { id, parent } => {
                match self
                    .with_service(|service| service.move_collection(&id, parent.clone(), None))
                {
                    Ok(collection) => {
                        if let Some(parent) = &collection.parent_id {
                            self.expanded.insert(parent.clone());
                        }
                        self.note(format!("“{}” moved", collection.title));
                        self.reload_collections();
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::ReorderCollection { id, delta } => self.reorder_collection(&id, delta),
            Action::SetCollectionColor { id, color } => {
                let patch = CollectionPatch {
                    color: Some(color),
                    ..CollectionPatch::default()
                };
                match self.with_service(|service| service.update_collection(&id, patch)) {
                    Ok(_) => self.reload_collections(),
                    Err(err) => self.note_error(err),
                }
            }

            Action::MoveSelection(collection) => {
                let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
                self.actions.push(Action::MoveBookmarks(ids, collection));
            }
            Action::MoveBookmarks(ids, collection) => {
                let mut moved = 0;
                for id in &ids {
                    if self
                        .with_service(|service| {
                            service.move_to_collection(id, collection.as_deref())
                        })
                        .is_ok()
                    {
                        moved += 1;
                    }
                }
                let name = collection
                    .as_deref()
                    .and_then(|id| self.collections.get(id))
                    .map(|collection| collection.title.clone())
                    .unwrap_or_else(|| "Unsorted".to_string());
                self.note(format!("{moved} bookmark(s) moved to “{name}”"));
                self.reload_all();
            }
            Action::TagSelection(tag) => {
                let tag = tag.trim().to_string();
                if tag.is_empty() {
                    return;
                }
                let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
                let mut tagged = 0;
                for id in &ids {
                    let Some(article) = self.with_service(|service| service.get(id).ok()) else {
                        continue;
                    };
                    if article.meta.tags.iter().any(|existing| existing == &tag) {
                        continue;
                    }
                    let mut tags = article.meta.tags.clone();
                    tags.push(tag.clone());
                    let patch = ArticlePatch {
                        tags: Some(tags),
                        ..ArticlePatch::default()
                    };
                    if self
                        .with_service(|service| service.update(id, patch))
                        .is_ok()
                    {
                        tagged += 1;
                    }
                }
                self.batch_tag.clear();
                self.note(format!("Tag \"{tag}\" added to {tagged} bookmark(s)"));
                self.reload_all();
            }
            Action::FavoriteSelection(favorite) => {
                let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
                for id in &ids {
                    let patch = ArticlePatch {
                        favorite: Some(favorite),
                        ..ArticlePatch::default()
                    };
                    if let Err(err) = self.with_service(|service| service.update(id, patch)) {
                        self.note_error(err);
                    }
                }
                self.note(if favorite {
                    "Marked as favorites"
                } else {
                    "Removed from favorites"
                });
                self.reload_all();
            }
            Action::TrashSelection => {
                let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
                let mut trashed = 0;
                for id in &ids {
                    if self.with_service(|service| service.trash(id)).is_ok() {
                        trashed += 1;
                    }
                }
                self.selected_ids.clear();
                self.anchor = None;
                self.note(format!("{trashed} bookmark(s) moved to trash"));
                self.reload_all();
            }
            Action::AskDeleteBookmarks(ids) => self.confirm = Some(Confirm::DeleteBookmarks(ids)),
            Action::DeleteIds(ids) => self.actions.push(Action::AskDeleteBookmarks(ids)),
            Action::DeleteBookmarks(ids) => {
                let mut removed = 0;
                for id in &ids {
                    if self.with_service(|service| service.delete(id)).is_ok() {
                        removed += 1;
                    }
                }
                self.confirm = None;
                self.selected_ids.clear();
                self.anchor = None;
                if self.selected.as_ref().is_some_and(|id| ids.contains(id)) {
                    self.selected = None;
                    self.reader.clear();
                }
                self.note(format!("{removed} bookmark(s) permanently deleted"));
                self.reload_all();
            }
            Action::Restore(id) => match self.with_service(|service| service.restore(&id)) {
                Ok(_) => {
                    self.note("Bookmark restored");
                    self.reload_all();
                }
                Err(err) => self.note_error(err),
            },
            Action::ToggleFavorite(id) => {
                let result = self.with_service(|service| service.toggle_favorite(&id));
                match result {
                    Ok(article) => {
                        self.note(if article.favorite {
                            "Marked as favorite"
                        } else {
                            "Removed from favorites"
                        });
                        self.after_metadata_change(&id);
                    }
                    Err(err) => self.note_error(err),
                }
            }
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
                            Ok(_) => {
                                self.note(if target == Status::Archived {
                                    "Bookmark archived"
                                } else {
                                    "Bookmark unarchived"
                                });
                                self.after_metadata_change(&id);
                            }
                            Err(err) => self.note_error(err),
                        }
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::Trash(id) => match self.with_service(|service| service.trash(&id)) {
                Ok(_) => {
                    self.note("Bookmark moved to trash");
                    self.selected_ids.remove(&id);
                    self.reload_all();
                }
                Err(err) => self.note_error(err),
            },
            Action::SaveDetail {
                id,
                title,
                description,
                notes,
            } => {
                let patch = ArticlePatch {
                    title: Some(title.trim().to_string()),
                    description: Some(description),
                    notes: Some(notes),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(article) => {
                        self.reader.dirty = false;
                        self.note("Changes saved");
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.reload_summary();
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::ReloadDetail => {
                self.reader = ReaderState::default();
                self.reload_reader_if_clean();
            }
            Action::SetArticleCollection { id, collection } => {
                match self
                    .with_service(|service| service.move_to_collection(&id, collection.as_deref()))
                {
                    Ok(article) => {
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.note("Collection updated");
                        self.reload_all();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::AddTag(id, tag) => {
                let tag = tag.trim().to_string();
                if tag.is_empty() {
                    return;
                }
                let Some(mut article) = self
                    .reader
                    .article
                    .as_ref()
                    .map(|stored| stored.meta.clone())
                else {
                    return;
                };
                if article.tags.iter().any(|existing| existing == &tag) {
                    return;
                }
                article.tags.push(tag);
                let patch = ArticlePatch {
                    tags: Some(article.tags.clone()),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(updated) => {
                        self.reader.tags_draft.clear();
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = updated;
                        }
                        self.reload_summary();
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::RemoveTag(id, tag) => {
                let Some(article) = self
                    .reader
                    .article
                    .as_ref()
                    .map(|stored| stored.meta.clone())
                else {
                    return;
                };
                let mut tags = article.tags;
                tags.retain(|existing| existing != &tag);
                let patch = ArticlePatch {
                    tags: Some(tags),
                    ..ArticlePatch::default()
                };
                match self.with_service(|service| service.update(&id, patch)) {
                    Ok(updated) => {
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = updated;
                        }
                        self.reload_summary();
                        self.reload_hits();
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::SetCoverFromUrl { id, url } => {
                let target = id.clone();
                let url = url.trim().to_string();
                if url.is_empty() {
                    return;
                }
                self.note("Downloading cover…");
                self.spawn(move |service| {
                    let _ = service.set_cover_from_url(&target, &url);
                    Message::Refreshed(service.refresh())
                });
            }
            Action::ClearCover(id) => match self.with_service(|service| service.clear_cover(&id)) {
                Ok(article) => {
                    if let Some(stored) = &mut self.reader.article {
                        stored.meta = article;
                    }
                    self.textures.clear();
                    self.note("Cover removed");
                }
                Err(err) => self.note_error(err),
            },

            Action::AddHighlight {
                article_id,
                text,
                note,
                color,
            } => {
                let highlight = Highlight::new(text.trim(), note.trim(), color);
                match self.with_service(|service| service.add_highlight(&article_id, highlight)) {
                    Ok(article) => {
                        self.reader.highlight_text.clear();
                        self.reader.highlight_note.clear();
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.note("Highlight added");
                        self.reload_summary();
                        self.reload_hits();
                        if self.view == View::Highlights {
                            self.reload_highlights();
                        }
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::StartEditHighlight {
                article_id,
                highlight_id,
            } => {
                let _ = article_id;
                if let Some(stored) = &self.reader.article
                    && let Some(highlight) = stored
                        .meta
                        .highlights
                        .iter()
                        .find(|highlight| highlight.id == highlight_id)
                {
                    self.reader.edit_id = Some(highlight_id);
                    self.reader.edit_text = highlight.text.clone();
                    self.reader.edit_note = highlight.note.clone();
                    self.reader.edit_color = highlight.color;
                }
            }
            Action::UpdateHighlight {
                article_id,
                highlight_id,
                text,
                note,
                color,
            } => {
                let patch = HighlightPatch {
                    text: Some(text.trim().to_string()),
                    note: Some(note.trim().to_string()),
                    color: Some(color),
                    ..HighlightPatch::default()
                };
                match self.with_service(|service| {
                    service.update_highlight(&article_id, &highlight_id, patch)
                }) {
                    Ok(article) => {
                        self.reader.edit_id = None;
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.note("Highlight actualizado");
                        self.reload_summary();
                        self.reload_hits();
                        if self.view == View::Highlights {
                            self.reload_highlights();
                        }
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::CancelEditHighlight => self.reader.edit_id = None,
            Action::AskDeleteHighlight {
                article_id,
                highlight_id,
            } => {
                self.confirm = Some(Confirm::DeleteHighlight {
                    article_id,
                    highlight_id,
                });
            }
            Action::DeleteHighlight {
                article_id,
                highlight_id,
            } => {
                match self
                    .with_service(|service| service.delete_highlight(&article_id, &highlight_id))
                {
                    Ok(article) => {
                        self.confirm = None;
                        if let Some(stored) = &mut self.reader.article {
                            stored.meta = article;
                        }
                        self.note("Highlight borrado");
                        self.reload_summary();
                        self.reload_hits();
                        if self.view == View::Highlights {
                            self.reload_highlights();
                        }
                    }
                    Err(err) => self.note_error(err),
                }
            }
            Action::SetHighlightQuery(query) => {
                self.highlight_query = query;
                self.reload_highlights();
            }

            Action::AskEmptyTrash => self.confirm = Some(Confirm::EmptyTrash),
            Action::EmptyTrash => match self.with_service(|service| service.empty_trash()) {
                Ok(removed) => {
                    self.confirm = None;
                    self.selected = None;
                    self.selected_ids.clear();
                    self.reader.clear();
                    self.note(format!("Trash emptied: {removed} bookmark(s) deleted"));
                    self.reload_all();
                }
                Err(err) => self.note_error(err),
            },
            Action::Confirm => self.confirm_confirmed(),
            Action::CancelConfirm => self.confirm = None,

            Action::OpenUrl(url) => open_external(&url),
            Action::CopyText(text) => {
                self.note("Text copied to the clipboard");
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
                    self.note(format!("Index rebuilt: {count} items"));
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
                self.add_collection = match self.view {
                    View::Collection(ref id) => Some(id.clone()),
                    _ => None,
                };
            }
            Action::CloseSettings => {
                self.show_settings = false;
                self.settings_message = None;
            }
            Action::CloseOnboarding => {
                self.show_onboarding = false;
            }
            Action::LoadSampleLibrary => {
                self.load_sample_library();
                self.show_onboarding = false;
            }
            Action::AddArticle {
                url,
                title,
                tags,
                notes,
                description,
                collection_id,
                favorite,
            } => {
                if url.trim().is_empty() {
                    self.add_message = Some(("Type a URL".to_string(), true));
                    return;
                }
                let request = SaveRequest {
                    url,
                    title: (!title.trim().is_empty()).then(|| title.trim().to_string()),
                    tags,
                    notes,
                    description: (!description.trim().is_empty()).then_some(description),
                    collection_id,
                    favorite,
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
                self.note("Importing…");
            }
            Action::Backup(path) => {
                self.spawn(move |service| Message::Exported(service.backup_library(Some(&path))));
                self.note("Creando copia de seguridad…");
            }
            Action::RestoreBackup(path) => {
                self.spawn(move |service| Message::Imported(service.restore_backup(&path)));
                self.note("Restaurando copia de seguridad…");
            }
            Action::ImportBookmarks(path) => {
                self.spawn(move |service| Message::Imported(service.import_bookmarks(&path)));
                self.note("Importing bookmarks…");
            }
            Action::ImportBrowser(path) => {
                self.spawn(move |service| Message::BrowserImported(service.import_browser(&path)));
                self.note("Importing browser bookmarks…");
            }
            Action::RefreshProfiles => {
                self.profiles = self.with_service(|service| service.browser_profiles());
                self.note(format!("{} browser profiles found", self.profiles.len()));
            }
            Action::ImportRaindrop(path) => {
                self.spawn(move |service| Message::Imported(service.import_raindrop(&path, false)));
                self.note("Importing from Raindrop…");
            }
            Action::ExportRaindropJson(path) => {
                self.spawn(move |service| Message::Exported(service.export_raindrop_json(&path)));
                self.note("Exportando JSON de Raindrop…");
            }
            Action::ExportRaindropCsv(path) => {
                self.spawn(move |service| Message::Exported(service.export_raindrop_csv(&path)));
                self.note("Exportando CSV de Raindrop…");
            }
            Action::ExportRaindropTxt(path) => {
                self.spawn(move |service| Message::Exported(service.export_raindrop_txt(&path)));
                self.note("Exportando TXT de Raindrop…");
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
                self.note("Library reloaded from files");
            }

            Action::OpenDuplicates => {
                self.duplicates = Some(self.with_service(|service| service.duplicate_report(40)));
                self.organize_plan = Some(self.with_service(|service| service.organize_plan()));
                self.show_duplicates = true;
            }
            Action::CloseDuplicates => self.show_duplicates = false,
            Action::OrganizeRules => match self
                .with_service(|service| service.organize_apply(false))
            {
                Ok(applied) => {
                    self.note(format!(
                        "Organization applied: {} bookmarks moved",
                        applied.moved
                    ));
                    self.reload_all();
                    self.duplicates =
                        Some(self.with_service(|service| service.duplicate_report(40)));
                    self.organize_plan = Some(self.with_service(|service| service.organize_plan()));
                }
                Err(err) => self.note_error(err),
            },
            Action::OpenAi => {
                if !self.config.ai.is_ready() {
                    self.show_settings = true;
                    self.settings_tab = SettingsTab::Ai;
                    self.settings_message = Some((
                        "Configure the provider, key and model to use the assistant.".to_string(),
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
                        dewdrop_core::ai::AiClient::new(service.settings().ai.clone())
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

            Action::ToggleShortcuts => self.shortcuts_open = !self.shortcuts_open,
            Action::CloseShortcuts => self.shortcuts_open = false,
            Action::OpenCoverDialog(id) => {
                self.cover_target = Some(id);
                self.cover_url.clear();
            }
            Action::CloseCoverDialog => self.cover_target = None,
        }
    }

    fn confirm_confirmed(&mut self) {
        let Some(confirm) = self.confirm.clone() else {
            return;
        };
        match confirm {
            Confirm::DeleteBookmarks(ids) => self.actions.push(Action::DeleteBookmarks(ids)),
            Confirm::DeleteCollection(id) => {
                match self.with_service(|service| service.delete_collection(&id, false)) {
                    Ok(report) => {
                        self.confirm = None;
                        if self.view == View::Collection(id.clone()) {
                            self.view = View::All;
                        }
                        self.note(format!(
                            "Collection deleted: {} subcollection(s), {} bookmarks moved to Unsorted",
                            report.removed, report.moved_to_unsorted
                        ));
                        self.reload_all();
                    }
                    Err(err) => {
                        self.confirm = None;
                        self.note_error(err);
                    }
                }
            }
            Confirm::EmptyTrash => self.actions.push(Action::EmptyTrash),
            Confirm::DeleteHighlight {
                article_id,
                highlight_id,
            } => self.actions.push(Action::DeleteHighlight {
                article_id,
                highlight_id,
            }),
        }
    }

    fn set_view(&mut self, view: View) {
        if self.view == view {
            return;
        }
        self.view = view;
        self.page = 1;
        self.selected_ids.clear();
        self.anchor = None;
        if let View::Collection(id) = self.view.clone() {
            if let Some(collection) = self.collections.get(&id) {
                self.view_mode = ViewMode::from_collection(collection.view);
            }
            let mut cursor = Some(id);
            while let Some(current) = cursor {
                self.expanded.insert(current.clone());
                cursor = self
                    .collections
                    .get(&current)
                    .and_then(|collection| collection.parent_id.clone());
            }
        }
        if self.view == View::Highlights {
            self.reload_highlights();
        }
        self.reload_hits();
        self.focus_first_hit();
    }

    fn reorder_collection(&mut self, id: &str, delta: i8) {
        let Some(collection) = self.collections.get(id).cloned() else {
            return;
        };
        let parent = collection.parent_id.clone();
        let mut siblings: Vec<Collection> = self
            .collections
            .children(parent.as_deref())
            .into_iter()
            .cloned()
            .collect();
        let Some(index) = siblings.iter().position(|sibling| sibling.id == id) else {
            return;
        };
        let target = index as isize + isize::from(delta);
        if target < 0 || target >= siblings.len() as isize {
            return;
        }
        siblings.swap(index, target as usize);
        let ordered: Vec<String> = siblings.iter().map(|sibling| sibling.id.clone()).collect();
        match self.with_service(|service| service.reorder_collections(parent.as_deref(), &ordered))
        {
            Ok(()) => self.reload_collections(),
            Err(err) => self.note_error(err),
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
                self.settings_message = Some(("Settings saved".to_string(), false));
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
        match dewdrop_server::spawn(state.clone(), &self.config.api.host, self.config.api.port) {
            Ok(server) => {
                self.api_info = state.info().clone();
                self.server = Some(server);
                self.api_error = None;
                self.settings_message = Some((
                    format!("API listening on {}", self.api_info.base_url),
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
                                    "Saved link \"{title}\" without extracted content"
                                ));
                            } else if outcome.already_existed {
                                self.note(format!("“{title}” updated"));
                            } else {
                                self.note(format!("“{title}” saved"));
                            }
                            self.add_open = false;
                            self.add_url.clear();
                            self.add_title.clear();
                            self.add_tags.clear();
                            self.add_notes.clear();
                            self.add_description.clear();
                            self.add_favorite = false;
                            self.reload_all();
                            self.select_only(&id);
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
                        Ok(true) => {
                            self.textures.clear();
                            self.reload_all();
                        }
                        Ok(false) => {}
                        Err(err) => self.note_error(err),
                    }
                }
                Message::Exported(result) => match result {
                    Ok(summary) => self.note(format!(
                        "Exported {} items to {}",
                        summary.articles,
                        summary.destination.display()
                    )),
                    Err(err) => self.note_error(err),
                },
                Message::Imported(result) => match result {
                    Ok(summary) => {
                        let mut parts = vec![format!("{} bookmarks", summary.imported)];
                        if summary.collections > 0 {
                            parts.push(format!("{} collections", summary.collections));
                        }
                        if summary.highlights > 0 {
                            parts.push(format!("{} highlights", summary.highlights));
                        }
                        self.note(format!(
                            "Importado: {} ({} omitidos)",
                            parts.join(", "),
                            summary.skipped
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
                                "AI applied: {} bookmarks ({} collections, {} tags)",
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
                                Some((format!("Model replied: {reply}"), false));
                        }
                        Err(err) => self.ai_error = Some(err.to_string()),
                    }
                }
                Message::BrowserImported(result) => match result {
                    Ok(summary) => {
                        self.note(format!(
                            "Imported {} bookmarks ({} already existed)",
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
        let modal_open = self.add_open
            || self.show_settings
            || self.show_onboarding
            || self.show_duplicates
            || self.show_ai
            || self.confirm.is_some()
            || self.collection_dialog.is_some()
            || self.shortcuts_open;
        let mut focus_search = false;
        let mut open_add = false;
        let mut open_settings = false;
        let mut open_help = false;
        let mut sync = false;
        let mut escape = false;
        let mut next = false;
        let mut previous = false;
        let mut open_url = false;
        let mut select_all = false;
        let mut toggle_select = false;
        let mut toggle_favorite = false;
        let mut toggle_sidebar = false;
        let mut edit = false;
        let mut trash = false;
        let mut save = false;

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
            if command && input.key_pressed(Key::S) {
                save = true;
            }
            if command && input.key_pressed(Key::A) && !typing {
                select_all = true;
            }
            if command && input.key_pressed(Key::B) && !typing {
                toggle_sidebar = true;
            }
            if input.key_pressed(Key::Escape) {
                escape = true;
            }
            if !typing
                && (input.key_pressed(Key::Questionmark)
                    || (input.modifiers.shift && input.key_pressed(Key::Slash)))
            {
                open_help = true;
            }
            if !typing && !command && !modal_open {
                if input.key_pressed(Key::J) {
                    next = true;
                }
                if input.key_pressed(Key::K) {
                    previous = true;
                }
                if input.key_pressed(Key::Enter) {
                    open_url = true;
                }
                if input.key_pressed(Key::Slash) {
                    focus_search = true;
                }
                if input.key_pressed(Key::X) {
                    toggle_select = true;
                }
                if input.key_pressed(Key::F) {
                    toggle_favorite = true;
                }
                if input.key_pressed(Key::E) {
                    edit = true;
                }
                if input.key_pressed(Key::Delete) || input.key_pressed(Key::Backspace) {
                    trash = true;
                }
            }
        });

        if focus_search {
            self.focus_search = true;
        }
        if open_add && !modal_open {
            self.actions.push(Action::OpenAdd);
        }
        if open_settings && !modal_open {
            self.actions.push(Action::OpenSettings);
        }
        if open_help {
            self.actions.push(Action::ToggleShortcuts);
        }
        if sync && !typing {
            self.actions.push(Action::Sync);
        }
        if save {
            self.save_detail_from_editor();
        }
        if select_all {
            self.actions.push(Action::SelectAll);
        }
        if toggle_sidebar {
            self.actions.push(Action::ToggleSidebar);
        }
        if toggle_select && let Some(id) = self.selected.clone() {
            self.actions.push(Action::ToggleSelect(id));
        }
        if toggle_favorite && let Some(id) = self.selected.clone() {
            self.actions.push(Action::ToggleFavorite(id));
        }
        if edit && self.selected.is_some() {
            self.show_details = true;
            self.reader.focus_title = true;
        }
        if trash
            && !typing
            && !modal_open
            && let Some(id) = self.selected.clone()
        {
            if self.view.is_trash() {
                self.confirm = Some(Confirm::DeleteBookmarks(vec![id]));
            } else {
                self.actions.push(Action::Trash(id));
            }
        }
        if escape {
            if self.shortcuts_open {
                self.actions.push(Action::CloseShortcuts);
            } else if self.cover_target.is_some() {
                self.actions.push(Action::CloseCoverDialog);
            } else if self.collection_dialog.is_some() {
                self.actions.push(Action::CloseCollectionDialog);
            } else if self.confirm.is_some() {
                self.actions.push(Action::CancelConfirm);
            } else if self.add_open {
                self.actions.push(Action::CloseAdd);
            } else if self.show_settings {
                self.actions.push(Action::CloseSettings);
            } else if self.show_onboarding {
                self.actions.push(Action::CloseOnboarding);
            } else if !self.query.is_empty() {
                self.query.clear();
                self.page = 1;
                self.reload_hits();
            } else if !self.selected_ids.is_empty() {
                self.actions.push(Action::ClearSelection);
            }
        }
        if next || previous {
            self.step_selection(if next { 1 } else { -1 });
        }
        if open_url
            && let Some(id) = self.selected.clone()
            && let Some(hit) = self.hits.iter().find(|hit| hit.id == id)
        {
            self.actions.push(Action::OpenUrl(hit.url.clone()));
        }
        if self
            .search_edited_at
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(150))
        {
            self.search_edited_at = None;
            self.page = 1;
            self.reload_hits();
            self.focus_first_hit();
        }
        if let Some(at) = self.search_edited_at {
            ctx.request_repaint_after(Duration::from_millis(150).saturating_sub(at.elapsed()));
        }
    }

    fn save_detail_from_editor(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let Some(article) = self.reader.article.as_ref() else {
            return;
        };
        if self.reader.title == article.meta.title
            && self.reader.description == article.meta.description
            && self.reader.notes == article.meta.notes
        {
            return;
        }
        let (title, description, notes) = (
            self.reader.title.clone(),
            self.reader.description.clone(),
            self.reader.notes.clone(),
        );
        self.actions.push(Action::SaveDetail {
            id,
            title,
            description,
            notes,
        });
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
            self.select_only(&id);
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
                eprintln!("could not save the screenshot: {err}");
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

impl eframe::App for DewdropApp {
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
        let paper_alt = self.look.palette.paper_alt;

        egui::TopBottomPanel::bottom("status")
            .exact_height(30.0)
            .frame(
                egui::Frame::NONE
                    .fill(paper_alt)
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui::status_bar(ui, self);
            });

        let sidebar = egui::SidePanel::left("sidebar")
            .resizable(true)
            .default_width(self.config.ui.sidebar_width)
            .width_range(dewdrop_core::config::UiConfig::SIDEBAR_RANGE)
            .frame(
                egui::Frame::NONE
                    .fill(paper_alt)
                    .inner_margin(egui::Margin::symmetric(12, 12)),
            )
            .show_animated(ctx, self.sidebar_open, |ui| {
                ui::sidebar(ui, self);
            });
        if let Some(sidebar) = sidebar {
            self.config.ui.sidebar_width = sidebar.response.rect.width().max(1.0);
        }

        if self.show_details && self.selected.is_some() {
            let details = egui::SidePanel::right("details")
                .resizable(true)
                .default_width(self.config.ui.details_width)
                .width_range(dewdrop_core::config::UiConfig::DETAILS_RANGE)
                .frame(
                    egui::Frame::NONE
                        .fill(paper)
                        .inner_margin(egui::Margin::symmetric(0, 0)),
                )
                .show(ctx, |ui| {
                    ui::details(ui, self);
                });
            self.config.ui.details_width = details.response.rect.width().max(1.0);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(paper))
            .show(ctx, |ui| {
                if self.view == View::Highlights {
                    ui::highlights_page(ui, self);
                } else {
                    ui::content(ui, self);
                }
            });

        ui::dialogs(ctx, self);

        if self.screenshot.is_some()
            || self.pending_screenshot_path.is_some()
            || self.close_at_frame.is_some()
        {
            // Screenshot mode must advance frames even when the UI is idle.
            ctx.request_repaint();
        }
        if self.jobs > 0 {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if self.status_line.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.config.ui.sidebar_open = self.sidebar_open;
        if let Err(err) = self.config.save_to(&self.config_path) {
            log::warn!("could not save the UI preferences: {err}");
        }
    }
}

// -- helpers used by the UI modules -----------------------------------------

impl DewdropApp {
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

    pub(crate) fn stats(&self) -> &LibraryStats {
        &self.stats
    }

    pub(crate) fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub(crate) fn query_mut(&mut self) -> &mut String {
        &mut self.query
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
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

    pub(crate) fn browser_profiles(&self) -> &[dewdrop_core::browser_bookmarks::Profile] {
        &self.profiles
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

    pub(crate) fn push(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub(crate) fn set_query(&mut self, query: String) {
        self.query = query;
        self.search_edited_at = Some(Instant::now());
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

    pub(crate) fn data_path_mut(&mut self) -> &mut String {
        &mut self.data_path
    }

    pub(crate) fn article_dir(&self, id: &str) -> Option<PathBuf> {
        self.with_service(|service| service.library().article_dir(id).ok())
    }

    /// Count of a collection id from the sidebar counters.
    pub(crate) fn collection_count(&self, id: &str) -> usize {
        self.collection_counts
            .iter()
            .find(|count| count.id == id)
            .map_or(0, |count| count.total)
    }

    /// Texture for a stored cover or favicon; decoded once and cached.
    pub(crate) fn asset_texture(&mut self, ctx: &Context, relative: &str) -> Option<TextureHandle> {
        if let Some(cached) = self.textures.get(relative) {
            return cached.clone();
        }
        let root = self.with_service(|service| service.library().root().to_path_buf());
        let path = root.join(relative);
        let texture = std::fs::read(&path).ok().and_then(|bytes| {
            let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let pixels = image.into_raw();
            let color = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
            Some(ctx.load_texture(
                format!("asset:{relative}"),
                color,
                egui::TextureOptions::LINEAR,
            ))
        });
        self.textures.insert(relative.to_string(), texture.clone());
        texture
    }

    /// Total shown next to the current view title.
    pub(crate) fn view_count(&self) -> usize {
        match &self.view {
            View::All => self.stats.articles.saturating_sub(self.stats.trashed),
            View::Unsorted => self.stats.unsorted,
            View::Favorites => self.stats.favorites,
            View::Highlights => self.stats.highlights,
            View::Trash => self.stats.trashed,
            View::Collection(id) => self.collection_count(id),
            View::Tag(tag) => self
                .tags
                .iter()
                .find(|entry| &entry.tag == tag)
                .map_or(0, |entry| entry.count),
            View::Domain(_) => self.hits.len(),
        }
    }

    pub(crate) fn view_title(&self) -> String {
        match &self.view {
            View::Collection(id) => self
                .collections
                .path(id)
                .unwrap_or_else(|_| "Collection".to_string()),
            View::Tag(tag) => format!("#{tag}"),
            View::Domain(domain) => domain.clone(),
            other => other.label(),
        }
    }
}

/// Small helper so the create-collection branch can run a second service call
/// without borrowing `self` twice.
fn service_update_color(
    service: &mut Arc<Mutex<Service>>,
    id: &str,
    patch: CollectionPatch,
) -> dewdrop_core::Result<Collection> {
    let mut guard = service
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.update_collection(id, patch)
}

fn config_data_path(config: &AppConfig) -> String {
    let parent = config
        .library_path()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    parent
        .join("dewdrop-export.json")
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
        log::warn!("could not open {url}: {err}");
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
        log::warn!("could not open {}: {err}", path.display());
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
    fn view_labels_are_stable() {
        assert_eq!(View::All.label(), "All");
        assert_eq!(View::Unsorted.label(), "Unsorted");
        assert_eq!(View::Favorites.label(), "Favorites");
        assert_eq!(View::Tag("rust".into()).label(), "#rust");
        assert!(View::Trash.is_trash());
        assert!(!View::All.is_trash());
    }

    #[test]
    fn view_modes_map_to_collection_views() {
        assert_eq!(ViewMode::List.to_collection(), CollectionView::List);
        assert_eq!(ViewMode::Simple.to_collection(), CollectionView::Simple);
        assert_eq!(ViewMode::Grid.to_collection(), CollectionView::Grid);
        assert_eq!(
            ViewMode::from_collection(CollectionView::Masonry),
            ViewMode::Grid
        );
    }

    #[test]
    fn sort_keys_have_unique_labels() {
        let mut seen = Vec::new();
        for key in SortKey::ALL {
            assert!(!seen.contains(&key.label()));
            seen.push(key.label());
        }
    }
}
