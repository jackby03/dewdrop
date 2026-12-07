//! `pocket` — command line interface for Open Pocket.
//!
//! Everything the desktop app can do is available here: it is the same
//! [`pocket_core::service::Service`]. Useful for scripting, for headless servers
//! (the API without a GUI) and for the end-to-end verification scripts.

use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow};
use clap::{Parser, Subcommand, ValueEnum};
use pocket_core::VERSION;
use pocket_core::collections::{CollectionPatch, CollectionView, TRASH_ID, UNSORTED_ID};
use pocket_core::config::{AppConfig, SyncProvider};
use pocket_core::highlights::{Highlight, HighlightColor};
use pocket_core::index::SearchQuery;
use pocket_core::model::Status;
use pocket_core::service::{ArticlePatch, SaveRequest, Service};

#[derive(Debug, Parser)]
#[command(
    name = "pocket",
    version = VERSION,
    about = "Dewdrop: local-first bookmark & read-it-later manager",
    long_about = "Manage your Dewdrop library from the terminal.\n\
                  Your library is plain files on disk: if you uninstall this program, your bookmarks stay right there."
)]
struct Cli {
    /// Alternative configuration file.
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Alternative library path (overrides configuration).
    #[arg(long, global = true)]
    library: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Save a URL (fetches, extracts, and writes the bookmark).
    Add {
        /// URL or domain (`example.com/article`).
        url: String,
        /// Manual title (defaults to page title).
        #[arg(long)]
        title: Option<String>,
        /// Comma-separated tags.
        #[arg(long, value_delimiter = ',')]
        tag: Vec<String>,
        /// Personal note.
        #[arg(long)]
        notes: Option<String>,
        /// Folder (for example "Work/Clients").
        #[arg(long)]
        folder: Option<String>,
        /// Local HTML file instead of fetching (useful offline).
        #[arg(long)]
        html: Option<PathBuf>,
        /// Mark as favorite.
        #[arg(long)]
        favorite: bool,
        /// Do not use the network for this operation.
        #[arg(long)]
        offline: bool,
        /// Also download the article text (by default only the link is saved).
        #[arg(long)]
        fetch: bool,
        /// JSON output.
        #[arg(long)]
        json: bool,
    },

