//! Modal dialogs: add a URL, settings and delete confirmation.

use egui::{Align, CornerRadius, Key, Layout, Margin, RichText, ScrollArea, TextEdit, Ui, vec2};
use pocket_core::VERSION;
use pocket_core::config::{SyncProvider, Theme as ThemeChoice, is_loopback_host};

use crate::app::{Action, PocketApp, SettingsTab};
use crate::ui::hairline;

/// Dialog to save a new URL.
pub fn add_dialog(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let mut url = std::mem::take(app.add_url_mut());
    let mut tags = std::mem::take(app.add_tags_mut());
    let message = app.add_state().2.cloned();
    let mut submit = false;
    let mut cancel = false;

    let frame = egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(24))
        .stroke(egui::Stroke::new(1.0, palette.line));

    egui::Modal::new(egui::Id::new("add-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(470.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.label(
                RichText::new("Guardar un marcador")
                    .font(look.heading_large.clone())
                    .color(palette.ink),
            );
            ui.label(
                RichText::new(
                    "Pega la dirección y, si quieres, etiquétala. Se guarda el enlace en tu \
                     biblioteca; se abre en el navegador con un clic.",
                )
                .font(look.ui_small.clone())
                .color(palette.ink_soft),
            );

            let url_id = egui::Id::new("add-url");
            let response = ui.add(
                TextEdit::singleline(&mut url)
                    .id(url_id)
                    .hint_text("https://ejemplo.com/articulo")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8)),
            );
            if ui.memory(|memory| memory.focused().is_none()) {
                response.request_focus();
            }
            if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                submit = true;
            }

            ui.add(
                TextEdit::singleline(&mut tags)
                    .hint_text("etiquetas separadas por comas (opcional)")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8)),
            );

            if let Some((text, is_error)) = &message {
                ui.label(RichText::new(text).small().color(if *is_error {
                    palette.error
                } else {
                    palette.ink_soft
                }));
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let save = ui.add_enabled(
                        !url.trim().is_empty(),
                        egui::Button::new(RichText::new("Guardar").color(palette.paper))
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(9))
                            .min_size(vec2(96.0, 32.0)),
                    );
                    if save.clicked() || (submit && !url.trim().is_empty()) {
                        submit = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    *app.add_url_mut() = url.clone();
    *app.add_tags_mut() = tags.clone();

    if submit {
        app.push(Action::AddArticle {
            url: url.trim().to_string(),
            tags: pocket_core::service::parse_tag_input(&tags),
        });
    }
    if cancel {
        app.push(Action::CloseAdd);
    }
}

/// Settings modal.
pub fn settings(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let mut config = app.config().clone();
    let mut data_path = std::mem::take(app.data_path_mut());
    let mut tab = app.settings_tab();
    let message = app.settings_message().cloned();
    let mut save = false;
    let mut close = false;
    let mut actions: Vec<Action> = Vec::new();
    let profiles = app.browser_profiles().to_vec();

    let frame = egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(22))
        .stroke(egui::Stroke::new(1.0, palette.line));

    egui::Modal::new(egui::Id::new("settings-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(760.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Ajustes")
                        .font(look.heading_large.clone())
                        .color(palette.ink),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cerrar").clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            hairline(ui, &look);
            ui.add_space(8.0);

            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    for candidate in SettingsTab::ALL {
                        let selected = candidate == tab;
                        let fill = if selected {
                            palette.accent_soft
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        let color = if selected {
                            palette.accent
                        } else {
                            palette.ink_soft
                        };
                        let response = ui.add(
                            egui::Button::new(RichText::new(candidate.label()).color(color))
                                .fill(fill)
                                .stroke(egui::Stroke::NONE)
                                .min_size(vec2(160.0, 30.0)),
                        );
                        if response.clicked() {
                            tab = candidate;
                        }
                    }
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.set_width(540.0);
                    ScrollArea::vertical()
                        .id_salt("settings-scroll")
                        .max_height(420.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| match tab {
                            SettingsTab::Library => {
                                library_tab(ui, app, &config, &look, &mut actions)
                            }
                            SettingsTab::Api => api_tab(ui, app, &mut config, &look),
                            SettingsTab::Sync => sync_tab(ui, &mut config, &look, &mut actions),
                            SettingsTab::Ai => ai_tab(ui, &mut config, &look, app, &mut actions),
                            SettingsTab::Extension => extension_tab(ui, &look, app, &mut actions),
                            SettingsTab::Reading => reading_tab(ui, &mut config, &look, app),
                            SettingsTab::Data => {
                                data_tab(ui, &mut data_path, &look, &mut actions, &profiles)
                            }
                        });
                });
            });

            ui.add_space(8.0);
            hairline(ui, &look);
            ui.horizontal(|ui| {
                if let Some((text, is_error)) = &message {
                    ui.label(RichText::new(text).small().color(if *is_error {
                        palette.error
                    } else {
                        palette.ok
                    }));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let save_button = ui.add(
                        egui::Button::new(RichText::new("Guardar ajustes").color(palette.paper))
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(9))
                            .min_size(vec2(140.0, 32.0)),
                    );
                    if save_button.clicked() {
                        save = true;
                    }
                });
            });
        });

    *app.data_path_mut() = data_path;
    app.set_settings_tab(tab);

    if save {
        *app.config_mut() = config;
        app.push(Action::SaveConfig);
    }
    if close {
        app.push(Action::CloseSettings);
    }
    for action in actions {
        app.push(action);
    }
}

