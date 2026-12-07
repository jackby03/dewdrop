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
    about = "Open Pocket: lectura posterior local-first",
    long_about = "Gestiona tu biblioteca de Open Pocket desde la terminal.\n\
                  La biblioteca son ficheros: si borras este programa, tus artículos siguen ahí."
)]
struct Cli {
    /// Fichero de configuración alternativo.
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Biblioteca alternativa (sobrescribe la configuración).
    #[arg(long, global = true)]
    library: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Guarda una URL (descarga, extrae y escribe el artículo).
    Add {
        /// URL o dominio (`example.com/articulo`).
        url: String,
        /// Título manual (por defecto el de la página).
        #[arg(long)]
        title: Option<String>,
        /// Etiquetas separadas por comas.
        #[arg(long, value_delimiter = ',')]
        tag: Vec<String>,
        /// Nota personal.
        #[arg(long)]
        notes: Option<String>,
        /// Carpeta (por ejemplo "Trabajo/Clientes").
        #[arg(long)]
        folder: Option<String>,
        /// Fichero HTML local en lugar de descargar (útil sin conexión).
        #[arg(long)]
        html: Option<PathBuf>,
        /// Marcar como favorito.
        #[arg(long)]
        favorite: bool,
        /// No usar la red en esta operación.
        #[arg(long)]
        offline: bool,
        /// Descargar también el texto del artículo (por defecto sólo se guarda el enlace).
        #[arg(long)]
        fetch: bool,
        /// Salida JSON.
        #[arg(long)]
        json: bool,
    },

