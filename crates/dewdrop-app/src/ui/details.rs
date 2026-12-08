//! Right pane: editable details, cover, tags and highlights.

use dewdrop_core::ArticleKind;
use dewdrop_core::highlights::HighlightColor;
use egui::{
    Align, Button, Color32, CornerRadius, FontId, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, vec2,
};

use crate::app::{Action, DewdropApp};
use crate::theme::Look;
use crate::ui::{
    chip, ghost_button, hairline, highlight_color, paint_placeholder, paint_texture,
    primary_button, truncate, url_host,
};

/// Draw the details of the selected bookmark.
pub fn details(ui: &mut Ui, app: &mut DewdropApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let Some(id) = app.selected().map(str::to_string) else {
        empty(ui, &look);
        return;
    };
    let Some(article) = app.reader.article.clone() else {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.add(egui::Spinner::new());
        });
        return;
    };

    let mut actions: Vec<Action> = Vec::new();
    let meta = &article.meta;
    let trashed = meta.is_trashed();
    let archived = meta.status == dewdrop_core::Status::Archived;
    let saved = dewdrop_core::time::human_date(&meta.saved_at);
    let mut dirty = app.reader.title != meta.title
        || app.reader.description != meta.description
        || app.reader.notes != meta.notes;
    let mut discard = false;
    let mut save = false;

    ScrollArea::vertical()
        .id_salt(("details", id.clone()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 18,
                    right: 18,
                    top: 12,
                    bottom: 28,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 9.0;

                    // Top action bar.
                    ui.horizontal(|ui| {
                        if small_action(
                            ui,
                            if meta.favorite { "★" } else { "☆" },
                            &look,
                            meta.favorite,
                        )
                        .on_hover_text("Favorito (F)")
                        .clicked()
                        {
                            actions.push(Action::ToggleFavorite(id.clone()));
                        }
                        if small_action(ui, "Archivar", &look, archived)
                            .on_hover_text("Archivar o desarchivar")
                            .clicked()
                        {
                            actions.push(Action::Archive(id.clone()));
                        }
                        if trashed {
                            if small_action(ui, "Restaurar", &look, false).clicked() {
                                actions.push(Action::Restore(id.clone()));
                            }
                        } else if small_action(ui, "Papelera", &look, false)
                            .on_hover_text("Mover a la papelera (Del)")
                            .clicked()
                        {
                            actions.push(Action::Trash(id.clone()));
                        }
                        if small_action(ui, "Abrir", &look, false).clicked() {
                            actions.push(Action::OpenUrl(meta.url.clone()));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("×")
                                            .font(FontId::proportional(18.0))
                                            .color(palette.ink_faint),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .min_size(vec2(24.0, 24.0)),
                                )
                                .on_hover_text("Ocultar el detalle")
                                .clicked()
                            {
                                actions.push(Action::ToggleDetails);
                            }
                        });
                    });

                    if trashed {
                        egui::Frame::NONE
                            .fill(palette.accent_soft)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("En la papelera")
                                            .font(look.ui_small.clone())
                                            .color(palette.accent),
                                    );
                                    if ui.button("Restaurar").clicked() {
                                        actions.push(Action::Restore(id.clone()));
                                    }
                                    if ui
                                        .button(RichText::new("Eliminar…").color(palette.error))
                                        .clicked()
                                    {
                                        actions.push(Action::AskDeleteBookmarks(vec![id.clone()]));
                                    }
                                });
                            });
                    }

                    // Cover.
                    let cover_rect = {
                        let width = ui.available_width();
                        let rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            vec2(width, (width * 0.52).clamp(120.0, 190.0)),
                        );
                        ui.advance_cursor_after_rect(rect);
                        rect
                    };
                    let cover_path = meta.cover.clone();
                    let mut painted = false;
                    if let Some(path) = cover_path.as_deref()
                        && let Some(texture) = app.asset_texture(ui.ctx(), path)
                    {
                        paint_texture(ui.painter(), cover_rect, &texture);
                        painted = true;
                    }
                    if !painted {
                        paint_placeholder(
                            ui.painter(),
                            cover_rect,
                            meta.display_title(),
                            &meta.domain(),
                            &look,
                        );
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ghost_button(ui, "Portada desde URL…", &look).clicked() {
                            actions.push(Action::OpenCoverDialog(id.clone()));
                        }
                        if cover_path.is_some()
                            && ghost_button(ui, "Quitar portada", &look).clicked()
                        {
                            actions.push(Action::ClearCover(id.clone()));
                        }
                    });

                    // Title, editable in place.
                    let title_response = ui.add(
                        TextEdit::singleline(&mut app.reader.title)
                            .id(egui::Id::new(("detail-title", id.clone())))
                            .font(look.heading_large.clone())
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .hint_text("Untitled"),
                    );
                    if app.reader.focus_title {
                        title_response.request_focus();
                        app.reader.focus_title = false;
                    }

                    // URL and copy.
                    ui.horizontal(|ui| {
                        let response = ui.add(
                            egui::Label::new(
                                RichText::new(truncate(&meta.url, 64))
                                    .font(look.ui_small.clone())
                                    .color(palette.accent),
                            )
                            .sense(Sense::click()),
                        );
                        if response.on_hover_text("Abrir en el navegador").clicked() {
                            actions.push(Action::OpenUrl(meta.url.clone()));
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("copiar")
                                        .font(FontId::proportional(10.5))
                                        .color(palette.ink_faint),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            actions.push(Action::CopyText(meta.url.clone()));
                        }
                    });

                    let mut info = vec![
                        url_host(&meta.url),
                        format!("guardado el {saved}"),
                        meta.kind.label().to_string(),
                    ];
                    if let Some(minutes) = meta.reading_minutes
                        && minutes > 0
                    {
                        info.push(format!("{minutes} min de lectura"));
                    }
                    if archived {
                        info.push("archivado".to_string());
                    }
                    ui.label(
                        RichText::new(info.join("  ·  "))
                            .font(look.ui_small.clone())
                            .color(palette.ink_faint),
                    );

                    // Sticky save bar when something changed.
                    if dirty {
                        ui.add_space(2.0);
                        egui::Frame::NONE
                            .fill(palette.accent_soft)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if primary_button(ui, "Guardar cambios", &look).clicked() {
                                        save = true;
                                    }
                                    if ghost_button(ui, "Descartar", &look).clicked() {
                                        discard = true;
                                    }
                                    ui.label(
                                        RichText::new("Ctrl+S")
                                            .font(FontId::proportional(10.0))
                                            .color(palette.ink_faint),
                                    );
                                });
                            });
                    }

                    ui.add_space(4.0);
                    field_label(ui, "Description", &look);
                    ui.add(
                        TextEdit::multiline(&mut app.reader.description)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text("What this page is about")
                            .margin(Margin::symmetric(8, 6)),
                    );

                    field_label(ui, "Notas", &look);
                    ui.add(
                        TextEdit::multiline(&mut app.reader.notes)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .hint_text("Tus notas")
                            .margin(Margin::symmetric(8, 6)),
                    );

                    ui.add_space(6.0);
                    hairline(ui, &look);
                    ui.add_space(6.0);

                    // Collection.
                    field_label(ui, "Collection", &look);
                    collection_picker(ui, app, &look, &id, &mut actions);

                    // Tags.
                    field_label(ui, "Etiquetas", &look);
                    tags_editor(ui, app, &look, &id, &mut actions);

                    ui.add_space(6.0);
                    hairline(ui, &look);
                    ui.add_space(6.0);

                    // Highlights.
                    highlights_editor(ui, app, &look, &id, &mut actions);

                    ui.add_space(8.0);
                    hairline(ui, &look);
                    ui.add_space(8.0);
                    metadata(ui, app, &look, meta, &id, &mut actions);
                });
        });

    dirty = app.reader.title != meta.title
        || app.reader.description != meta.description
        || app.reader.notes != meta.notes;
    app.reader.dirty = dirty;
    if save {
        actions.push(Action::SaveDetail {
            id: id.clone(),
            title: app.reader.title.clone(),
            description: app.reader.description.clone(),
            notes: app.reader.notes.clone(),
        });
    }
    if discard {
        actions.push(Action::ReloadDetail);
    }
    for action in actions {
        app.push(action);
    }
}