fn library_tab(
    ui: &mut Ui,
    app: &PocketApp,
    config: &pocket_core::config::AppConfig,
    look: &crate::theme::Look,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Dónde vive tu biblioteca").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(config.library_path().display().to_string())
            .font(look.mono.clone())
            .color(palette.ink_soft),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Abrir carpeta").clicked() {
            actions.push(Action::OpenFolder(config.library_path()));
        }
        if ui.button("Recargar desde los ficheros").clicked() {
            actions.push(Action::Refresh);
        }
        if ui.button("Reconstruir índice").clicked() {
            actions.push(Action::Reindex);
        }
    });
    ui.add_space(12.0);
    let stats = app.stats();
    ui.label(
        RichText::new(format!(
            "{} marcadores · {} favoritos · {} archivados · {} etiquetas",
            stats.articles, stats.favorites, stats.archived, stats.tags
        ))
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(12.0);
    ui.label(RichText::new("Formato").strong());
    ui.label(
        RichText::new(
            "Cada artículo es una carpeta con article.json y content.md. Si borras Open Pocket, \
             puedes seguir abriendo los ficheros con cualquier editor.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!("Configuración: {}", app.config_path().display()))
            .small()
            .font(look.mono.clone())
            .color(palette.ink_faint),
    );
}

fn api_tab(
    ui: &mut Ui,
    app: &PocketApp,
    config: &mut pocket_core::config::AppConfig,
    look: &crate::theme::Look,
) {
    let palette = look.palette;
    ui.label(RichText::new("API local para la extensión").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Sólo escucha en este ordenador (loopback) y exige el token de abajo. \
             Ningún dato sale a Internet por aquí.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(10.0);
    ui.checkbox(
        &mut config.api.enabled,
        "Activar la API al abrir la aplicación",
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Dirección");
        ui.add(
            TextEdit::singleline(&mut config.api.host)
                .desired_width(140.0)
                .char_limit(40),
        );
        ui.label("Puerto");
        let mut port = i64::from(config.api.port);
        if ui
            .add(egui::DragValue::new(&mut port).range(1024..=65535).speed(1))
            .changed()
        {
            config.api.port = u16::try_from(port).unwrap_or(47821);
        }
    });
    if !is_loopback_host(&config.api.host) {
        ui.label(
            RichText::new("La API sólo puede escuchar en 127.0.0.1, ::1 o localhost.")
                .small()
                .color(palette.error),
        );
    }
    ui.add_space(10.0);
    ui.label(RichText::new("Token").strong());
    ui.horizontal(|ui| {
        let masked = mask(&config.api.token);
        ui.label(
            RichText::new(masked)
                .font(look.mono.clone())
                .color(palette.ink),
        );
        if ui.button("Copiar").clicked() {
            ui.ctx().copy_text(config.api.token.clone());
        }
        if ui.button("Renovar").clicked() {
            // The action rotates on the app side so the new token is persisted.
            config.rotate_token();
        }
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new(format!(
            "Pega esta dirección y el token en la extensión: {}",
            config.api.base_url()
        ))
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(10.0);
    ui.label(
        RichText::new(format!(
            "Estado actual: {}",
            app.api_error().unwrap_or("escuchando")
        ))
        .small()
        .color(if app.api_error().is_some() {
            palette.error
        } else {
            palette.ok
        }),
    );
    ui.add_space(10.0);
    ui.label(
        RichText::new("Los cambios de puerto o de token requieren reiniciar la API.")
            .small()
            .color(palette.ink_faint),
    );
}

fn sync_tab(
    ui: &mut Ui,
    config: &mut pocket_core::config::AppConfig,
    look: &crate::theme::Look,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Repositorio Git opcional").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Puedes usar un repositorio privado de GitHub o GitLab, o cualquier otro Git. \
             Open Pocket no guarda credenciales: usa el gestor de credenciales o tu clave SSH.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.label("Proveedor");
        egui::ComboBox::from_id_salt("sync-provider")
            .selected_text(config.sync.provider.label())
            .width(180.0)
            .show_ui(ui, |ui| {
                for provider in [
                    SyncProvider::Github,
                    SyncProvider::Gitlab,
                    SyncProvider::Other,
                ] {
                    ui.selectable_value(&mut config.sync.provider, provider, provider.label());
                }
            });
    });

    ui.add_space(6.0);
    ui.label("Remoto");
    ui.add(
        TextEdit::singleline(config.sync.remote.get_or_insert_with(String::new))
            .hint_text("git@github.com:tu-usuario/open-pocket.git")
            .desired_width(f32::INFINITY),
    );
    if let Some(remote) = config
        .sync
        .remote
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        && let Err(err) = pocket_core::config::validate_remote(remote)
    {
        ui.label(RichText::new(err.to_string()).small().color(palette.error));
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Rama");
        ui.add(
            TextEdit::singleline(&mut config.sync.branch)
                .desired_width(120.0)
                .char_limit(60),
        );
        ui.add_space(12.0);
        ui.checkbox(&mut config.sync.auto, "Sincronizar automáticamente");
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Cada");
        ui.add(
            egui::DragValue::new(&mut config.sync.interval_minutes)
                .range(5..=720)
                .suffix(" min"),
        );
        ui.add_space(12.0);
        ui.checkbox(
            &mut config.sync.include_original_html,
            "Incluir el HTML original",
        );
    });
    ui.label(
        RichText::new(
            "El HTML original ocupa mucho más y no es necesario para leer. \
             Un repositorio privado limita quién puede acceder, pero no cifra los ficheros.",
        )
        .small()
        .color(palette.ink_faint),
    );

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if ui.button("Sincronizar ahora").clicked() {
            actions.push(Action::Sync);
        }
        if ui.button("Guardar y reiniciar API").clicked() {
            actions.push(Action::RestartApi);
        }
    });
}