    /// Lista la biblioteca, con filtros opcionales.
    List {
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        tag: Option<String>,
        /// Carpeta (incluye subcarpetas).
        #[arg(long)]
        folder: Option<String>,
        /// Dominio exacto (por ejemplo github.com).
        #[arg(long)]
        domain: Option<String>,
        /// Sólo marcadores sin carpeta.
        #[arg(long)]
        unfiled: bool,
        #[arg(long, value_enum)]
        status: Option<StatusArg>,
        /// Incluye archivados.
        #[arg(long)]
        include_archived: bool,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Busca en título, texto, URL, notas y etiquetas.
    Search {
        query: String,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Muestra un artículo (metadatos y contenido).
    Show {
        id: String,
        /// Imprime sólo el Markdown.
        #[arg(long)]
        content: bool,
    },

    /// Cambia el estado de lectura.
    Status { id: String, status: StatusArg },

    /// Reemplaza las etiquetas de un artículo.
    Tag {
        id: String,
        /// Etiquetas separadas por comas.
        #[arg(value_delimiter = ',')]
        tags: Vec<String>,
    },

    /// Reemplaza las notas de un artículo.
    Note { id: String, notes: String },

    /// Marca o desmarca como favorito.
    Favorite {
        id: String,
        #[arg(long)]
        off: bool,
    },

    /// Borra un artículo.
    Delete {
        id: String,
        #[arg(long)]
        force: bool,
    },

    /// Lista las carpetas con su número de marcadores.
    Folders {
        #[arg(long)]
        json: bool,
    },

    /// Mueve un marcador a una carpeta (ruta vacía = sin carpeta).
    Folder { id: String, path: String },

    /// Lista el árbol de colecciones con sus recuentos.
    Collections {
        #[arg(long)]
        json: bool,
    },

    /// Crea una colección.
    CollectionAdd {
        title: String,
        /// Id de la colección padre (por defecto, raíz).
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        icon: Option<String>,
        #[arg(long)]
        color: Option<String>,
        /// Vista: list, simple, grid o masonry.
        #[arg(long)]
        view: Option<String>,
    },

    /// Renombra, mueve o cambia el aspecto de una colección.
    CollectionUpdate {
        id: String,
        #[arg(long)]
        title: Option<String>,
        /// Nuevo padre; `root` para la raíz.
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        icon: Option<String>,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        view: Option<String>,
    },

    /// Borra una colección y sus descendientes.
    CollectionDelete {
        id: String,
        /// Mover los marcadores a la papelera en vez de a Sin clasificar.
        #[arg(long)]
        trash: bool,
    },

    /// Mueve un marcador a una colección (`-1` = Sin clasificar).
    Move {
        id: String,
        #[arg(allow_hyphen_values = true)]
        collection: String,
    },

    /// Lista la papelera, la vacía o restaura un marcador.
    Trash {
        #[arg(long)]
        empty: bool,
        #[arg(long)]
        restore: Option<String>,
        #[arg(long)]
        json: bool,
    },

    /// Lista la página global de highlights.
    Highlights {
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Añade un highlight a un marcador.
    HighlightAdd {
        id: String,
        text: String,
        #[arg(long)]
        note: Option<String>,
        /// yellow, red, green, blue, purple, pink u orange.
        #[arg(long)]
        color: Option<String>,
    },

    /// Borra un highlight por su id.
    HighlightDelete { id: String },

    /// Organiza las carpetas con reglas deterministas y detecta duplicados.
    Organize {
        /// Aplica los cambios (sin esto sólo muestra la propuesta).
        #[arg(long)]
        apply: bool,
        /// Elimina los duplicados exactos al aplicar.
        #[arg(long)]
        dedupe: bool,
        #[arg(long)]
        json: bool,
    },

    /// Crea carpetas a partir de la primera etiqueta de los marcadores sin carpeta.
    Autofolder {
        /// Aplica los cambios (sin esto sólo muestra la propuesta).
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        json: bool,
    },

    /// Informe de duplicados y de sitios repetidos.
    Duplicates {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },

    /// Asistente de IA para organizar los marcadores.
    Ai {
        #[command(subcommand)]
        command: AiCommand,
    },

    /// Lista las etiquetas en uso.
    Tags {
        #[arg(long)]
        json: bool,
    },

    /// Resumen de la biblioteca, la configuración y Git.
    Info {
        #[arg(long)]
        json: bool,
    },

    /// Reconstruye el índice de búsqueda desde los ficheros.
    Reindex,

    /// Importa los marcadores de Chrome, Edge o Brave (o un fichero Bookmarks).
    ImportBrowser {
        /// Navegador: `chrome`, `edge`, `brave`, `chromium`.
        #[arg(long)]
        browser: Option<String>,
        /// Fichero `Bookmarks` concreto.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Importa todos los perfiles detectados.
        #[arg(long)]
        all: bool,
        /// Sólo lista los perfiles encontrados.
        #[arg(long)]
        list: bool,
        #[arg(long)]
        json: bool,
    },

    /// Importa un backup JSON, una carpeta exportada o marcadores HTML.
    Import {
        path: PathBuf,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        json: bool,
    },

    /// Exporta los marcadores (HTML para Chrome, Edge, Brave o Firefox).
    Export {
        path: PathBuf,
        #[arg(long, value_enum, default_value_t = ExportFormat::Auto)]
        format: ExportFormat,
        #[arg(long)]
        include_html: bool,
        #[arg(long)]
        json: bool,
    },

    /// Crea una copia de seguridad completa de la biblioteca.
    Backup {
        /// Ruta de destino (por defecto `.open-pocket/backups/library-<UTC>`).
        destination: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },

    /// Restaura una copia de seguridad completa de la biblioteca.
    Restore {
        /// Directorio de la copia de seguridad a restaurar.
        source: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Sincroniza con el repositorio Git configurado.
    Sync {
        /// Sólo muestra el estado, sin tocar la red.
        #[arg(long)]
        status: bool,
    },

    /// Levanta sólo la API local (sin interfaz gráfica).
    Serve {
        #[arg(long, default_value_t = pocket_server::DEFAULT_PORT)]
        port: u16,
        /// Imprime el token y la URL al arrancar.
        #[arg(long)]
        print_token: bool,
        /// No levantar el servidor: sólo valida la configuración.
        #[arg(long)]
        check: bool,
    },

    /// Muestra o rota el token de la API local.
    Token {
        #[arg(long)]
        rotate: bool,
        #[arg(long)]
        print: bool,
    },

    /// Configura el remoto Git (GitHub, GitLab o cualquier repo).
    Remote {
        /// URL del remoto. Omite `--clear` para configurarla.
        url: Option<String>,
        #[arg(long)]
        clear: bool,
        /// Rama a seguir.
        #[arg(long)]
        branch: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum AiCommand {
    /// Muestra o cambia la configuración de la IA.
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
    /// Lista los modelos disponibles en el servicio configurado.
    Models {
        #[arg(long)]
        json: bool,
    },
    /// Pide al modelo que proponga carpetas, etiquetas y duplicados.
    Organize {
        /// Cuántos marcadores enviar como máximo.
        #[arg(long, default_value_t = 40)]
        limit: usize,
        /// Solo marcadores que aún no tienen carpeta.
        #[arg(long)]
        unorganised: bool,
        /// Aplica el plan sin pedir confirmación (pensado para scripts).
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
        .with_context(|| format!("no se pudo leer la configuración {}", config_path.display()))?;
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
                    "token: {} (usa --print para verlo entero o --rotate para cambiarlo)",
                    mask(&settings.api.token)
                );
            }
            Ok(())
        }

        Command::Remote { url, clear, branch } => {
            if clear {
                settings.sync.remote = None;
                println!("Remoto eliminado. Tu biblioteca local no se toca.");
            } else if let Some(url) = url {
                pocket_core::config::validate_remote(&url)?;
                let url = pocket_core::config::normalize_remote(&url);
                settings.sync.provider = SyncProvider::detect(&url);
                settings.sync.remote = Some(url.clone());
                println!(
                    "Remoto configurado: {url} ({})",
                    settings.sync.provider.label()
                );
                println!(
                    "Credenciales: Open Pocket no las guarda. Git usará tu gestor de \
                     credenciales o tu clave SSH."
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
            let mut service = Service::open(settings.clone())
                .with_context(|| "no se pudo abrir la biblioteca")?;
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
                println!("  estado:    {}", stored.meta.status.label());
                println!(
                    "  favorito:  {}",
                    if stored.meta.favorite { "sí" } else { "no" }
                );
                println!("  guardado:  {}", stored.meta.saved_at);
                if let Some(author) = &stored.meta.author {
                    println!("  autor:     {author}");
                }
                if !stored.meta.tags.is_empty() {
                    println!("  etiquetas: {}", stored.meta.tags.join(", "));
                }
                if !stored.meta.notes.is_empty() {
                    println!("  notas:     {}", stored.meta.notes);
                }
                println!(
                    "  lectura:   {} palabras (~{} min)",
                    stored.meta.word_count.unwrap_or(0),
                    stored.meta.reading_minutes.unwrap_or(0)
                );
                if stored.meta.sync_excluded {
                    println!("  sync:      excluido");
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
            println!("Notas actualizadas: {}", article.display_title());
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
                "{}: favorito = {}",
                article.display_title(),
                article.favorite
            );
            Ok(())
        }

        Command::Delete { id, force } => {
            if !force {
                let article = service.get(&id)?.meta;
                return Err(anyhow!(
                    "para borrar «{}» añade --force (no se puede deshacer)",
                    article.display_title()
                ));
            }
            service.delete(&id)?;
            println!("Borrado {id}");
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
                    println!("Todavía no hay carpetas.");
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
                    println!("Todavía no hay colecciones.");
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
            println!("Colección creada: {} ({})", collection.title, collection.id);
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
            println!("Colección actualizada: {}", collection.title);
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
                println!("La papelera está vacía.");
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
            println!("Highlight añadido: {highlight_id}");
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
                println!(
                    "Misma página guardada varias veces: {}",
                    report.same_url.len()
                );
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
                println!("Sin etiquetas todavía.");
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
                    "  artículos:  {} ({} pendientes, {} leídos, {} archivados)",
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
                println!("  configuración: {}", config_path.display());
            }
            Ok(())
        }

        Command::Reindex => {
            let count = service.reindex()?;
            println!("Índice reconstruido: {count} artículo(s)");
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
                    println!("No se ha encontrado ningún perfil de Chrome, Edge o Brave.");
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
                    "Importados {} artículo(s), {} omitido(s)",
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
                    "Exportados {} artículo(s) a {}",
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
                    "Copia de seguridad creada con {} artículo(s) en {}",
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
                println!("Biblioteca restaurada con {} artículo(s)", summary.imported);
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
                    println!("  última sincronización: {last}");
                }
                if let Some(error) = &status.last_error {
                    println!("  último error: {error}");
                }
                for conflict in status.conflicts {
                    println!("  conflicto: {conflict}");
                }
            } else {
                let outcome = service.sync_now()?;
                println!("{}", outcome.message);
                if outcome.offline {
                    println!("Se reintentará en la próxima sincronización.");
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
                println!("  dirección: {}", settings.base_url);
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
                println!("El servicio no devolvió modelos.");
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
        return "(vacía)".to_string();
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
            "no sé importar «{other}»: usa un .json, un .html de marcadores o una carpeta de biblioteca"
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
        println!("Configuración válida. La API escucharía en http://127.0.0.1:{port}");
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
