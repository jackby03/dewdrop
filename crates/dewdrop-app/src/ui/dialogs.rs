//! Modal dialogs: add a URL, settings and delete confirmation.

use dewdrop_core::VERSION;
use dewdrop_core::config::{SyncProvider, Theme as ThemeChoice, is_loopback_host};
use egui::{Align, CornerRadius, Layout, Margin, RichText, ScrollArea, TextEdit, Ui, vec2};

use crate::app::{Action, DewdropApp, SettingsTab};
use crate::ui::hairline;

/// Settings modal.
pub fn settings(ctx: &egui::Context, app: &mut DewdropApp) {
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
                        .max_height(520.0)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                        )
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
    app: &DewdropApp,
    config: &dewdrop_core::config::AppConfig,
    look: &crate::theme::Look,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Where your library lives").strong());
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
        if ui.button("Rebuild index").clicked() {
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
            "Each item is a folder with article.json and content.md. If you uninstall Dewdrop, \
             puedes seguir abriendo los ficheros con cualquier editor.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!("Config: {}", app.config_path().display()))
            .small()
            .font(look.mono.clone())
            .color(palette.ink_faint),
    );
}

fn api_tab(
    ui: &mut Ui,
    app: &DewdropApp,
    config: &mut dewdrop_core::config::AppConfig,
    look: &crate::theme::Look,
) {
    let palette = look.palette;
    ui.label(RichText::new("Local API for the extension").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Only listens on this computer (loopback) and requires the token below. \
             No data leaves to the Internet here.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(10.0);
    ui.checkbox(&mut config.api.enabled, "Enable API when opening the app");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Address");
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
            RichText::new("The API can only listen on 127.0.0.1, ::1, or localhost.")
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
            "Paste this address and token into the extension: {}",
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
    config: &mut dewdrop_core::config::AppConfig,
    look: &crate::theme::Look,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Repositorio Git opcional").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Puedes usar un repositorio privado de GitHub o GitLab, o cualquier otro Git. \
             Dewdrop does not store credentials: use your credential manager or SSH key.",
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
            .hint_text("git@github.com:tu-usuario/dewdrop.git")
            .desired_width(f32::INFINITY),
    );
    if let Some(remote) = config
        .sync
        .remote
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
        && let Err(err) = dewdrop_core::config::validate_remote(remote)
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
        ui.checkbox(&mut config.sync.auto, "Sync automatically");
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
            "Original HTML takes much more space and is not needed for reading. \
             A private repository limits who can access it, but does not encrypt files.",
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
    config: &mut dewdrop_core::config::AppConfig,
    look: &crate::theme::Look,
    app: &DewdropApp,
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
    ui.label(RichText::new("Detected fonts").strong());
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
    profiles: &[dewdrop_core::browser_bookmarks::Profile],
) {
    let palette = look.palette;

    ui.label(RichText::new("Importar marcadores del navegador").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Dewdrop reads Chrome, Edge, and Brave bookmark files directly from their \
             perfil: no hace falta exportar nada. Firefox guarda los suyos en una base de datos \
             que no podemos leer; en Firefox usa «Exportar marcadores a HTML» y luego «Importar HTML».",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(8.0);

    if profiles.is_empty() {
        ui.label(
            RichText::new("No Chrome, Edge, or Brave profile was found.")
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
    ui.add_space(10.0);
    ui.label(RichText::new("Raindrop").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Importa el HTML, CSV o JSON que exporta Raindrop.io (Ajustes → Exportar) y vuelve a \
             exportar en los mismos formatos. Se conservan colecciones, etiquetas, notas y highlights.",
        )
        .small()
        .color(palette.ink_soft),
    );
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Importar de Raindrop…").clicked() {
            actions.push(Action::ImportRaindrop(std::path::PathBuf::from(
                data_path.clone(),
            )));
        }
        if ui.button("Exportar JSON de Raindrop").clicked() {
            let mut path = std::path::PathBuf::from(data_path.as_str());
            path.set_extension("json");
            actions.push(Action::ExportRaindropJson(path));
        }
        if ui.button("Exportar CSV de Raindrop").clicked() {
            let mut path = std::path::PathBuf::from(data_path.as_str());
            path.set_extension("csv");
            actions.push(Action::ExportRaindropCsv(path));
        }
        if ui.button("Exportar TXT de Raindrop").clicked() {
            let mut path = std::path::PathBuf::from(data_path.as_str());
            path.set_extension("txt");
            actions.push(Action::ExportRaindropTxt(path));
        }
    });
    ui.add_space(12.0);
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
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Copia de seguridad…").clicked() {
            actions.push(Action::Backup(std::path::PathBuf::from(data_path.clone())));
        }
        if ui.button("Restaurar copia…").clicked() {
            actions.push(Action::RestoreBackup(std::path::PathBuf::from(
                data_path.clone(),
            )));
        }
    });
    ui.label(
        RichText::new(
            "La copia se guarda en la ruta indicada (se crea una subcarpeta con la fecha); \
             para restaurar, indica la carpeta de la copia.",
        )
        .small()
        .color(palette.ink_faint),
    );
    ui.add_space(10.0);
    ui.label(
        RichText::new(
            "What is saved: title, URL, description, notes, collection, tags, highlights, \
             cover, and dates. Nothing else. Config (including token) lives outside the library.",
        )
        .small()
        .color(palette.ink_faint),
    );
}