fn reading_tab(
    ui: &mut Ui,
    config: &mut pocket_core::config::AppConfig,
    look: &crate::theme::Look,
    app: &PocketApp,
) {
    let palette = look.palette;
    ui.label(RichText::new("Apariencia").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new("El tema de la interfaz; por defecto sigue al sistema.")
            .small()
            .color(palette.ink_soft),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        for (choice, label) in [
            (ThemeChoice::System, "Sistema"),
            (ThemeChoice::Light, "Claro"),
            (ThemeChoice::Dark, "Oscuro"),
        ] {
            ui.selectable_value(&mut config.reading.theme, choice, label);
        }
    });

    ui.add_space(16.0);
    ui.label(RichText::new("Tipografías detectadas").strong());
    let fonts = app.fonts();
    for (label, value) in [
        ("Interfaz", fonts.sans.as_deref()),
        ("Monoespaciada", fonts.mono.as_deref()),
    ] {
        ui.label(
            RichText::new(format!(
                "{label}: {}",
                value.unwrap_or("fuente por defecto de egui")
            ))
            .small()
            .color(palette.ink_soft),
        );
    }
}

fn data_tab(
    ui: &mut Ui,
    data_path: &mut String,
    look: &crate::theme::Look,
    actions: &mut Vec<Action>,
    profiles: &[pocket_core::browser_bookmarks::Profile],
) {
    let palette = look.palette;

    ui.label(RichText::new("Importar marcadores del navegador").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Open Pocket lee el fichero de marcadores de Chrome, Edge y Brave directamente de su \
             perfil: no hace falta exportar nada. Firefox guarda los suyos en una base de datos \
             que no podemos leer; en Firefox usa «Exportar marcadores a HTML» y luego «Importar HTML».",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(8.0);

    if profiles.is_empty() {
        ui.label(
            RichText::new("No se ha encontrado ningún perfil de Chrome, Edge o Brave.")
                .small()
                .color(palette.ink_faint),
        );
    } else {
        for profile in profiles {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {} marcadores",
                        profile.browser_label, profile.profile_name, profile.bookmark_count
                    ))
                    .small()
                    .color(palette.ink_soft),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Importar").small())
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(14)),
                        )
                        .clicked()
                    {
                        actions.push(Action::ImportBrowser(profile.bookmarks_path.clone()));
                    }
                });
            });
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui.button("Volver a buscar perfiles").clicked() {
            actions.push(Action::RefreshProfiles);
        }
        ui.label(
            RichText::new("Los duplicados se omiten; las carpetas se convierten en etiquetas.")
                .small()
                .color(palette.ink_faint),
        );
    });

    ui.add_space(14.0);
    ui.separator();
    ui.add_space(10.0);
    ui.label(RichText::new("Exportar a cualquier navegador").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "El HTML de marcadores lo importan Chrome, Edge, Brave y Firefox desde «Importar \
             marcadores → Archivo HTML». Se agrupa por etiqueta.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(8.0);
    ui.label("Ruta");
    ui.add(
        TextEdit::singleline(data_path)
            .desired_width(f32::INFINITY)
            .hint_text("ruta del fichero o carpeta"),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Exportar para navegadores (HTML)").clicked() {
            let mut path = std::path::PathBuf::from(data_path.as_str());
            path.set_extension("html");
            actions.push(Action::ExportBookmarks(path));
        }
        if ui.button("Importar marcadores HTML").clicked() {
            actions.push(Action::ImportBookmarks(std::path::PathBuf::from(
                data_path.clone(),
            )));
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Exportar JSON").clicked() {
            actions.push(Action::ExportJson(std::path::PathBuf::from(
                data_path.clone(),
            )));
        }
        if ui.button("Exportar carpeta").clicked() {
            actions.push(Action::ExportFolder(std::path::PathBuf::from(
                data_path.clone(),
            )));
        }
        if ui.button("Importar JSON").clicked() {
            actions.push(Action::ImportBundle(std::path::PathBuf::from(
                data_path.clone(),
            )));
        }
    });
    ui.add_space(10.0);
    ui.label(
        RichText::new(
            "Qué se guarda: título, URL, etiquetas, notas, favorito y fechas. Nada más. \
             La configuración (token incluido) vive fuera de la biblioteca.",
        )
        .small()
        .color(palette.ink_faint),
    );
}