    /// List the library, with optional filters.
    List {
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        tag: Option<String>,
        /// Folder (includes subfolders).
        #[arg(long)]
        folder: Option<String>,
        /// Exact domain (for example github.com).
        #[arg(long)]
        domain: Option<String>,
        /// Only bookmarks without a folder.
        #[arg(long)]
        unfiled: bool,
        #[arg(long, value_enum)]
        status: Option<StatusArg>,
        /// Include archived bookmarks.
        #[arg(long)]
        include_archived: bool,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Search across title, text, URL, notes, and tags.
    Search {
        query: String,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Show a bookmark (metadata and content).
    Show {
        id: String,
        /// Print only the Markdown content.
        #[arg(long)]
        content: bool,
    },

    /// Change the reading status.
    Status { id: String, status: StatusArg },

    /// Replace the tags of a bookmark.
    Tag {
        id: String,
        /// Comma-separated tags.
        #[arg(value_delimiter = ',')]
        tags: Vec<String>,
    },

    /// Replace the notes of a bookmark.
    Note { id: String, notes: String },

    /// Mark or unmark as favorite.
    Favorite {
        id: String,
        #[arg(long)]
        off: bool,
    },

    /// Delete a bookmark.
    Delete {
        id: String,
        #[arg(long)]
        force: bool,
    },

    /// List folders with their bookmark counts.
    Folders {
        #[arg(long)]
        json: bool,
    },

    /// Move a bookmark to a folder (empty path = unfiled).
    Folder { id: String, path: String },

    /// List the collection tree with its counts.
    Collections {
        #[arg(long)]
        json: bool,
    },

    /// Create a collection.
    CollectionAdd {
        title: String,
        /// Parent collection ID (defaults to root).
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        icon: Option<String>,
        #[arg(long)]
        color: Option<String>,
        /// View: list, simple, grid, or masonry.
        #[arg(long)]
        view: Option<String>,
    },

    /// Rename, move, or update a collection's appearance.
    CollectionUpdate {
        id: String,
        #[arg(long)]
        title: Option<String>,
        /// New parent; `root` for root level.
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        icon: Option<String>,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        view: Option<String>,
    },

    /// Delete a collection and its descendants.
    CollectionDelete {
        id: String,
        /// Move bookmarks to Trash instead of Unsorted.
        #[arg(long)]
        trash: bool,
    },

    /// Move a bookmark to a collection (`-1` = Unsorted).
    Move {
        id: String,
        #[arg(allow_hyphen_values = true)]
        collection: String,
    },

    /// List Trash, empty it, or restore a bookmark.
    Trash {
        #[arg(long)]
        empty: bool,
        #[arg(long)]
        restore: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// List the global highlights page.
    Highlights {
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Add a highlight to a bookmark.
    HighlightAdd {
        id: String,
        text: String,
        #[arg(long)]
        note: Option<String>,
        /// yellow, red, green, blue, purple, pink, or orange.
        #[arg(long)]
        color: Option<String>,
    },

    /// Delete a highlight by its ID.
    HighlightDelete { id: String },

    /// Organize folders with deterministic rules and detect duplicates.
    Organize {
        /// Apply changes (without this flag, only shows the proposal).
        #[arg(long)]
        apply: bool,
        /// Remove exact duplicates when applying.
        #[arg(long)]
        dedupe: bool,
        #[arg(long)]
        json: bool,
    },

    /// Create folders from the first tag of unfiled bookmarks.
    Autofolder {
        /// Apply changes (without this flag, only shows the proposal).
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        json: bool,
    },

    /// Report on duplicates and repeated sites.
    Duplicates {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// AI assistant for organizing bookmarks.
    Ai {
        #[command(subcommand)]
        command: AiCommand,
    },

    /// List tags in use.
    Tags {
        #[arg(long)]
        json: bool,
    },

    /// Summary of the library, configuration, and Git.
    Info {
        #[arg(long)]
        json: bool,
    },

    /// Rebuild the search index from files on disk.
    Reindex,

    /// Import bookmarks from Chrome, Edge, or Brave (or a Bookmarks file).
    ImportBrowser {
        /// Browser: `chrome`, `edge`, `brave`, `chromium`.
        #[arg(long)]
        browser: Option<String>,
        /// Specific `Bookmarks` file.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Import all detected profiles.
        #[arg(long)]
        all: bool,
        /// Only list detected profiles.
        #[arg(long)]
        list: bool,
        #[arg(long)]
        json: bool,
    },

    /// Import a JSON backup, exported folder, or HTML bookmarks.
    Import {
        path: PathBuf,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },

    /// Export bookmarks (HTML for Chrome, Edge, Brave, or Firefox).
    Export {
        path: PathBuf,
        #[arg(long, value_enum, default_value_t = ExportFormat::Auto)]
        format: ExportFormat,
        #[arg(long)]
        include_html: bool,
        #[arg(long)]
        json: bool,
    },

    /// Create a full backup of the library.
    Backup {
        /// Destination path (defaults to `.open-pocket/backups/library-<UTC>`).
        destination: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },

    /// Restore a full backup of the library.
    Restore {
        /// Backup directory to restore from.
        source: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Sync with the configured Git repository.
    Sync {
        /// Only show status, without touching the network.
        #[arg(long)]
        status: bool,
    },

    /// Start only the local API server (without GUI).
    Serve {
        #[arg(long, default_value_t = pocket_server::DEFAULT_PORT)]
        port: u16,
        /// Print the token and URL on startup.
        #[arg(long)]
        print_token: bool,
        /// Do not start the server: only validate the configuration.
        #[arg(long)]
        check: bool,
    },

    /// Show or rotate the local API token.
    Token {
        #[arg(long)]
        rotate: bool,
        #[arg(long)]
        print: bool,
    },

    /// Configure the Git remote (GitHub, GitLab, or any repo).
    Remote {
        /// Remote URL. Omit `--clear` to set it.
        url: Option<String>,
        #[arg(long)]
        clear: bool,
        /// Branch to track.
        #[arg(long)]
        branch: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum AiCommand {
    /// Show or update the AI configuration.
    Config {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        enable: bool,
        #[arg(long)]
        disable: bool,
        #[arg(long)]
        json: bool,
    },
    /// List available models from the configured service.
    Models {
        #[arg(long)]
        json: bool,
    },
    /// Ask the model to propose folders, tags, and duplicates.
    Organize {
        /// Maximum number of bookmarks to send.
        #[arg(long, default_value_t = 40)]
        limit: usize,
        /// Only bookmarks that do not have a folder yet.
        #[arg(long)]
        unorganised: bool,
        /// Apply the plan without asking for confirmation (intended for scripts).
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StatusArg {
    Unread,
    Read,
    Archived,
}

impl From<StatusArg> for Status {
    fn from(value: StatusArg) -> Self {
        match value {
            StatusArg::Unread => Status::Unread,
            StatusArg::Read => Status::Read,
            StatusArg::Archived => Status::Archived,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ExportFormat {
    Auto,
    Json,
    Folder,
    Bookmarks,
}

fn main() {
    // Clap's generated parser for the full command set needs more than the
    // 1 MiB default stack of a Windows debug binary. Release builds fit, but
    // `cargo run -p pocket-cli` must keep working too.
    let worker = std::thread::Builder::new()
        .name("pocket-cli".to_string())
        .stack_size(8 * 1024 * 1024)
        .spawn(run_cli)
        .expect("no se pudo crear el hilo del CLI");
    if let Err(payload) = worker.join() {
        std::panic::resume_unwind(payload);
    }
}

fn run_cli() {
    let cli = Cli::parse();
    if let Err(error) = run(cli) {
        // `{error:#}` prints the whole context chain: "no se pudo abrir la
        // biblioteca: error de entrada/salida en …: acceso denegado".
        eprintln!("[error] {error:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    let config_path = cli
        .config
        .clone()
        .or_else(|| std::env::var_os("OPEN_POCKET_CONFIG").map(PathBuf::from))
        .unwrap_or_else(AppConfig::default_path);

    let mut settings = AppConfig::load_or_create(&config_path)
        .with_context(|| format!("could not read configuration {}", config_path.display()))?;
    if let Some(library) = &cli.library {
        settings.library_dir = library.clone();
    }
    settings.validate()?;

    match cli.command {
        Command::Token { rotate, print } => {
            if rotate {
                settings.rotate_token();
            }
            settings.save_to(&config_path)?;
            if print || rotate {
                println!("{}", settings.api.token);
            } else {
                println!(
                    "token: {} (use --print to view the full token or --rotate to change it)",
                    mask(&settings.api.token)
                );
            }
            Ok(())
        }

        Command::Remote { url, clear, branch } => {
            if clear {
                settings.sync.remote = None;
                println!("Remote removed. Your local library is untouched.");
            } else if let Some(url) = url {
                pocket_core::config::validate_remote(&url)?;
                let url = pocket_core::config::normalize_remote(&url);
                settings.sync.provider = SyncProvider::detect(&url);
                settings.sync.remote = Some(url.clone());
                println!(
                    "Remote configured: {url} ({})",
                    settings.sync.provider.label()
                );
                println!(
                    "Credentials: Dewdrop does not store them. Git will use your \
                     credential manager or SSH key."
                );
            }
            if let Some(branch) = branch {
                settings.sync.branch = branch;
            }
            settings.save_to(&config_path)?;
            Ok(())
        }

        Command::Serve {
            port,
            print_token,
            check,
        } => serve(settings, port, print_token, check),

        command => {
            let mut service =
                Service::open(settings.clone()).with_context(|| "could not open the library")?;
            handle(&mut service, command, &config_path)
        }
    }
}

fn handle(service: &mut Service, command: Command, config_path: &Path) -> anyhow::Result<()> {
    match command {
        Command::Add {
            url,
            title,
            tag,
            notes,
            folder,
            html,
            favorite,
            offline,
            fetch,
            json,
        } => {
            let html = match html {
                Some(path) => Some(
                    std::fs::read_to_string(&path)
                        .with_context(|| format!("no se pudo leer {}", path.display()))?,
                ),
                None => None,
            };
            if offline {
                service.settings_mut().network.offline = true;
            }
            if fetch {
                service.settings_mut().network.fetch_content = true;
            }
            let outcome = service.save(SaveRequest {
                url,
                title,
                html,
                selection: None,
                tags: pocket_core::service::parse_tag_input(&tag.join(",")),
                notes: notes.unwrap_or_default(),
                favorite,
                ..SaveRequest::default()
            })?;
            if let Some(folder) = folder.clone() {
                service.update(
                    &outcome.article.id,
                    ArticlePatch {
                        folder: Some(folder),
                        ..ArticlePatch::default()
                    },
                )?;
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "id": outcome.article.id,
                        "title": outcome.article.display_title(),
                        "url": outcome.article.url,
                        "status": outcome.article.status.as_str(),
                        "tags": outcome.article.tags,
                        "wordCount": outcome.article.word_count,
                        "readingMinutes": outcome.article.reading_minutes,
                        "alreadyExisted": outcome.already_existed,
                        "extractionFailed": outcome.extraction_error.is_some(),
                        "extractionError": outcome.extraction_error,
                    }))?
                );
            } else {
                println!("Guardado: {}", outcome.article.display_title());
                println!("  id:      {}", outcome.article.id);
                println!("  url:     {}", outcome.article.url);
                if let Some(error) = &outcome.extraction_error {
                    println!("  aviso:   no se pudo extraer el contenido ({error})");
                }
                if outcome.already_existed {
                    println!("  nota:    ya estaba en la biblioteca, se ha actualizado");
                }
            }
            Ok(())
        }

        Command::List {
            query,
            tag,
            folder,
            domain,
            unfiled,
            status,
            include_archived,
            limit,
            json,
        } => {
            let hits = service.search(&SearchQuery {
                text: query.unwrap_or_default(),
                tags: tag.into_iter().collect(),
                folder,
                domain,
                unfiled,
                status: status.map(Status::from),
                favorite: None,
                hide_archived: !include_archived,
                limit,
                ..SearchQuery::default()
            });
            print_hits(&hits, json)
        }

        Command::Search {
            query,
            tag,
            limit,
            json,
        } => {
            let hits = service.search(&SearchQuery {
                text: query,
                tags: tag.into_iter().collect(),
                folder: None,
                domain: None,
                unfiled: false,
                status: None,
                favorite: None,
                hide_archived: false,
                limit,
                ..SearchQuery::default()
            });
            print_hits(&hits, json)
        }

        Command::Show { id, content } => {
            let stored = service.get(&id)?;
            if content {
                print!("{}", stored.content);
            } else {
                println!("{}", stored.meta.display_title());
                println!("  id:        {}", stored.meta.id);
                println!("  url:       {}", stored.meta.url);
                println!("  status:    {}", stored.meta.status.label());
                println!(
                    "  favorite:  {}",
                    if stored.meta.favorite { "yes" } else { "no" }
                );
                println!("  saved:     {}", stored.meta.saved_at);
                if let Some(author) = &stored.meta.author {
                    println!("  author:    {author}");
                }
                if !stored.meta.tags.is_empty() {
                    println!("  tags:      {}", stored.meta.tags.join(", "));
                }
                if !stored.meta.notes.is_empty() {
                    println!("  notes:     {}", stored.meta.notes);
                }
                println!(
                    "  reading:   {} words (~{} min)",
                    stored.meta.word_count.unwrap_or(0),
                    stored.meta.reading_minutes.unwrap_or(0)
                );
                if stored.meta.sync_excluded {
                    println!("  sync:      excluded");
                }
                println!();
                print!("{}", stored.content);
            }
            Ok(())
        }

        Command::Status { id, status } => {
            let article = service.set_status(&id, status.into())?;
            println!("{} → {}", article.display_title(), article.status.label());
            Ok(())
        }

        Command::Tag { id, tags } => {
            let normalized = pocket_core::service::parse_tag_input(&tags.join(","));
            let article = service.update(
                &id,
                ArticlePatch {
                    tags: Some(normalized.clone()),
                    ..ArticlePatch::default()
                },
            )?;
            println!("{}: {}", article.display_title(), normalized.join(", "));
            Ok(())
        }

        Command::Note { id, notes } => {
            let article = service.update(
                &id,
                ArticlePatch {
                    notes: Some(notes),
                    ..ArticlePatch::default()
                },
            )?;
            println!("Notes updated: {}", article.display_title());
            Ok(())
        }

        Command::Favorite { id, off } => {
            let article = if off {
                service.update(
                    &id,
                    ArticlePatch {
                        favorite: Some(false),
                        ..ArticlePatch::default()
                    },
                )?
            } else {
                service.toggle_favorite(&id)?
            };
            println!(
                "{}: favorite = {}",
                article.display_title(),
                article.favorite
            );
            Ok(())
        }

        Command::Delete { id, force } => {
            if !force {
                let article = service.get(&id)?.meta;
                return Err(anyhow!(
                    "to delete «{}» add --force (cannot be undone)",
                    article.display_title()
                ));
            }
            service.delete(&id)?;
            println!("Deleted {id}");
            Ok(())
        }

        Command::Folders { json } => {
            let folders = service.folders();
            let unfiled = service.unfiled_count();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "folders": folders
                            .iter()
                            .map(|folder| serde_json::json!({ "path": folder.path, "count": folder.count }))
                            .collect::<Vec<_>>(),
                        "unfiled": unfiled,
                    }))?
                );
            } else {
                if folders.is_empty() {
                    println!("No folders yet.");
                }
                for folder in &folders {
                    let depth = folder.path.matches('/').count();
                    println!(
                        "{:width$}{}  ({})",
                        "",
                        folder.path.rsplit('/').next().unwrap_or(&folder.path),
                        folder.count,
                        width = depth * 2
                    );
                }
                println!("Sin carpeta: {unfiled}");
            }
            Ok(())
        }

        Command::Folder { id, path } => {
            let article = service.update(
                &id,
                ArticlePatch {
                    folder: Some(path.clone()),
                    ..ArticlePatch::default()
                },
            )?;
            let title = article.display_title().to_string();
            match article.folder {
                Some(folder) => println!("{title} → {folder}"),
                None => println!("{title} → sin carpeta"),
            }
            Ok(())
        }

        Command::Collections { json } => {
            let tree = service.collections();
            let counts = service.collection_counts();
            let articles = service.library().list();
            let unsorted = articles
                .iter()
                .filter(|article| article.is_unsorted())
                .count();
            let trash = articles
                .iter()
                .filter(|article| article.is_trashed())
                .count();
            let rows: Vec<_> = tree
                .all()
                .iter()
                .map(|collection| {
                    let count = counts.iter().find(|count| count.id == collection.id);
                    serde_json::json!({
                        "id": collection.id,
                        "title": collection.title,
                        "parentId": collection.parent_id,
                        "path": tree.path(&collection.id).unwrap_or_default(),
                        "directCount": count.map_or(0, |count| count.direct),
                        "totalCount": count.map_or(0, |count| count.total),
                    })
                })
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "collections": rows,
                        "unsorted": unsorted,
                        "trash": trash,
                    }))?
                );
            } else {
                if rows.is_empty() {
                    println!("No collections yet.");
                }
                let mut sorted: Vec<_> = tree.all().iter().collect();
                sorted.sort_by_key(|collection| tree.path(&collection.id).unwrap_or_default());
                for collection in sorted {
                    let count = counts.iter().find(|count| count.id == collection.id);
                    let path = tree.path(&collection.id).unwrap_or_default();
                    println!(
                        "{path}  ({}, {} en total)  id: {}",
                        count.map_or(0, |count| count.direct),
                        count.map_or(0, |count| count.total),
                        collection.id
                    );
                }
                println!("Sin clasificar: {unsorted}");
                println!("Papelera: {trash}");
            }
            Ok(())
        }

        Command::CollectionAdd {
            title,
            parent,
            icon,
            color,
            view,
        } => {
            let mut collection = service.create_collection(&title, parent.as_deref())?;
            let view = match view.as_deref() {
                Some(value) => Some(
                    CollectionView::parse(value)
                        .ok_or_else(|| anyhow!("vista desconocida: {value}"))?,
                ),
                None => None,
            };
            if icon.is_some() || color.is_some() || view.is_some() {
                collection = service.update_collection(
                    &collection.id,
                    CollectionPatch {
                        icon: icon.map(Some),
                        color: color.map(Some),
                        view,
                        ..CollectionPatch::default()
                    },
                )?;
            }
            println!(
                "Collection created: {} ({})",
                collection.title, collection.id
            );
            Ok(())
        }

        Command::CollectionUpdate {
            id,
            title,
            parent,
            icon,
            color,
            view,
        } => {
            let view = match view.as_deref() {
                Some(value) => Some(
                    CollectionView::parse(value)
                        .ok_or_else(|| anyhow!("vista desconocida: {value}"))?,
                ),
                None => None,
            };
            let collection = service.update_collection(
                &id,
                CollectionPatch {
                    title,
                    parent_id: parent.map(|parent| {
                        if parent.eq_ignore_ascii_case("root") {
                            None
                        } else {
                            Some(parent)
                        }
                    }),
                    icon: icon.map(Some),
                    color: color.map(Some),
                    view,
                    ..CollectionPatch::default()
                },
            )?;
            println!("Collection updated: {}", collection.title);
            Ok(())
        }

        Command::CollectionDelete { id, trash } => {
            let report = service.delete_collection(&id, trash)?;
            println!(
                "Colecciones borradas: {} · marcadores a Sin clasificar: {} · a la papelera: {}",
                report.removed, report.moved_to_unsorted, report.trashed
            );
            Ok(())
        }

        Command::Move { id, collection } => {
            let target = match collection.to_ascii_lowercase().as_str() {
                "unsorted" | "sin-clasificar" | "sin clasificar" => UNSORTED_ID,
                "trash" | "papelera" => TRASH_ID,
                _ => collection.as_str(),
            };
            let article = service.move_to_collection(&id, Some(target))?;
            let title = article.display_title().to_string();
            match article.collection_id {
                Some(collection) => {
                    let path = service
                        .collections()
                        .path(&collection)
                        .unwrap_or(collection);
                    println!("{title} → {path}");
                }
                None => println!("{title} → Sin clasificar"),
            }
            Ok(())
        }

        Command::Trash {
            empty,
            restore,
            json,
        } => {
            if empty {
                let removed = service.empty_trash()?;
                println!("Papelera vaciada: {removed} marcadores borrados.");
                return Ok(());
            }
            if let Some(id) = restore {
                let article = service.restore(&id)?;
                println!(
                    "Restaurado: {} ({})",
                    article.display_title(),
                    article
                        .collection_id
                        .as_deref()
                        .and_then(|collection| service.collections().path(collection).ok())
                        .unwrap_or_else(|| "Sin clasificar".to_string())
                );
                return Ok(());
            }
            let items: Vec<_> = service
                .library()
                .list()
                .into_iter()
                .filter(pocket_core::model::Article::is_trashed)
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "items": items.iter().map(|article| serde_json::json!({
                            "id": article.id,
                            "title": article.display_title(),
                            "url": article.url,
                            "trashedAt": article.trashed_at,
                        })).collect::<Vec<_>>(),
                        "count": items.len(),
                    }))?
                );
            } else if items.is_empty() {
                println!("Trash is empty.");
            } else {
                for article in &items {
                    println!(
                        "{}  {}  ({})",
                        article.id,
                        article.display_title(),
                        article.trashed_at.as_deref().unwrap_or("-")
                    );
                }
            }
            Ok(())
        }

        Command::Highlights { query, limit, json } => {
            let rows = match query.as_deref() {
                Some(query) => service.search_highlights(query),
                None => service.highlights(),
            };
            let rows: Vec<_> = rows.into_iter().take(limit).collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else if rows.is_empty() {
                println!("No hay highlights.");
            } else {
                for entry in &rows {
                    println!(
                        "{}  «{}»  — {}  ({})",
                        entry.highlight.id,
                        entry.highlight.text.replace('\n', " "),
                        entry.article_title,
                        entry.article_id
                    );
                }
            }
            Ok(())
        }

        Command::HighlightAdd {
            id,
            text,
            note,
            color,
        } => {
            let color = color
                .as_deref()
                .map(HighlightColor::parse)
                .unwrap_or_default();
            let highlight = Highlight::new(text, note.unwrap_or_default(), color);
            let highlight_id = highlight.id.clone();
            service.add_highlight(&id, highlight)?;
            println!("Highlight added: {highlight_id}");
            Ok(())
        }

        Command::HighlightDelete { id } => {
            let article = service
                .library()
                .list()
                .into_iter()
                .find(|article| {
                    article
                        .highlights
                        .iter()
                        .any(|highlight| highlight.id == id)
                })
                .ok_or_else(|| anyhow!("no existe el highlight «{id}»"))?;
            service.delete_highlight(&article.id, &id)?;
            println!("Highlight borrado: {id}");
            Ok(())
        }

        Command::Organize {
            apply,
            dedupe,
            json,
        } => {
            let plan = service.organize_plan();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "total": plan.summary.total,
                        "changed": plan.summary.changed,
                        "unchanged": plan.summary.unchanged,
                        "duplicates": plan.duplicates
                            .iter()
                            .map(|group| serde_json::json!({
                                "key": group.key,
                                "keep": group.keep,
                                "remove": group.remove,
                            }))
                            .collect::<Vec<_>>(),
                        "folders": plan.summary.by_folder,
                    }))?
                );
            } else {
                println!(
                    "{} marcadores · {} cambios de carpeta · {} sin cambios · {} duplicados",
                    plan.summary.total,
                    plan.summary.changed,
                    plan.summary.unchanged,
                    plan.summary.duplicates
                );
                println!("Carpetas propuestas:");
                for (folder, count) in &plan.summary.by_folder {
                    println!("  {folder:<34} {count}");
                }
                if !plan.duplicates.is_empty() {
                    println!("Duplicados exactos:");
                    for group in &plan.duplicates {
                        println!("  {:<40} {} repetido(s)", group.key, group.remove.len());
                    }
                }
            }
            if apply {
                let applied = service.organize_apply(dedupe)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "moved": applied.moved,
                            "deleted": applied.deleted,
                        }))?
                    );
                } else {
                    println!(
                        "Aplicado: {} movidos, {} duplicados eliminados.",
                        applied.moved, applied.deleted
                    );
                }
            } else if !json {
                println!(
                    "Nada aplicado. Repite con --apply{}.",
                    if dedupe {
                        ""
                    } else {
                        " --dedupe para borrar duplicados"
                    }
                );
            }
            Ok(())
        }

        Command::Autofolder { apply, json } => {
            let candidates = service.tag_folder_candidates();
            let mut counts: std::collections::BTreeMap<String, usize> =
                std::collections::BTreeMap::new();
            for (_, folder) in &candidates {
                *counts.entry(folder.clone()).or_insert(0) += 1;
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "candidates": candidates.len(),
                        "folders": counts,
                        "applied": 0,
                    }))?
                );
            } else {
                println!("Marcadores sin carpeta con etiqueta: {}", candidates.len());
                for (folder, count) in &counts {
                    println!("  {folder:<32} {count}");
                }
            }
            if apply {
                let moved = service.folder_from_tags()?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({ "applied": moved }))?
                    );
                } else {
                    println!("Organizados {moved} marcadores.");
                }
            } else if !json {
                println!("Nada aplicado. Repite con --apply.");
            }
            Ok(())
        }

        Command::Duplicates { limit, json } => {
            let report = service.duplicate_report(limit);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "sameUrl": report.same_url
                            .iter()
                            .map(|group| serde_json::json!({
                                "key": group.key,
                                "ids": group.articles.iter().map(|article| &article.id).collect::<Vec<_>>(),
                                "titles": group.articles.iter().map(|article| article.display_title()).collect::<Vec<_>>(),
                            }))
                            .collect::<Vec<_>>(),
                        "sameDomain": report.same_domain
                            .iter()
                            .map(|group| serde_json::json!({
                                "domain": group.domain,
                                "count": group.articles.len(),
                            }))
                            .collect::<Vec<_>>(),
                        "withoutFolder": report.without_folder,
                        "withoutTags": report.without_tags,
                    }))?
                );
            } else {
                println!("Same page saved multiple times: {}", report.same_url.len());
                for group in &report.same_url {
                    println!("  {}", group.key);
                    for article in &group.articles {
                        println!("    {}  {}", article.id, article.display_title());
                    }
                }
                println!("Dominios repetidos: {}", report.same_domain.len());
                for group in report.same_domain.iter().take(10) {
                    println!("  {:<28} {} marcadores", group.domain, group.articles.len());
                }
                println!(
                    "Sin carpeta: {} · sin etiquetas: {}",
                    report.without_folder, report.without_tags
                );
            }
            Ok(())
        }

        Command::Ai { command } => run_ai(service, command, config_path),

        Command::Tags { json } => {
            let tags = service.tags();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &tags
                            .iter()
                            .map(|tag| serde_json::json!({ "tag": tag.tag, "count": tag.count }))
                            .collect::<Vec<_>>()
                    )?
                );
            } else if tags.is_empty() {
                println!("No tags yet.");
            } else {
                for tag in tags {
                    println!("{:<24} {}", tag.tag, tag.count);
                }
            }
            Ok(())
        }

        Command::Info { json } => {
            let stats = service.library_stats();
            let sync = service.sync_status();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "version": VERSION,
                        "library": service.library().root(),
                        "articles": stats.articles,
                        "unread": stats.unread,
                        "read": stats.read,
                        "archived": stats.archived,
                        "favorites": stats.favorites,
                        "tags": stats.tags,
                        "words": stats.words,
                        "config": config_path,
                        "api": { "baseUrl": service.settings().api.base_url(), "token": mask(&service.settings().api.token) },
                        "sync": {
                            "gitAvailable": sync.git_available,
                            "gitVersion": sync.git_version,
                            "hasRemote": sync.has_remote,
                            "remote": sync.remote,
                            "branch": sync.branch,
                            "summary": sync.summary(),
                            "conflicts": sync.conflicts,
                        },
                    }))?
                );
            } else {
                println!("Open Pocket {VERSION}");
                println!("  biblioteca: {}", service.library().root().display());
                println!(
                    "  bookmarks:  {} ({} unread, {} read, {} archived)",
                    stats.articles, stats.unread, stats.read, stats.archived
                );
                println!("  etiquetas:  {}", stats.tags);
                println!("  palabras:   {}", stats.words);
                println!("  API local:  {}", service.settings().api.base_url());
                println!("  token API:  {}", mask(&service.settings().api.token));
                println!("  sync:       {}", sync.summary());
                if let Some(remote) = &sync.remote {
                    println!("  remoto:     {remote} ({})", sync.branch);
                }
                println!("  config:     {}", config_path.display());
            }
            Ok(())
        }

        Command::Reindex => {
            let count = service.reindex()?;
            println!("Index rebuilt: {count} bookmark(s)");
            Ok(())
        }

        Command::ImportBrowser {
            browser,
            file,
            all,
            list,
            json,
        } => {
            if let Some(path) = file {
                let summary = service.import_browser(&path)?;
                print_import(&summary, json)?;
                return Ok(());
            }

            let profiles = service.browser_profiles();
            if list || (browser.is_none() && !all) {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &profiles
                                .iter()
                                .map(|profile| serde_json::json!({
                                    "browser": profile.browser_id,
                                    "label": profile.browser_label,
                                    "profile": profile.profile_name,
                                    "bookmarks": profile.bookmark_count,
                                    "path": profile.bookmarks_path,
                                }))
                                .collect::<Vec<_>>()
                        )?
                    );
                } else if profiles.is_empty() {
                    println!("No Chrome, Edge, or Brave profiles found.");
                } else {
                    for profile in &profiles {
                        println!(
                            "{:<10} {:<10} {:>6} marcadores  {}",
                            profile.browser_id,
                            profile.profile_name,
                            profile.bookmark_count,
                            profile.bookmarks_path.display()
                        );
                    }
                    println!();
                    println!("Usa --browser <id> para importar uno, o --all para todos.");
                }
                if list {
                    return Ok(());
                }
            }

            let selected: Vec<_> = profiles
                .iter()
                .filter(|profile| match &browser {
                    Some(id) => profile.browser_id.eq_ignore_ascii_case(id),
                    None => all,
                })
                .collect();
            if selected.is_empty() {
                return Err(anyhow!(
                    "no hay perfiles para importar (usa --list para ver los detectados)"
                ));
            }

            let mut total = pocket_core::import_export::ImportSummary::default();
            for profile in selected {
                let summary = service.import_browser(&profile.bookmarks_path)?;
                total.imported += summary.imported;
                total.skipped += summary.skipped;
                total.warnings.extend(summary.warnings);
            }
            print_import(&total, json)?;
            Ok(())
        }

        Command::Import {
            path,
            overwrite,
            json,
        } => {
            let summary = import(service, &path, overwrite)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "imported": summary.imported,
                        "skipped": summary.skipped,
                        "warnings": summary.warnings,
                    }))?
                );
            } else {
                println!(
                    "Imported {} bookmark(s), {} skipped",
                    summary.imported, summary.skipped
                );
                for warning in summary.warnings.iter().take(10) {
                    println!("  aviso: {warning}");
                }
            }
            Ok(())
        }

        Command::Export {
            path,
            format,
            include_html,
            json,
        } => {
            let summary = export(service, &path, format, include_html)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "articles": summary.articles,
                        "destination": summary.destination,
                    }))?
                );
            } else {
                println!(
                    "Exported {} bookmark(s) to {}",
                    summary.articles,
                    summary.destination.display()
                );
            }
            Ok(())
        }

        Command::Backup { destination, json } => {
            let summary = service.backup_library(destination.as_deref())?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "articles": summary.articles,
                        "destination": summary.destination,
                    }))?
                );
            } else {
                println!(
                    "Backup created with {} bookmark(s) at {}",
                    summary.articles,
                    summary.destination.display()
                );
            }
            Ok(())
        }

        Command::Restore { source, json } => {
            let summary = service.restore_backup(&source)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "imported": summary.imported,
                        "skipped": summary.skipped,
                        "warnings": summary.warnings,
                    }))?
                );
            } else {
                println!("Library restored with {} bookmark(s)", summary.imported);
                for warning in summary.warnings.iter().take(10) {
                    println!("  aviso: {warning}");
                }
            }
            Ok(())
        }

        Command::Sync { status } => {
            if status {
                let status = service.sync_status();
                println!("{}", status.summary());
                if let Some(version) = &status.git_version {
                    println!("  git:      {version}");
                }
                if let Some(remote) = &status.remote {
                    println!("  remoto:   {remote} ({})", status.branch);
                }
                println!("  pendientes de confirmar: {}", status.pending_changes);
                println!(
                    "  por subir: {} · por bajar: {}",
                    status.ahead, status.behind
                );
                if let Some(last) = &status.last_success_at {
                    println!("  last sync: {last}");
                }
                if let Some(error) = &status.last_error {
                    println!("  last error: {error}");
                }
                for conflict in status.conflicts {
                    println!("  conflicto: {conflict}");
                }
            } else {
                let outcome = service.sync_now()?;
                println!("{}", outcome.message);
                if outcome.offline {
                    println!("Will retry on next sync.");
                }
            }
            Ok(())
        }

        Command::Serve { .. } | Command::Token { .. } | Command::Remote { .. } => {
            unreachable!("estos comandos se resuelven en run()")
        }
    }
}