/// Library health: duplicate pages and repeated sites.
pub fn duplicates(ctx: &egui::Context, app: &mut DewdropApp) {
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
                    "Duplicates are links to the same page saved more than once. \
                     Repeated sites are not an error: they just show where you accumulate links.",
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
                        stat(ui, "Duplicate pages", report.same_url.len(), &look);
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
                            ui.label(RichText::new("SAME PAGE").small().color(palette.ink_faint));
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
                                    RichText::new("No repeated domains.")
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
                        .button(RichText::new(format!("Auto-organize ({changes})")))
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
                    RichText::new("The assistant suggests folders, tags, and duplicates; you decide what to apply.")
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
pub fn ai(ctx: &egui::Context, app: &mut DewdropApp) {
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
                        "The assistant is enabled, but the API key or model is missing."
                    } else {
                        "The assistant is disabled."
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
                    "Model: {model} · only title, URL, folder, and tags are sent."
                ))
                .font(look.ui_small.clone())
                .color(palette.ink_faint),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut scope, false, "Toda la biblioteca");
                ui.selectable_value(&mut scope, true, "Solo sin carpeta");
                ui.add_space(12.0);
                ui.label("Bookmarks per request");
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
                            "The model will return a proposal. Nothing is written until you click Apply.",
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
    config: &mut dewdrop_core::config::AppConfig,
    look: &crate::theme::Look,
    app: &DewdropApp,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Asistente para organizar").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "Dewdrop does not include a model: you connect your own service. With OpenCode Go \
             one key is enough; any OpenAI-compatible API (OpenRouter, local server) also \
             works. The key is saved in local config, never in the library.",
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
                    dewdrop_core::ai::AiProvider::OpenCodeGo,
                    dewdrop_core::ai::AiProvider::OpenAiCompatible,
                ] {
                    ui.selectable_value(&mut config.ai.provider, provider, provider.label());
                }
            });
        if previous != config.ai.provider {
            config.ai.base_url = config.ai.provider.default_base_url().to_string();
        }
    });

    ui.add_space(6.0);
    ui.label("Base URL");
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
            .hint_text("saved in your local config"),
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
            RichText::new("Save settings to use the assistant from the AI button.")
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
    app: &DewdropApp,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    ui.label(RichText::new("Install the browser extension").strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "The extension saves the current tab in one click. Load it from the repository's \
             proyecto (modo desarrollador): no hay que publicarla en ninguna tienda.",
        )
        .small()
        .color(palette.ink_soft),
    );

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("1.").strong());
        ui.label("Build it once:");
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
            "In Chrome, Edge, or Brave open the extensions page, enable Developer \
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
        ui.label("In the extension options paste the address and token:");
    });
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(app.config().api.base_url())
                .font(look.mono.clone())
                .color(palette.ink),
        );
        if ui.small_button("Copy address").clicked() {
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
            "If the port or token changes, update them in the extension options as well.",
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
    format!("Dewdrop {VERSION}")
}