/// Confirmation dialog for deletion.
pub fn delete_dialog(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let title = app.pending_delete_title().unwrap_or_default();
    let id = app.pending_delete_id();
    let mut confirm = false;
    let mut cancel = false;

    let frame = egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(22))
        .stroke(egui::Stroke::new(1.0, palette.line));

    egui::Modal::new(egui::Id::new("delete-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(
                RichText::new("¿Eliminar el artículo?")
                    .font(look.heading_large.clone())
                    .color(palette.ink),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "«{title}» se borrará de la biblioteca (article.json y content.md). \
                     Esta acción no se puede deshacer."
                ))
                .font(look.ui_small.clone())
                .color(palette.ink_soft),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Eliminar").color(palette.paper))
                                .fill(palette.error)
                                .corner_radius(CornerRadius::same(8)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if confirm && let Some(id) = id {
        app.push(Action::Delete(id));
    }
    if cancel || (confirm && app.pending_delete_id().is_none()) {
        app.push(Action::CancelDelete);
    }
}

/// Library health: duplicate pages and repeated sites.
pub fn duplicates(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let report = app.duplicates().cloned();
    let mut actions: Vec<Action> = Vec::new();

    let frame = egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(22))
        .stroke(egui::Stroke::new(1.0, palette.line));

    egui::Modal::new(egui::Id::new("duplicates-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(820.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Salud de la biblioteca")
                        .font(look.heading_large.clone())
                        .strong()
                        .color(palette.ink),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cerrar").clicked() {
                        actions.push(Action::CloseDuplicates);
                    }
                });
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "Duplicados son enlaces a la misma página guardados más de una vez. \
                     Los sitios repetidos no son un error: sólo muestran dónde acumulas enlaces.",
                )
                .font(look.ui_small.clone())
                .color(palette.ink_soft),
            );
            ui.add_space(10.0);

            match &report {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label("Analizando la biblioteca…");
                    });
                }
                Some(report) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 18.0;
                        stat(ui, "Páginas duplicadas", report.same_url.len(), &look);
                        stat(ui, "Sitios repetidos", report.same_domain.len(), &look);
                        stat(ui, "Sin carpeta", report.without_folder, &look);
                        stat(ui, "Sin etiquetas", report.without_tags, &look);
                    });
                    ui.add_space(10.0);
                    egui::ScrollArea::vertical()
                        .id_salt("duplicates-scroll")
                        .max_height(430.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(RichText::new("MISMA PÁGINA").small().color(palette.ink_faint));
                            if report.same_url.is_empty() {
                                ui.label(
                                    RichText::new("No hay duplicados exactos.")
                                        .small()
                                        .color(palette.ink_soft),
                                );
                            }
                            for group in &report.same_url {
                                egui::Frame::NONE
                                    .fill(palette.paper_alt)
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(&group.key)
                                                .font(look.mono.clone())
                                                .color(palette.ink_faint),
                                        );
                                        for article in &group.articles {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(article.display_title())
                                                        .font(look.ui.clone())
                                                        .color(palette.ink),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if ui.small_button("Abrir").clicked() {
                                                            actions.push(Action::OpenUrl(
                                                                article.url.clone(),
                                                            ));
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                        if group.articles.len() > 1
                                            && ui
                                                .button(RichText::new("Eliminar los duplicados").small())
                                                .clicked()
                                        {
                                            let ids = group
                                                .articles
                                                .iter()
                                                .skip(1)
                                                .map(|article| article.id.clone())
                                                .collect::<Vec<_>>();
                                            actions.push(Action::DeleteIds(ids));
                                        }
                                    });
                                ui.add_space(6.0);
                            }

                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("SITIOS CON VARIOS MARCADORES")
                                    .small()
                                    .color(palette.ink_faint),
                            );
                            if report.same_domain.is_empty() {
                                ui.label(
                                    RichText::new("Ningún dominio repetido.")
                                        .small()
                                        .color(palette.ink_soft),
                                );
                            }
                            for group in &report.same_domain {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&group.domain)
                                            .font(look.ui.clone())
                                            .color(palette.ink),
                                    );
                                    ui.label(
                                        RichText::new(format!("{} marcadores", group.articles.len()))
                                            .small()
                                            .color(palette.ink_faint),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("Ver").clicked() {
                                            actions.push(Action::FilterDomain(Some(
                                                group.domain.clone(),
                                            )));
                                            actions.push(Action::CloseDuplicates);
                                        }
                                    });
                                });
                            }
                        });
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Organizar con IA").color(egui::Color32::WHITE),
                        )
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(16)),
                    )
                    .clicked()
                {
                    actions.push(Action::CloseDuplicates);
                    actions.push(Action::OpenAi);
                }
                let changes = app.organize_changes();
                if changes > 0
                    && ui
                        .button(RichText::new(format!("Organizar automáticamente ({changes})")))
                        .on_hover_text(format!(
                            "Reagrupa los marcadores en {} carpetas con reglas (sin IA)",
                            app.organize_folders()
                        ))
                        .clicked()
                {
                    actions.push(Action::OrganizeRules);
                }
                let ready = app.tag_folders_ready();
                if ready > 0
                    && ui
                        .button(RichText::new(format!(
                            "Crear carpetas desde etiquetas ({ready})"
                        )))
                        .on_hover_text(
                            "Usa la primera etiqueta de cada marcador sin carpeta como carpeta",
                        )
                        .clicked()
                {
                    actions.push(Action::FolderFromTags);
                }
                ui.label(
                    RichText::new("El asistente propone carpetas, etiquetas y duplicados; tú decides qué aplicar.")
                        .small()
                        .color(palette.ink_faint),
                );
            });
        });

    for action in actions {
        app.push(action);
    }
}