fn run_ai(service: &mut Service, command: AiCommand, config_path: &Path) -> anyhow::Result<()> {
    use pocket_core::ai::AiProvider;

    match command {
        AiCommand::Config {
            provider,
            base_url,
            key,
            model,
            enable,
            disable,
            json,
        } => {
            let mut settings = service.settings().ai.clone();
            if let Some(provider) = provider {
                settings.provider = match provider.to_ascii_lowercase().as_str() {
                    "opencode-go" | "opencode" | "go" => AiProvider::OpenCodeGo,
                    "openai" | "compatible" => AiProvider::OpenAiCompatible,
                    other => {
                        return Err(anyhow!(
                            "proveedor desconocido «{other}»: usa opencode-go u openai"
                        ));
                    }
                };
                if base_url.is_none() {
                    settings.base_url = settings.provider.default_base_url().to_string();
                }
            }
            if let Some(base_url) = base_url {
                settings.base_url = base_url;
            }
            if let Some(key) = key {
                settings.api_key = key;
            }
            if let Some(model) = model {
                settings.model = model;
            }
            if enable {
                settings.enabled = true;
            }
            if disable {
                settings.enabled = false;
            }
            settings.normalize();
            service.replace_settings({
                let mut config = service.settings().clone();
                config.ai = settings.clone();
                config
            });
            service.persist_settings(config_path)?;

            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "enabled": settings.enabled,
                        "provider": settings.provider,
                        "baseUrl": settings.base_url,
                        "model": settings.model,
                        "apiKey": mask_key(&settings.api_key),
                        "maxItems": settings.max_items,
                    }))?
                );
            } else {
                println!(
                    "IA {}",
                    if settings.enabled {
                        "activada"
                    } else {
                        "desactivada"
                    }
                );
                println!("  proveedor: {}", settings.provider.label());
                println!("  base URL: {}", settings.base_url);
                println!(
                    "  modelo:    {}",
                    if settings.model.is_empty() {
                        "(sin elegir)"
                    } else {
                        &settings.model
                    }
                );
                println!("  clave:     {}", mask_key(&settings.api_key));
                println!("  config:    {}", config_path.display());
            }
            Ok(())
        }

        AiCommand::Models { json } => {
            let models = service.ai_models()?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &models
                            .iter()
                            .map(|model| serde_json::json!({ "id": model.id, "name": model.name }))
                            .collect::<Vec<_>>()
                    )?
                );
            } else if models.is_empty() {
                println!("The service returned no models.");
            } else {
                for model in models {
                    if model.name == model.id {
                        println!("{}", model.id);
                    } else {
                        println!("{:<32} {}", model.id, model.name);
                    }
                }
            }
            Ok(())
        }

        AiCommand::Organize {
            limit,
            unorganised,
            apply,
            json,
        } => {
            let plan = service.ai_organize(limit, unorganised)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "summary": plan.summary,
                        "changes": plan.changes
                            .iter()
                            .map(|change| serde_json::json!({
                                "id": change.id,
                                "folder": change.folder,
                                "tags": change.tags,
                            }))
                            .collect::<Vec<_>>(),
                        "duplicates": plan.duplicates
                            .iter()
                            .map(|group| serde_json::json!({
                                "ids": group.ids,
                                "reason": group.reason,
                            }))
                            .collect::<Vec<_>>(),
                    }))?
                );
            } else {
                if !plan.summary.is_empty() {
                    println!("{}", plan.summary);
                }
                println!(
                    "Propuestas: {} · duplicados: {}",
                    plan.changes.len(),
                    plan.duplicates.len()
                );
                for change in &plan.changes {
                    let folder = change.folder.as_deref().unwrap_or("—");
                    let tags = change
                        .tags
                        .as_ref()
                        .map(|tags| tags.join(", "))
                        .unwrap_or_default();
                    println!("  {} → {folder}  [{tags}]", change.id);
                }
                for group in &plan.duplicates {
                    println!("  duplicados: {} ({})", group.ids.join(", "), group.reason);
                }
            }

            if apply {
                let report = service.ai_apply(&plan)?;
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&serde_json::json!({
                            "applied": report.updated,
                            "folders": report.folders,
                            "tags": report.tags,
                            "skipped": report.skipped,
                        }))?
                    );
                } else {
                    println!(
                        "Aplicado: {} marcadores ({} carpetas, {} etiquetas, {} omitidos)",
                        report.updated, report.folders, report.tags, report.skipped
                    );
                }
            } else if !json {
                println!("Nada aplicado. Repite con --apply para guardar los cambios.");
            }
            Ok(())
        }
    }
}

