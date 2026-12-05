//! Details pane for one bookmark: title, URL, tags and notes.
//!
//! This is not a reader: Open Pocket stores links, and the page itself is opened
//! in the browser with one click. The pane is deliberately short so the list and
//! the details are both visible.

use egui::{CornerRadius, Key, Margin, RichText, TextEdit, Ui, vec2};
use pocket_core::model::Status;

use crate::app::{Action, PocketApp};
use crate::theme::Look;
use crate::ui::{chip, hairline, url_host};

/// Render the details of the selected bookmark.
pub fn details(ui: &mut Ui, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;

    let Some(id) = app.selected().map(str::to_string) else {
        empty_state(ui, app, &look);
        return;
    };

    let article = app.reader().article.take();
    let Some(stored) = article else {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.add(egui::Spinner::new());
        });
        return;
    };

    let mut actions: Vec<Action> = Vec::new();
    let meta = &stored.meta;
    let archived = meta.status == Status::Archived;
    let saved = pocket_core::time::human_date(&meta.saved_at);
    let panel_width = ui.max_rect().width();
    let maxw = (panel_width - 110.0).clamp(300.0, 760.0);

    egui::ScrollArea::vertical()
        .id_salt(("details", id.clone()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 52,
                    right: 24,
                    top: 30,
                    bottom: 30,
                })
                .show(ui, |ui| {
                    ui.set_max_width(maxw);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.spacing_mut().item_spacing.y = 10.0;

                    // Title.
                    ui.label(
                        RichText::new(meta.display_title())
                            .font(look.heading_large.clone())
                            .strong()
                            .color(palette.ink),
                    );

                    // URL.
                    ui.add(
                        egui::Label::new(
                            RichText::new(&meta.url)
                                .font(look.ui_small.clone())
                                .color(palette.accent),
                        )
                        .truncate()
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_text("Abrir en el navegador")
                    .clicked()
                    .then(|| actions.push(Action::OpenUrl(meta.url.clone())));

                    // Meta line.
                    let mut parts = vec![url_host(&meta.url), format!("guardado el {saved}")];
                    if !meta.tags.is_empty() {
                        parts.push(format!(
                            "{} etiqueta{}",
                            meta.tags.len(),
                            if meta.tags.len() == 1 { "" } else { "s" }
                        ));
                    }
                    if archived {
                        parts.push("archivado".to_string());
                    }
                    ui.label(
                        RichText::new(parts.join("  ·  "))
                            .font(look.ui_small.clone())
                            .color(palette.ink_faint),
                    );

                    ui.add_space(4.0);
                    // Folder: always a visible input, always a picker, always a button.
                    ui.label(
                        RichText::new("CARPETA")
                            .font(look.ui_small.clone())
                            .color(palette.ink_faint),
                    );
                    let mut move_to: Option<String> = None;
                    ui.horizontal(|ui| {
                        let draft = app.reader().folder_draft.trim().to_string();
                        let field = ui.add(
                            TextEdit::singleline(&mut app.reader().folder_draft)
                                .hint_text("Nueva carpeta (p. ej. Trabajo/Clientes)")
                                .desired_width(260.0)
                                .margin(Margin::symmetric(8, 5)),
                        );
                        if app.reader().focus_folder {
                            field.request_focus();
                            app.reader().focus_folder = false;
                        }
                        let submitted =
                            field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                        let exists = app
                            .folders()
                            .iter()
                            .any(|folder| folder.path == draft.as_str());
                        let action = if draft.is_empty() {
                            if meta.folder.is_some() {
                                "Quitar carpeta"
                            } else {
                                "Crear carpeta"
                            }
                        } else if exists {
                            "Mover"
                        } else {
                            "Crear carpeta"
                        };
                        let enabled = !draft.is_empty() || meta.folder.is_some();
                        if ui.add_enabled(enabled, egui::Button::new(action)).clicked() || submitted
                        {
                            move_to = Some(draft.clone());
                        }
                        ui.menu_button("Elegir…", |ui| {
                            ui.label(RichText::new("Mover a").small().color(palette.ink_faint));
                            if ui.button("Sin carpeta").clicked() {
                                move_to = Some(String::new());
                                ui.close();
                            }
                            let folders = app.folders().to_vec();
                            if folders.is_empty() {
                                ui.label(
                                    RichText::new("Aún no hay carpetas")
                                        .small()
                                        .color(palette.ink_faint),
                                );
                            }
                            for folder in folders {
                                if ui.button(&folder.path).clicked() {
                                    move_to = Some(folder.path.clone());
                                    ui.close();
                                }
                            }
                        });
                    });
                    if let Some(path) = move_to {
                        actions.push(Action::SetFolder(id.clone(), path));
                    }

                    ui.add_space(4.0);
                    // Primary action + quick toggles.
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let open = ui.add(
                            egui::Button::new(
                                RichText::new("Abrir en el navegador")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(18))
                            .min_size(vec2(196.0, 36.0)),
                        );
                        if open.clicked() {
                            actions.push(Action::OpenUrl(meta.url.clone()));
                        }

                        let star = if meta.favorite {
                            "★ Favorito"
                        } else {
                            "☆ Favorito"
                        };
                        if chip(ui, star, &look, meta.favorite).clicked() {
                            actions.push(Action::ToggleFavorite(id.clone()));
                        }

                        let archive_label = if archived { "Desarchivar" } else { "Archivar" };
                        if chip(ui, archive_label, &look, archived).clicked() {
                            actions.push(Action::Archive(id.clone()));
                        }

                        if chip(ui, "Copiar URL", &look, false).clicked() {
                            actions.push(Action::CopyText(meta.url.clone()));
                        }
                        if app.sync().has_remote {
                            let sync_label = if meta.sync_excluded {
                                "Excluido de sync"
                            } else {
                                "Incluido en sync"
                            };
                            if chip(ui, sync_label, &look, meta.sync_excluded).clicked() {
                                actions.push(Action::ToggleSyncExcluded(id.clone()));
                            }
                        }
                    });

                    ui.add_space(6.0);
                    hairline(ui, &look);
                    ui.add_space(8.0);

                    // Tags.
                    ui.label(
                        RichText::new("ETIQUETAS")
                            .font(look.ui_small.clone())
                            .color(palette.ink_faint),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for tag in meta.tags.clone() {
                            let response = chip(ui, &format!("#{}  ×", tag), &look, false);
                            if response.clicked() {
                                actions.push(Action::RemoveTag(id.clone(), tag.clone()));
                            }
                            response.on_hover_text("Quitar etiqueta");
                        }
                        let draft = app.reader().tags_draft.trim().to_string();
                        let field = ui.add(
                            TextEdit::singleline(&mut app.reader().tags_draft)
                                .hint_text("+ etiqueta")
                                .desired_width(120.0)
                                .frame(false),
                        );
                        let submitted =
                            field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                        if submitted && !draft.is_empty() {
                            actions.push(Action::AddTag(id.clone(), draft));
                        }
                    });

                    ui.add_space(6.0);
                    hairline(ui, &look);
                    ui.add_space(8.0);

                    // Notes.
                    ui.label(
                        RichText::new("NOTAS")
                            .font(look.ui_small.clone())
                            .color(palette.ink_faint),
                    );
                    let response = ui.add(
                        TextEdit::multiline(&mut app.reader().notes)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .hint_text("Por qué lo guardaste, qué quieres hacer con este enlace…"),
                    );
                    if response.changed() {
                        app.reader().notes_dirty = true;
                    }
                    ui.horizontal(|ui| {
                        let dirty = app.reader().notes_dirty;
                        let save = ui.add_enabled(
                            dirty,
                            egui::Button::new(RichText::new("Guardar notas").small())
                                .fill(if dirty { palette.accent } else { palette.line })
                                .corner_radius(CornerRadius::same(14)),
                        );
                        let shortcut = ui.input(|input| {
                            input.modifiers.command && input.key_pressed(Key::Enter)
                        });
                        if (save.clicked() || shortcut) && dirty {
                            actions.push(Action::SaveNotes(id.clone(), app.reader().notes.clone()));
                        }
                        ui.label(
                            RichText::new("Ctrl+Enter para guardar")
                                .small()
                                .color(palette.ink_faint),
                        );
                    });

                    ui.add_space(10.0);
                    hairline(ui, &look);
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("id {}", meta.id))
                                .font(look.mono.clone())
                                .color(palette.ink_faint),
                        );
                        ui.add_space(10.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Eliminar marcador")
                                        .small()
                                        .color(palette.error),
                                )
                                .fill(egui::Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE),
                            )
                            .clicked()
                        {
                            actions.push(Action::AskDelete(id.clone()));
                        }
                    });
                });
        });

    app.reader().article = Some(stored);
    for action in actions {
        app.push(action);
    }
}