fn stat(ui: &mut Ui, label: &str, value: usize, look: &crate::theme::Look) {
    ui.vertical(|ui| {
        ui.label(
            RichText::new(value.to_string())
                .font(egui::FontId::new(20.0, egui::FontFamily::Proportional))
                .strong()
                .color(look.palette.ink),
        );
        ui.label(RichText::new(label).small().color(look.palette.ink_faint));
    });
}

/// Preview and apply an AI organisation plan.
pub fn ai(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let (busy, plan, error, scope_unfiled, enabled, limit) = app.ai_state();
    let plan = plan.cloned();
    let error = error.map(str::to_string);
    let ready = app.config().ai.is_ready();
    let model = app.config().ai.model.clone();
    let mut actions: Vec<Action> = Vec::new();
    let mut limit_value = limit;
    let mut scope = scope_unfiled;

    let frame = egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(22))
        .stroke(egui::Stroke::new(1.0, palette.line));

    egui::Modal::new(egui::Id::new("ai-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(780.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Organizar con IA")
                        .font(look.heading_large.clone())
                        .strong()
                        .color(palette.ink),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cerrar").clicked() {
                        actions.push(Action::CloseAi);
                    }
                });
            });

            if !ready {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if enabled {
                        "El asistente está activado pero falta la clave o el modelo."
                    } else {
                        "El asistente está desactivado."
                    })
                    .color(palette.ink_soft),
                );
                ui.add_space(10.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Configurar el asistente").color(egui::Color32::WHITE),
                        )
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(16)),
                    )
                    .clicked()
                {
                    actions.push(Action::OpenAiSettings);
                }
                return;
            }

            ui.label(
                RichText::new(format!(
                    "Modelo: {model} · se envían sólo título, URL, carpeta y etiquetas."
                ))
                .font(look.ui_small.clone())
                .color(palette.ink_faint),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut scope, false, "Toda la biblioteca");
                ui.selectable_value(&mut scope, true, "Solo sin carpeta");
                ui.add_space(12.0);
                ui.label("Marcadores por petición");
                if ui
                    .add(egui::DragValue::new(&mut limit_value).range(5..=200))
                    .changed()
                {
                    actions.push(Action::SetAiLimit(limit_value));
                }
                ui.add_space(10.0);
                let run = ui.add_enabled(
                    !busy,
                    egui::Button::new(RichText::new("Analizar").color(egui::Color32::WHITE))
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(16)),
                );
                if run.clicked() {
                    if scope != scope_unfiled {
                        actions.push(Action::SetAiScope(scope));
                    }
                    actions.push(Action::AiRun);
                }
                if busy {
                    ui.add(egui::Spinner::new());
                }
            });

            if let Some(error) = &error {
                ui.add_space(6.0);
                ui.label(RichText::new(error).small().color(palette.error));
            }

            ui.add_space(8.0);
            ui.separator();
            match &plan {
                None => {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "El modelo devolverá una propuesta. No se escribe nada hasta que pulses Aplicar.",
                        )
                        .small()
                        .color(palette.ink_soft),
                    );
                }
                Some(plan) => {
                    if !plan.summary.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(&plan.summary)
                                .font(look.ui.clone())
                                .color(palette.ink_soft),
                        );
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "{} cambios de carpeta/etiquetas · {} grupos de duplicados",
                            plan.changes.len(),
                            plan.duplicates.len()
                        ))
                        .small()
                        .color(palette.ink_faint),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("ai-plan-scroll")
                        .max_height(320.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for change in plan.changes.iter().take(40) {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(app.bookmark_title(&change.id))
                                            .font(look.ui.clone())
                                            .color(palette.ink),
                                    );
                                    if let Some(folder) = &change.folder {
                                        ui.label(
                                            RichText::new(format!("→ {folder}"))
                                                .small()
                                                .color(palette.accent),
                                        );
                                    }
                                    if let Some(tags) = &change.tags {
                                        ui.label(
                                            RichText::new(format!("#{}", tags.join(" #")))
                                                .small()
                                                .color(palette.ink_faint),
                                        );
                                    }
                                });
                            }
                            if !plan.duplicates.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("POSIBLES DUPLICADOS")
                                        .small()
                                        .color(palette.ink_faint),
                                );
                                for group in &plan.duplicates {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} — {}",
                                            group
                                                .ids
                                                .iter()
                                                .map(|id| app.bookmark_title(id))
                                                .collect::<Vec<_>>()
                                                .join(" · "),
                                            group.reason
                                        ))
                                        .small()
                                        .color(palette.ink_soft),
                                    );
                                }
                            }
                        });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let apply = ui.add_enabled(
                            !busy && !plan.changes.is_empty(),
                            egui::Button::new(
                                RichText::new(format!("Aplicar {} cambios", plan.changes.len()))
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(16)),
                        );
                        if apply.clicked() {
                            actions.push(Action::AiApply);
                        }
                        if ui.button("Descartar propuesta").clicked() {
                            actions.push(Action::CloseAi);
                        }
                        ui.label(
                            RichText::new("Los duplicados no se borran solos.")
                                .small()
                                .color(palette.ink_faint),
                        );
                    });
                }
            }
        });

    for action in actions {
        app.push(action);
    }
}