fn mask_key(key: &str) -> String {
    if key.is_empty() {
        return "(empty)".to_string();
    }
    if key.len() <= 8 {
        return "…".to_string();
    }
    format!("{}…{}", &key[..4], &key[key.len() - 4..])
}

fn print_import(
    summary: &pocket_core::import_export::ImportSummary,
    json: bool,
) -> anyhow::Result<()> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "imported": summary.imported,
                "skipped": summary.skipped,
                "warnings": summary.warnings,
            }))?
        );
    } else {
        println!(
            "Importados {} marcadores ({} omitidos)",
            summary.imported, summary.skipped
        );
        for warning in summary.warnings.iter().take(10) {
            println!("  aviso: {warning}");
        }
    }
    Ok(())
}

fn print_hits(hits: &[pocket_core::index::SearchHit], json: bool) -> anyhow::Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(hits)?);
        return Ok(());
    }
    if hits.is_empty() {
        println!("Nada que mostrar.");
        return Ok(());
    }
    for hit in hits {
        println!(
            "[{}] {} · {} · {}",
            hit.status.as_str(),
            hit.title,
            hit.saved_at.get(..10).unwrap_or(&hit.saved_at),
            hit.reading_minutes
        );
        println!("      {}", hit.url);
        if !hit.tags.is_empty() {
            println!("      #{}", hit.tags.join(" #"));
        }
        if !hit.snippet.is_empty() {
            println!("      {}", hit.snippet);
        }
        println!("      id: {}", hit.id);
    }
    Ok(())
}