fn empty_state(ui: &mut Ui, app: &mut PocketApp, look: &Look) {
    let palette = look.palette;
    ui.add_space(ui.available_height() * 0.24);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("Tus marcadores, en tus ficheros")
                .font(look.heading_large.clone())
                .strong()
                .color(palette.ink),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(
                "Guarda enlaces, etiquétalos y encuéntralos sin conexión.\n\
                 Puedes importar los marcadores de Chrome, Edge o Brave y exportarlos a cualquier navegador.",
            )
            .font(look.ui.clone())
            .color(palette.ink_soft),
        );
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 430.0).max(0.0) / 2.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Añadir un enlace").color(egui::Color32::WHITE))
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(18))
                        .min_size(vec2(150.0, 36.0)),
                )
                .clicked()
            {
                app.push(Action::OpenAdd);
            }
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Importar marcadores").color(palette.ink_soft))
                        .fill(palette.paper_alt)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(CornerRadius::same(18))
                        .min_size(vec2(0.0, 36.0)),
                )
                .clicked()
            {
                app.push(Action::OpenDataSettings);
            }
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Ver la carpeta").color(palette.ink_soft))
                        .fill(palette.paper_alt)
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(CornerRadius::same(18))
                        .min_size(vec2(0.0, 36.0)),
                )
                .clicked()
            {
                app.push(Action::OpenFolder(app.config().library_path()));
            }
        });
    });
}

/// Layout helper kept for the tests that assert the pane never overflows.
#[allow(dead_code)]
fn content_width(panel_width: f32) -> f32 {
    (panel_width - 110.0).clamp(300.0, 760.0)
}