fn ai_tab(
    ui: &mut Ui,
    config: &mut pocket_core::config::AppConfig,
    look: &crate::theme::Look,
    app: &PocketApp,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Asistente para organizar").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Open Pocket no incluye un modelo: conectas tu propio servicio. Con OpenCode Go basta \
             una clave; cualquier API compatible con OpenAI (OpenRouter, un servidor local) también \
             funciona. La clave se guarda en la configuración local, nunca en la biblioteca.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(10.0);
    ui.checkbox(&mut config.ai.enabled, "Activar el asistente");

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label("Proveedor");
        let previous = config.ai.provider;
        egui::ComboBox::from_id_salt("ai-provider")
            .selected_text(config.ai.provider.label())
            .width(200.0)
            .show_ui(ui, |ui| {
                for provider in [
                    pocket_core::ai::AiProvider::OpenCodeGo,
                    pocket_core::ai::AiProvider::OpenAiCompatible,
                ] {
                    ui.selectable_value(&mut config.ai.provider, provider, provider.label());
                }
            });
        if previous != config.ai.provider {
            config.ai.base_url = config.ai.provider.default_base_url().to_string();
        }
    });

    ui.add_space(6.0);
    ui.label("Dirección base");
    ui.add(
        TextEdit::singleline(&mut config.ai.base_url)
            .desired_width(f32::INFINITY)
            .hint_text("https://opencode.ai/inference/go/v1"),
    );

    ui.add_space(6.0);
    ui.label("Clave de API");
    ui.add(
        TextEdit::singleline(&mut config.ai.api_key)
            .password(true)
            .desired_width(f32::INFINITY)
            .hint_text("se guarda en tu configuración local"),
    );

    ui.add_space(6.0);
    ui.label("Modelo");
    ui.horizontal(|ui| {
        ui.add(
            TextEdit::singleline(&mut config.ai.model)
                .desired_width(260.0)
                .hint_text("deepseek-v4-flash"),
        );
        if ui.button("Listar modelos").clicked() {
            actions.push(Action::AiSaveAndModels(Box::new(config.ai.clone())));
        }
        if !app.ai_models().is_empty() {
            egui::ComboBox::from_id_salt("ai-model-pick")
                .selected_text("Elegir de la lista")
                .width(260.0)
                .show_ui(ui, |ui| {
                    for model in app.ai_models() {
                        if ui.button(&model.id).clicked() {
                            config.ai.model = model.id.clone();
                        }
                    }
                });
        }
    });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label("Marcadores por petición");
        ui.add(egui::DragValue::new(&mut config.ai.max_items).range(5..=200));
        ui.add_space(12.0);
        ui.label("Temperatura");
        ui.add(egui::Slider::new(&mut config.ai.temperature, 0.0..=1.0).fixed_decimals(1));
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if ui.button("Probar el modelo").clicked() {
            actions.push(Action::AiSaveAndTest(Box::new(config.ai.clone())));
        }
        ui.label(
            RichText::new("Guarda los ajustes para usar el asistente desde el botón IA.")
                .small()
                .color(palette.ink_faint),
        );
    });
    if let Some(error) = app.ai_state().2 {
        ui.label(RichText::new(error).small().color(palette.error));
    }
}