fn import(
    service: &mut Service,
    path: &Path,
    overwrite: bool,
) -> anyhow::Result<pocket_core::import_export::ImportSummary> {
    if path.is_dir() {
        return Ok(service.import_directory(path, overwrite)?);
    }
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "json" => Ok(service.import_json(path, overwrite)?),
        "html" | "htm" => Ok(service.import_bookmarks(path)?),
        other => Err(anyhow!(
            "do not know how to import «{other}»: use a .json, a bookmarks .html, or a library folder"
        )),
    }
}

fn export(
    service: &Service,
    path: &Path,
    format: ExportFormat,
    include_html: bool,
) -> anyhow::Result<pocket_core::import_export::ExportSummary> {
    let effective = match format {
        ExportFormat::Auto => {
            let extension = path
                .extension()
                .and_then(|ext| ext.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if extension == "json" {
                ExportFormat::Json
            } else if extension == "html" || extension == "htm" {
                ExportFormat::Bookmarks
            } else {
                ExportFormat::Folder
            }
        }
        other => other,
    };
    Ok(match effective {
        ExportFormat::Json => service.export_json(path, include_html)?,
        ExportFormat::Folder => service.export_directory(path, include_html)?,
        ExportFormat::Bookmarks => service.export_bookmarks(path)?,
        ExportFormat::Auto => unreachable!("resuelto arriba"),
    })
}

fn serve(settings: AppConfig, port: u16, print_token: bool, check: bool) -> anyhow::Result<()> {
    let token = settings.api.token.clone();
    if check {
        settings.validate()?;
        println!("Configuration valid. API would listen on http://127.0.0.1:{port}");
        return Ok(());
    }
    let service = Service::open(settings)?;
    let state = pocket_server::ApiState::new(service, "127.0.0.1", port);
    let server = pocket_server::spawn(state, "127.0.0.1", port)?;
    let base_url = server.base_url();
    if print_token {
        println!(
            "{}",
            serde_json::to_string(&serde_json::json!({
                "baseUrl": base_url,
                "token": token,
                "version": VERSION,
            }))?
        );
    } else {
        println!("API local en {base_url}");
    }
    eprintln!("Pulsa Ctrl+C para detenerla.");

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let _ = tokio::signal::ctrl_c().await;
    });
    server.shutdown();
    eprintln!("API local detenida.");
    Ok(())
}

fn mask(token: &str) -> String {
    if token.len() <= 8 {
        return "…".to_string();
    }
    format!("{}…{}", &token[..4], &token[token.len() - 4..])
}