fn empty(ui: &mut Ui, look: &Look) {
    ui.add_space(80.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new("Elige un marcador")
                .font(FontId::proportional(20.0))
                .strong()
                .color(look.palette.ink),
        );
        ui.label(
            RichText::new("Editable details appear here, with collection, tags, and highlights.")
                .font(look.ui.clone())
                .color(look.palette.ink_soft),
        );
    });
}

fn field_label(ui: &mut Ui, text: &str, look: &Look) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(FontId::proportional(10.0))
            .strong()
            .color(look.palette.ink_faint),
    );
}

fn small_action(ui: &mut Ui, label: &str, look: &Look, active: bool) -> egui::Response {
    let color = if active {
        look.palette.accent
    } else {
        look.palette.ink_soft
    };
    ui.add(
        Button::new(
            RichText::new(label)
                .font(FontId::proportional(11.5))
                .color(color),
        )
        .fill(if active {
            look.palette.accent_soft
        } else {
            Color32::TRANSPARENT
        })
        .stroke(Stroke::NONE)
        .min_size(vec2(0.0, 24.0)),
    )
}

fn collection_picker(
    ui: &mut Ui,
    app: &DewdropApp,
    look: &Look,
    id: &str,
    actions: &mut Vec<Action>,
) {
    let current = app
        .reader
        .article
        .as_ref()
        .and_then(|stored| stored.meta.collection_id.clone());
    let selected = current
        .as_deref()
        .and_then(|collection| app.collections.path(collection).ok())
        .unwrap_or_else(|| "Sin clasificar".to_string());
    egui::ComboBox::from_id_salt("detail-collection")
        .selected_text(RichText::new(selected).font(look.ui.clone()))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), "Sin clasificar")
                .clicked()
            {
                actions.push(Action::SetArticleCollection {
                    id: id.to_string(),
                    collection: None,
                });
            }
            for (collection, depth) in choices(&app.collections) {
                let label = format!("{}{}", "  ".repeat(depth), collection.title);
                if ui
                    .selectable_label(current.as_deref() == Some(collection.id.as_str()), label)
                    .clicked()
                {
                    actions.push(Action::SetArticleCollection {
                        id: id.to_string(),
                        collection: Some(collection.id),
                    });
                }
            }
        });
}