fn extension_tab(
    ui: &mut Ui,
    look: &crate::theme::Look,
    app: &PocketApp,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Instalar la extensión en el navegador").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "La extensión guarda la pestaña actual con un clic. Se carga desde la carpeta del \
             proyecto (modo desarrollador): no hay que publicarla en ninguna tienda.",
        )
        .small()
        .color(palette.ink_soft),
    );

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("1.").strong());
        ui.label("Compílala una vez:");
    });
    ui.label(
        RichText::new("cd extension && pnpm install && pnpm build")
            .font(look.mono.clone())
            .color(palette.ink),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("2.").strong());
        ui.label(
            "En Chrome, Edge o Brave abre la página de extensiones, activa el modo de \
             desarrollador y pulsa «Cargar descomprimida».",
        );
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("3.").strong());
        ui.label("Elige esta carpeta:");
    });
    ui.horizontal(|ui| {
        let path = app.extension_dir();
        ui.label(
            RichText::new(path.display().to_string())
                .font(look.mono.clone())
                .color(palette.ink_soft),
        );
        if ui.small_button("Abrir").clicked() {
            actions.push(Action::OpenFolder(path));
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("4.").strong());
        ui.label("En las opciones de la extensión pega la dirección y el token:");
    });
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(app.config().api.base_url())
                .font(look.mono.clone())
                .color(palette.ink),
        );
        if ui.small_button("Copiar dirección").clicked() {
            actions.push(Action::CopyText(app.config().api.base_url()));
        }
    });
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(mask(&app.config().api.token))
                .font(look.mono.clone())
                .color(palette.ink),
        );
        if ui.small_button("Copiar token").clicked() {
            actions.push(Action::CopyText(app.config().api.token.clone()));
        }
    });
    ui.label(
        RichText::new(
            "Chrome: chrome://extensions · Edge: edge://extensions · Brave: brave://extensions",
        )
        .small()
        .color(palette.ink_faint),
    );

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);
    ui.label(
        RichText::new(
            "Firefox: compila con `pnpm build:firefox` y carga el complemento temporal desde \
             about:debugging → «Cargar complemento temporal».",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.label(
        RichText::new(
            "Si el puerto o el token cambian, actualízalos también en las opciones de la extensión.",
        )
        .small()
        .color(palette.ink_faint),
    );
}

fn mask(token: &str) -> String {
    if token.len() <= 6 {
        return "…".to_string();
    }
    format!("{}…{}", &token[..4], &token[token.len() - 4..])
}

/// Version line shared by the settings modal footer.
#[allow(dead_code)]
pub fn version_label() -> String {
    format!("Open Pocket {VERSION}")
}
