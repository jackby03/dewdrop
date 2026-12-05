//! The reading pane: article header, metadata, tags, notes and the body.

use egui::{Align, CornerRadius, Key, Layout, Margin, RichText, TextEdit, Ui, vec2};
use pocket_core::model::Status;

use crate::app::{Action, PocketApp};
use crate::markdown;
use crate::theme::Look;
use crate::ui::{chip, hairline, status_color, url_host};

/// Render the reading pane.
pub fn reader(ui: &mut Ui, app: &mut PocketApp) {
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
    let mut notes_open = app.reader().notes_open;
    let scroll_to_top = app.reader().scroll_to_top;

    let meta = &stored.meta;
    let saved = pocket_core::time::human_date(&meta.saved_at);

    // Hairline separating the list column from the reading pane.
    let bounds = ui.max_rect();
    ui.painter().vline(
        bounds.left() + 0.5,
        bounds.y_range(),
        egui::Stroke::new(1.0, palette.line),
    );

    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(("reader", id.clone()))
        .auto_shrink([false, false]);
    if scroll_to_top {
        scroll = scroll.vertical_scroll_offset(0.0);
    }

    scroll.show(ui, |ui| {
        ui.add_space(30.0);
        let avail = ui.available_width();
        let maxw = look.max_line_width.min((avail - 56.0).max(320.0));
        let pad = ((avail - maxw) / 2.0).max(24.0);

        ui.horizontal_top(|ui| {
            ui.add_space(pad);
            ui.allocate_ui_with_layout(vec2(maxw, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;

                // Title.
                ui.label(
                    RichText::new(meta.display_title())
                        .font(look.serif_title.clone())
                        .color(palette.ink),
                );

                // Meta line.
                let mut parts = Vec::new();
                if let Some(site) = meta.site_name.clone().filter(|site| !site.is_empty()) {
                    parts.push(site);
                } else {
                    parts.push(url_host(&meta.url));
                }
                if let Some(author) = meta.author.clone().filter(|author| !author.is_empty()) {
                    parts.push(author);
                }
                if let Some(published) = meta.published_at.as_deref() {
                    parts.push(pocket_core::time::human_date(published));
                }
                parts.push(format!(
                    "{} min de lectura",
                    meta.reading_minutes.unwrap_or(1).max(1)
                ));
                parts.push(format!("{} palabras", meta.word_count.unwrap_or(0)));
                ui.label(
                    RichText::new(parts.join("  ·  "))
                        .font(look.sans_small.clone())
                        .color(palette.ink_soft),
                );

                ui.add_space(2.0);
                // Status + actions.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for status in Status::ALL {
                        let active = meta.status == status;
                        if chip(ui, status.label(), &look, active).clicked() && !active {
                            actions.push(Action::SetStatus(id.clone(), status));
                        }
                    }
                    ui.add_space(6.0);
                    let favorite = if meta.favorite {
                        "★ Favorito"
                    } else {
                        "☆ Favorito"
                    };
                    if chip(ui, favorite, &look, meta.favorite).clicked() {
                        actions.push(Action::ToggleFavorite(id.clone()));
                    }
                    if chip(ui, "Notas", &look, notes_open).clicked() {
                        notes_open = !notes_open;
                    }
                    if chip(ui, "Abrir original", &look, false).clicked() {
                        actions.push(Action::OpenUrl(meta.url.clone()));
                    }
                    ui.menu_button(RichText::new("Más").small(), |ui| {
                        if ui.button("Copiar texto del artículo").clicked() {
                            actions.push(Action::CopyText(stored.content.clone()));
                        }
                        if ui.button("Copiar URL").clicked() {
                            actions.push(Action::CopyText(meta.url.clone()));
                        }
                        let excluded = meta.sync_excluded;
                        if ui
                            .button(if excluded {
                                "Volver a sincronizar este artículo"
                            } else {
                                "Excluir de la sincronización"
                            })
                            .clicked()
                        {
                            actions.push(Action::ToggleSyncExcluded(id.clone()));
                        }
                        ui.separator();
                        if ui.button("Eliminar artículo").clicked() {
                            actions.push(Action::AskDelete(id.clone()));
                        }
                    });
                });

                // Tags.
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
                            .desired_width(110.0)
                            .frame(false),
                    );
                    let submitted = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                    if submitted && !draft.trim().is_empty() {
                        actions.push(Action::AddTag(id.clone(), draft.clone()));
                    }
                    if meta.sync_excluded {
                        ui.label(
                            RichText::new("excluido de sync")
                                .small()
                                .color(palette.warn),
                        );
                    }
                });

                ui.add_space(6.0);
                hairline(ui, &look);
                ui.add_space(6.0);

                // Notes editor.
                if notes_open {
                    egui::Frame::NONE
                        .fill(palette.paper_alt)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("TUS NOTAS").small().color(palette.ink_faint));
                            ui.add_space(4.0);
                            let response = ui.add(
                                TextEdit::multiline(&mut app.reader().notes)
                                    .desired_rows(5)
                                    .desired_width(f32::INFINITY)
                                    .frame(false)
                                    .hint_text("Qué te interesa de este artículo, por qué lo guardaste…"),
                            );
                            if response.changed() {
                                app.reader().notes_dirty = true;
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let dirty = app.reader().notes_dirty;
                                let save = ui.add_enabled(
                                    dirty,
                                    egui::Button::new(RichText::new("Guardar notas").small())
                                        .fill(if dirty { palette.accent } else { palette.line })
                                        .corner_radius(CornerRadius::same(7)),
                                );
                                let save_shortcut =
                                    ui.input(|input| input.modifiers.command && input.key_pressed(Key::Enter));
                                if (save.clicked() || save_shortcut) && dirty {
                                    actions.push(Action::SaveNotes(
                                        id.clone(),
                                        app.reader().notes.clone(),
                                    ));
                                }
                                if ui
                                    .button(RichText::new("Cerrar").small())
                                    .clicked()
                                {
                                    notes_open = false;
                                }
                                ui.label(
                                    RichText::new("Ctrl+Enter para guardar")
                                        .small()
                                        .color(palette.ink_faint),
                                );
                            });
                        });
                    ui.add_space(4.0);
                }

                // Body.
                if stored.content.trim().is_empty() {
                    egui::Frame::NONE
                        .fill(palette.paper_alt)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "No se pudo guardar el texto de esta página, sólo el enlace. \
                                     Puedes abrirla en el navegador y volver a guardarla desde la extensión.",
                                )
                                .font(look.body_small.clone())
                                .color(palette.ink_soft),
                            );
                            if ui.button("Abrir la página original").clicked() {
                                actions.push(Action::OpenUrl(meta.url.clone()));
                            }
                        });
                } else {
                    markdown::render(ui, &stored.content, &look);
                }

                // Footer.
                ui.add_space(24.0);
                hairline(ui, &look);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let dot = status_color(meta.status, &look);
                    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.5, dot);
                    ui.label(
                        RichText::new(format!("Guardado el {saved} desde {}", url_host(&meta.url)))
                            .small()
                            .color(palette.ink_faint),
                    );
                });
                ui.add_space(40.0);
            });
        });
    });

    // Restore state taken at the top of the frame.
    app.reader().article = Some(stored);
    app.reader().notes_open = notes_open;
    app.reader().scroll_to_top = false;
    for action in actions {
        app.push(action);
    }
}

fn empty_state(ui: &mut Ui, app: &mut PocketApp, look: &Look) {
    let palette = look.palette;
    ui.add_space(ui.available_height() * 0.28);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("Tu lectura, en tus archivos")
                .font(look.serif_title.clone())
                .color(palette.ink),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "Open Pocket guarda cada artículo como un fichero que puedes abrir sin la aplicación.\n\
                 Sin cuentas, sin servidores: sólo tu biblioteca y, si quieres, un repositorio Git.",
            )
            .font(look.sans.clone())
            .color(palette.ink_soft),
        );
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 240.0).max(0.0) / 2.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Añadir una URL").color(palette.paper))
                        .fill(palette.accent)
                        .corner_radius(CornerRadius::same(9))
                        .min_size(vec2(120.0, 34.0)),
                )
                .clicked()
            {
                app.push(Action::OpenAdd);
            }
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Ver la biblioteca").color(palette.ink_soft))
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::new(1.0, palette.line))
                        .corner_radius(CornerRadius::same(9))
                        .min_size(vec2(0.0, 34.0)),
                )
                .clicked()
            {
                app.push(Action::OpenFolder(app.config().library_path()));
            }
        });
    });
}