fn tags_editor(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    id: &str,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let tags = app
        .reader
        .article
        .as_ref()
        .map(|stored| stored.meta.tags.clone())
        .unwrap_or_default();
    if tags.is_empty() {
        ui.label(
            RichText::new("Sin etiquetas")
                .font(look.ui_small.clone())
                .color(palette.ink_faint),
        );
    }
    ui.horizontal_wrapped(|ui| {
        for tag in &tags {
            if chip(ui, &format!("#{tag} ×"), look, true)
                .on_hover_text("Quitar la etiqueta")
                .clicked()
            {
                actions.push(Action::RemoveTag(id.to_string(), tag.clone()));
            }
        }
    });
    ui.horizontal(|ui| {
        let response = ui.add(
            TextEdit::singleline(&mut app.reader.tags_draft)
                .id(egui::Id::new(("tag-draft", id)))
                .hint_text("nueva etiqueta")
                .desired_width(160.0)
                .margin(Margin::symmetric(7, 4)),
        );
        let submitted =
            response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if (ui.button("Add").clicked() || submitted) && !app.reader.tags_draft.trim().is_empty() {
            actions.push(Action::AddTag(
                id.to_string(),
                app.reader.tags_draft.clone(),
            ));
        }
    });
    let suggestions: Vec<String> = app
        .tags
        .iter()
        .filter(|entry| !tags.iter().any(|tag| tag == &entry.tag))
        .take(5)
        .map(|entry| entry.tag.clone())
        .collect();
    if !suggestions.is_empty() {
        ui.horizontal_wrapped(|ui| {
            for tag in suggestions {
                if chip(ui, &format!("#{tag}"), look, false).clicked() {
                    actions.push(Action::AddTag(id.to_string(), tag));
                }
            }
        });
    }
}

