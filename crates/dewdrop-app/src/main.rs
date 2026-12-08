//! Dewdrop desktop application.
//!
//! A single process hosts three things:
//!
//! * the library itself (plain files, see `dewdrop_core::library`),
//! * the local API the browser extension talks to (`dewdrop_server`),
//! * this egui window.
//!
//! The window and the API share one [`dewdrop_core::service::Service`]
//! behind a mutex, so an article saved from the extension appears in the open
//! window as soon as the periodic refresh notices the new files.

mod app;
mod fonts;
mod theme;
mod ui;

use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use dewdrop_core::config::{AppConfig, Theme as ThemeChoice};
use dewdrop_core::service::Service;
use dewdrop_server::ApiState;

use crate::app::{DewdropApp, ScreenshotRequest};

/// Dewdrop: gestor de marcadores local-first.
#[derive(Debug, Parser)]
#[command(name = "dewdrop", version, about)]
struct Args {
    /// Biblioteca alternativa (sobrescribe la configuración).
    #[arg(long)]
    library: Option<PathBuf>,

    /// Fichero de configuración alternativo.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Puerto de la API local (por defecto el de la configuración).
    #[arg(long)]
    port: Option<u16>,

    /// No levantar la API local en esta sesión.
    #[arg(long)]
    no_api: bool,

    /// Guarda una captura de la ventana en esa ruta y sale (para pruebas).
    #[arg(long, hide = true)]
    screenshot: Option<PathBuf>,

    /// Abre un diálogo al arrancar: `add` o `settings` (para capturas).
    #[arg(long, hide = true)]
    dialog: Option<String>,
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::parse();

    let config_path = args
        .config
        .clone()
        .or_else(|| {
            std::env::var_os("DEWDROP_CONFIG")
                .or_else(|| std::env::var_os("OPEN_POCKET_CONFIG"))
                .map(PathBuf::from)
        })
        .unwrap_or_else(AppConfig::default_path);

    let mut config = AppConfig::load_or_create(&config_path)
        .with_context(|| format!("failed to read config {}", config_path.display()))?;
    if let Some(library) = &args.library {
        config.library_dir = library.clone();
    }
    if let Some(port) = args.port {
        config.api.port = port;
    }
    if args.no_api {
        config.api.enabled = false;
    }
    config.validate()?;

    let service = Service::open(config.clone()).with_context(|| {
        format!(
            "no se pudo abrir la biblioteca {}",
            config.library_dir.display()
        )
    })?;
    let state = ApiState::new(service, &config.api.host, config.api.port);
    let api_info = state.info().clone();

    let mut api_error = None;
    let server = if config.api.enabled {
        match dewdrop_server::spawn(state.clone(), &config.api.host, config.api.port) {
            Ok(server) => Some(server),
            Err(err) => {
                log::error!("no se pudo iniciar la API local: {err}");
                api_error = Some(err.to_string());
                None
            }
        }
    } else {
        None
    };

    let screenshot = args.screenshot.clone();
    let dialog = args.dialog.clone();
    let theme_choice = config.reading.theme;

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 840.0])
            .with_min_inner_size([960.0, 620.0])
            .with_title("Dewdrop")
            .with_app_id("dewdrop"),
        ..Default::default()
    };

    let app_config = config.clone();
    eframe::run_native(
        "Dewdrop",
        native_options,
        Box::new(move |cc| {
            let loaded = fonts::install(&cc.egui_ctx);
            let look = theme::apply(&cc.egui_ctx, theme_preference(theme_choice));
            log::info!(
                "tipografías: serif={:?} sans={:?} mono={:?}",
                loaded.serif,
                loaded.sans,
                loaded.mono
            );
            Ok(Box::new(DewdropApp::new(
                state.clone(),
                app_config,
                config_path.clone(),
                server,
                api_info,
                look,
                loaded,
                screenshot.clone().map(ScreenshotRequest::new),
                api_error.clone(),
                dialog.clone(),
            )))
        }),
    )
    .map_err(|err| anyhow::anyhow!("no se pudo abrir la ventana: {err}"))?;

    Ok(())
}

fn theme_preference(choice: ThemeChoice) -> egui::ThemePreference {
    match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
    }
}