fn highlights_editor(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    id: &str,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let highlights = app
        .reader
        .article
        .as_ref()
        .map(|stored| stored.meta.highlights.clone())
        .unwrap_or_default();

    ui.horizontal(|ui| {
        field_label(ui, "Highlights", look);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if highlights.is_empty() && ghost_button(ui, "Add first", look).clicked() {
                app.reader.adding_highlight = true;
            }
        });
    });

    if highlights.is_empty() && !app.reader.adding_highlight {
        ui.label(
            RichText::new("Select text on the page and save it here, or type it manually.")
                .font(look.ui_small.clone())
                .color(palette.ink_faint),
        );
    }

    for highlight in &highlights {
        if app.reader.edit_id.as_deref() == Some(highlight.id.as_str()) {
            edit_highlight(ui, app, look, id, &highlight.id, actions);
            continue;
        }
        egui::Frame::NONE
            .fill(palette.paper_alt)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(9, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let bar = egui::Rect::from_min_size(ui.cursor().min, vec2(3.0, 52.0));
                    ui.painter().rect_filled(
                        bar,
                        CornerRadius::same(2),
                        highlight_color(highlight.color),
                    );
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(&highlight.text)
                                .font(look.ui.clone())
                                .color(palette.ink),
                        );
                        if !highlight.note.trim().is_empty() {
                            ui.label(
                                RichText::new(&highlight.note)
                                    .font(look.ui_small.clone())
                                    .color(palette.ink_soft),
                            );
                        }
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(dewdrop_core::time::human_date(
                                    &highlight.created_at,
                                ))
                                .font(FontId::proportional(10.5))
                                .color(palette.ink_faint),
                            );
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Editar")
                                            .font(FontId::proportional(10.5))
                                            .color(palette.ink_soft),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                                )
                                .clicked()
                            {
                                actions.push(Action::StartEditHighlight {
                                    article_id: id.to_string(),
                                    highlight_id: highlight.id.clone(),
                                });
                            }
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new("Borrar")
                                            .font(FontId::proportional(10.5))
                                            .color(palette.error),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE),
                                )
                                .clicked()
                            {
                                actions.push(Action::AskDeleteHighlight {
                                    article_id: id.to_string(),
                                    highlight_id: highlight.id.clone(),
                                });
                            }
                        });
                    });
                });
            });
    }

    if app.reader.adding_highlight {
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(palette.paper_alt)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(9))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Nuevo highlight")
                        .font(look.ui_small.clone())
                        .strong()
                        .color(palette.ink),
                );
                ui.add(
                    TextEdit::multiline(&mut app.reader.highlight_text)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("Texto resaltado")
                        .margin(Margin::symmetric(7, 5)),
                );
                ui.add(
                    TextEdit::singleline(&mut app.reader.highlight_note)
                        .desired_width(f32::INFINITY)
                        .hint_text("Nota (opcional)")
                        .margin(Margin::symmetric(7, 5)),
                );
                color_picker(ui, &mut app.reader.highlight_color);
                ui.horizontal(|ui| {
                    let ready = !app.reader.highlight_text.trim().is_empty();
                    if ui
                        .add_enabled(ready, egui::Button::new("Guardar highlight"))
                        .clicked()
                    {
                        actions.push(Action::AddHighlight {
                            article_id: id.to_string(),
                            text: app.reader.highlight_text.clone(),
                            note: app.reader.highlight_note.clone(),
                            color: app.reader.highlight_color,
                        });
                        app.reader.adding_highlight = false;
                    }
                    if ui.button("Cancelar").clicked() {
                        app.reader.adding_highlight = false;
                        app.reader.highlight_text.clear();
                        app.reader.highlight_note.clear();
                    }
                });
            });
    } else if !highlights.is_empty() && ghost_button(ui, "+ Add highlight", look).clicked() {
        app.reader.adding_highlight = true;
    }
}

fn edit_highlight(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    article_id: &str,
    highlight_id: &str,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    egui::Frame::NONE
        .fill(palette.paper_alt)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(9))
        .show(ui, |ui| {
            ui.add(
                TextEdit::multiline(&mut app.reader.edit_text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(7, 5)),
            );
            ui.add(
                TextEdit::singleline(&mut app.reader.edit_note)
                    .desired_width(f32::INFINITY)
                    .hint_text("Nota")
                    .margin(Margin::symmetric(7, 5)),
            );
            color_picker(ui, &mut app.reader.edit_color);
            ui.horizontal(|ui| {
                if ui.button("Guardar").clicked() {
                    actions.push(Action::UpdateHighlight {
                        article_id: article_id.to_string(),
                        highlight_id: highlight_id.to_string(),
                        text: app.reader.edit_text.clone(),
                        note: app.reader.edit_note.clone(),
                        color: app.reader.edit_color,
                    });
                }
                if ui.button("Cancelar").clicked() {
                    actions.push(Action::CancelEditHighlight);
                }
            });
        });
}

fn color_picker(ui: &mut Ui, selected: &mut HighlightColor) {
    ui.horizontal_wrapped(|ui| {
        for color in HighlightColor::ALL {
            let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
            let fill = highlight_color(color);
            ui.painter().circle_filled(
                rect.center(),
                8.0,
                if *selected == color {
                    fill
                } else {
                    fill.gamma_multiply(0.55)
                },
            );
            if *selected == color {
                ui.painter().circle_stroke(
                    rect.center(),
                    9.0,
                    Stroke::new(1.5, ui.visuals().text_color()),
                );
            }
            if response.clicked() {
                *selected = color;
            }
            response.on_hover_text(color.label());
        }
    });
}

fn metadata(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    meta: &dewdrop_core::Article,
    id: &str,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let mut parts: Vec<String> = Vec::new();
    if let Some(author) = &meta.author {
        parts.push(author.clone());
    }
    if let Some(site) = &meta.site_name {
        parts.push(site.clone());
    }
    if let Some(words) = meta.word_count {
        parts.push(format!("{words} palabras"));
    }
    if let Some(folder) = &meta.folder
        && meta.collection_id.is_none()
    {
        parts.push(format!("carpeta antigua: {folder}"));
    }
    if !parts.is_empty() {
        ui.label(
            RichText::new(parts.join("  ·  "))
                .font(look.ui_small.clone())
                .color(palette.ink_faint),
        );
    }
    ui.horizontal(|ui| {
        if ghost_button(ui, "Ver contenido", look)
            .on_hover_text("Abrir el Markdown guardado en el explorador de archivos")
            .clicked()
        {
            let path = app.article_dir(id);
            if let Some(path) = path {
                actions.push(Action::OpenFolder(path));
            }
        }
        if ghost_button(ui, "Copiar URL", look).clicked() {
            actions.push(Action::CopyText(meta.url.clone()));
        }
        ui.label(
            RichText::new(format!("tipo: {}", kind_label(meta.kind)))
                .font(FontId::proportional(10.5))
                .color(palette.ink_faint),
        );
    });
}

fn kind_label(kind: ArticleKind) -> &'static str {
    kind.label()
}

fn choices(collections: &dewdrop_core::CollectionTree) -> Vec<(dewdrop_core::Collection, usize)> {
    let mut out = Vec::new();
    fn walk(
        tree: &dewdrop_core::CollectionTree,
        parent: Option<&str>,
        depth: usize,
        out: &mut Vec<(dewdrop_core::Collection, usize)>,
    ) {
        if depth > 8 {
            return;
        }
        for child in tree.children(parent) {
            out.push((child.clone(), depth));
            walk(tree, Some(&child.id), depth + 1, out);
        }
    }
    walk(collections, None, 0, &mut out);
    out
}
