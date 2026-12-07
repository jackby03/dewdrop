//! Modal dialogs: new bookmark, collections, confirmations, cover and help.

use egui::{
    Align, Button, Color32, CornerRadius, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit,
    Ui, vec2,
};

use crate::app::{Action, Confirm, PocketApp};
use crate::ui::{hairline, primary_button, settings, truncate};

/// Draw every modal that may be open.
pub fn dialogs(ctx: &egui::Context, app: &mut PocketApp) {
    if app.add_open {
        add_modal(ctx, app);
    }
    if app.collection_dialog.is_some() {
        collection_modal(ctx, app);
    }
    if app.confirm.is_some() {
        confirm_modal(ctx, app);
    }
    if app.cover_target.is_some() {
        cover_modal(ctx, app);
    }
    if app.shortcuts_open {
        shortcuts_modal(ctx, app);
    }
    if app.show_settings {
        settings(ctx, app);
    }
    if app.show_duplicates {
        super::duplicates(ctx, app);
    }
    if app.show_ai {
        super::ai(ctx, app);
    }
    if app.show_onboarding {
        onboarding_modal(ctx, app);
    }
}

fn modal_frame(app: &PocketApp) -> egui::Frame {
    let palette = app.look().palette;
    egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(22))
        .stroke(Stroke::new(1.0, palette.line))
}

fn heading(ui: &mut Ui, text: &str, app: &PocketApp) {
    let look = app.look();
    ui.label(
        RichText::new(text)
            .font(look.heading_large.clone())
            .strong()
            .color(look.palette.ink),
    );
}

fn hint(ui: &mut Ui, text: &str, app: &PocketApp) {
    let look = app.look();
    ui.label(
        RichText::new(text)
            .font(look.ui_small.clone())
            .color(look.palette.ink_soft),
    );
}

fn add_modal(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let frame = modal_frame(app);
    let choices = choices(&app.collections);
    let mut submit = false;
    let mut cancel = false;

    egui::Modal::new(egui::Id::new("add-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(500.0);
            ui.spacing_mut().item_spacing.y = 9.0;
            heading(ui, "Guardar un marcador", app);
            hint(
                ui,
                "El enlace y sus datos se guardan en tu biblioteca local; la página se abre en el navegador.",
                app,
            );

            let url_id = egui::Id::new("add-url");
            let response = ui.add(
                TextEdit::singleline(&mut app.add_url)
                    .id(url_id)
                    .hint_text("https://ejemplo.com/articulo")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8)),
            );
            if ui.memory(|memory| memory.focused().is_none()) {
                response.request_focus();
            }
            if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                submit = true;
            }

            ui.add(
                TextEdit::singleline(&mut app.add_title)
                    .hint_text("Título (opcional: se toma de la página)")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Colección")
                        .font(look.ui_small.clone())
                        .color(palette.ink_soft),
                );
                let selected = app
                    .add_collection
                    .as_deref()
                    .and_then(|id| app.collections.path(id).ok())
                    .unwrap_or_else(|| "Sin clasificar".to_string());
                egui::ComboBox::from_id_salt("add-collection")
                    .selected_text(selected)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(app.add_collection.is_none(), "Sin clasificar")
                            .clicked()
                        {
                            app.add_collection = None;
                        }
                        for (collection, depth) in &choices {
                            let label = format!("{}{}", "  ".repeat(*depth), collection.title);
                            if ui
                                .selectable_label(
                                    app.add_collection.as_deref()
                                        == Some(collection.id.as_str()),
                                    label,
                                )
                                .clicked()
                            {
                                app.add_collection = Some(collection.id.clone());
                            }
                        }
                    });
            });

            ui.add(
                TextEdit::singleline(&mut app.add_tags)
                    .hint_text("etiquetas separadas por comas")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.add(
                TextEdit::singleline(&mut app.add_description)
                    .hint_text("Descripción breve (opcional)")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.add(
                TextEdit::multiline(&mut app.add_notes)
                    .hint_text("Notas (opcional)")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.checkbox(&mut app.add_favorite, "Añadir a favoritos");

            if let Some((text, is_error)) = app.add_message.clone() {
                ui.label(RichText::new(text).small().color(if is_error {
                    palette.error
                } else {
                    palette.ink_soft
                }));
            }

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let save = ui.add_enabled(
                        !app.add_url.trim().is_empty(),
                        Button::new(RichText::new("Guardar").color(Color32::WHITE))
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(9))
                            .min_size(vec2(108.0, 32.0)),
                    );
                    if save.clicked() || (submit && !app.add_url.trim().is_empty()) {
                        submit = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if submit && !app.add_url.trim().is_empty() {
        app.push(Action::AddArticle {
            url: app.add_url.trim().to_string(),
            title: app.add_title.clone(),
            tags: pocket_core::service::parse_tag_input(&app.add_tags),
            notes: app.add_notes.clone(),
            description: app.add_description.clone(),
            collection_id: app.add_collection.clone(),
            favorite: app.add_favorite,
        });
    }
    if cancel {
        app.push(Action::CloseAdd);
    }
}

fn collection_modal(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let Some(mut dialog) = app.collection_dialog.clone() else {
        return;
    };
    let frame = modal_frame(app);
    let excluded: Vec<String> = dialog
        .id
        .as_deref()
        .map(|id| app.collections.subtree_ids(id))
        .unwrap_or_default();
    let choices: Vec<(pocket_core::Collection, usize)> = choices(&app.collections)
        .into_iter()
        .filter(|(collection, _)| !excluded.contains(&collection.id))
        .collect();
    let mut save = false;
    let mut cancel = false;
    let editing = dialog.id.is_some();

    egui::Modal::new(egui::Id::new("collection-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(
                ui,
                if editing {
                    "Editar colección"
                } else {
                    "Nueva colección"
                },
                app,
            );
            let response = ui.add(
                TextEdit::singleline(&mut dialog.title)
                    .hint_text("Nombre de la colección")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8)),
            );
            if editing && ui.memory(|memory| memory.focused().is_none()) {
                response.request_focus();
            }

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Dentro de")
                        .font(look.ui_small.clone())
                        .color(palette.ink_soft),
                );
                let selected = dialog
                    .parent
                    .as_deref()
                    .and_then(|id| app.collections.path(id).ok())
                    .unwrap_or_else(|| "Raíz".to_string());
                egui::ComboBox::from_id_salt("collection-parent")
                    .selected_text(selected)
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(dialog.parent.is_none(), "Raíz")
                            .clicked()
                        {
                            dialog.parent = None;
                        }
                        for (collection, depth) in &choices {
                            let label = format!("{}{}", "  ".repeat(*depth), collection.title);
                            if ui
                                .selectable_label(
                                    dialog.parent.as_deref() == Some(collection.id.as_str()),
                                    label,
                                )
                                .clicked()
                            {
                                dialog.parent = Some(collection.id.clone());
                            }
                        }
                    });
            });

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Color")
                        .font(look.ui_small.clone())
                        .color(palette.ink_soft),
                );
                for (hex, color) in SWATCHES {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::click());
                    ui.painter().circle_filled(rect.center(), 8.0, color);
                    if dialog.color.as_deref() == Some(hex) {
                        ui.painter().circle_stroke(
                            rect.center(),
                            10.0,
                            Stroke::new(1.5, palette.ink),
                        );
                    }
                    if response.clicked() {
                        dialog.color = Some(hex.to_string());
                    }
                }
                if ui.button("Sin color").clicked() {
                    dialog.color = None;
                }
            });

            if let Some(error) = &dialog.error {
                ui.label(RichText::new(error).small().color(palette.error));
            }

            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ready = !dialog.title.trim().is_empty();
                    if ui
                        .add_enabled(
                            ready,
                            Button::new(
                                RichText::new(if editing { "Guardar" } else { "Crear" })
                                    .color(Color32::WHITE),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(9))
                            .min_size(vec2(100.0, 32.0)),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    app.collection_dialog = Some(dialog.clone());
    if save && !dialog.title.trim().is_empty() {
        app.push(Action::SaveCollection {
            id: dialog.id.clone(),
            parent: dialog.parent.clone(),
            title: dialog.title.clone(),
            color: dialog.color.clone(),
        });
    }
    if cancel {
        app.push(Action::CloseCollectionDialog);
    }
}

fn confirm_modal(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let Some(confirm) = app.confirm.clone() else {
        return;
    };
    let frame = modal_frame(app);
    let mut cancel = false;
    let mut confirmed = false;

    let (title, body, action) = match &confirm {
        Confirm::DeleteBookmarks(ids) => {
            let count = ids.len();
            (
                if count == 1 {
                    "¿Eliminar el marcador definitivamente?"
                } else {
                    "¿Eliminar los marcadores definitivamente?"
                }
                .to_string(),
                format!(
                    "Se borrarán {count} marcador(es) de la biblioteca: article.json, content.md \
                     y sus ficheros asociados. No se puede deshacer."
                ),
                "Eliminar",
            )
        }
        Confirm::DeleteCollection(id) => {
            let title = app
                .collections
                .get(id)
                .map(|collection| collection.title.clone())
                .unwrap_or_else(|| "la colección".to_string());
            let count = app.collection_count(id);
            (
                "¿Eliminar la colección?".to_string(),
                format!(
                    "«{title}» y sus subcolecciones desaparecerán. Los {count} marcadores que \
                     contienen pasarán a Sin clasificar; no se borra ningún marcador."
                ),
                "Eliminar colección",
            )
        }
        Confirm::EmptyTrash => (
            "¿Vaciar la papelera?".to_string(),
            format!(
                "Se borrarán definitivamente los {} marcadores que están en la papelera, con sus \
                 ficheros. No se puede deshacer.",
                app.stats.trashed
            ),
            "Vaciar papelera",
        ),
        Confirm::DeleteHighlight {
            article_id,
            highlight_id,
        } => {
            let quote = app
                .reader
                .article
                .as_ref()
                .filter(|stored| stored.meta.id == *article_id)
                .and_then(|stored| {
                    stored
                        .meta
                        .highlights
                        .iter()
                        .find(|highlight| highlight.id == *highlight_id)
                })
                .map(|highlight| truncate(&highlight.text, 80))
                .unwrap_or_default();
            (
                "¿Borrar el highlight?".to_string(),
                if quote.is_empty() {
                    "El resaltado se quitará del marcador.".to_string()
                } else {
                    format!("«{quote}» se quitará del marcador.")
                },
                "Borrar",
            )
        }
    };

    egui::Modal::new(egui::Id::new("confirm-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, &title, app);
            ui.label(
                RichText::new(body)
                    .font(look.ui_small.clone())
                    .color(palette.ink_soft),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(RichText::new(action).color(Color32::WHITE))
                                .fill(palette.error)
                                .corner_radius(CornerRadius::same(9))
                                .min_size(vec2(120.0, 32.0)),
                        )
                        .clicked()
                    {
                        confirmed = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if confirmed {
        app.push(Action::Confirm);
    }
    if cancel {
        app.push(Action::CancelConfirm);
    }
}

fn cover_modal(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let frame = modal_frame(app);
    let mut save = false;
    let mut cancel = false;
    let target = app.cover_target.clone().unwrap_or_default();

    egui::Modal::new(egui::Id::new("cover-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, "Portada desde una URL", app);
            hint(
                ui,
                "Pega la dirección de una imagen (jpg, png, webp o gif). Se descarga una vez y se \
                 guarda dentro de la biblioteca; la app no la pide de nuevo.",
                app,
            );
            let response = ui.add(
                TextEdit::singleline(&mut app.cover_url)
                    .hint_text("https://ejemplo.com/imagen.jpg")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8)),
            );
            if ui.memory(|memory| memory.focused().is_none()) {
                response.request_focus();
            }
            if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                save = true;
            }
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !app.cover_url.trim().is_empty(),
                            Button::new(RichText::new("Descargar portada").color(Color32::WHITE))
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(9))
                                .min_size(vec2(150.0, 32.0)),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if save {
        app.push(Action::SetCoverFromUrl {
            id: target,
            url: app.cover_url.clone(),
        });
        app.push(Action::CloseCoverDialog);
    }
    if cancel {
        app.push(Action::CloseCoverDialog);
    }
}

fn shortcuts_modal(ctx: &egui::Context, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let frame = modal_frame(app);
    let mut close = false;
    egui::Modal::new(egui::Id::new("shortcuts-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(470.0);
            heading(ui, "Atajos", app);
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                let rows = [
                    ("Ctrl+K  /  /", "Buscar"),
                    ("Ctrl+N", "Nuevo marcador"),
                    ("Ctrl+,", "Ajustes"),
                    ("Ctrl+S", "Guardar el detalle"),
                    ("Ctrl+A", "Seleccionar todo"),
                    ("J  /  K", "Siguiente / anterior"),
                    ("X", "Seleccionar el marcador actual"),
                    ("F", "Favorito"),
                    ("E", "Editar el título"),
                    ("Enter", "Abrir en el navegador"),
                    ("Del", "A la papelera (definitivo en la papelera)"),
                    ("Esc", "Cerrar diálogo, limpiar búsqueda o selección"),
                    ("?", "Esta ayuda"),
                ];
                for (keys, description) in rows {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [170.0, 20.0],
                            egui::Label::new(
                                RichText::new(keys)
                                    .font(look.mono.clone())
                                    .color(palette.ink),
                            ),
                        );
                        ui.label(
                            RichText::new(description)
                                .font(look.ui.clone())
                                .color(palette.ink_soft),
                        );
                    });
                    ui.add_space(2.0);
                }
                ui.add_space(4.0);
                hairline(ui, &look);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Arrastra marcadores a una colección de la izquierda para moverlos. \
                         Arrastra una colección sobre otra para anidarla.",
                    )
                    .font(look.ui_small.clone())
                    .color(palette.ink_faint),
                );
            });
            ui.add_space(6.0);
            if primary_button(ui, "Cerrar", &look).clicked() {
                close = true;
            }
        });
    if close {
        app.push(Action::CloseShortcuts);
    }
}

const SWATCHES: [(&str, Color32); 8] = [
    ("#e85d66", Color32::from_rgb(0xe8, 0x5d, 0x66)),
    ("#ee9448", Color32::from_rgb(0xee, 0x94, 0x48)),
    ("#f2d04c", Color32::from_rgb(0xf2, 0xd0, 0x4c)),
    ("#5db375", Color32::from_rgb(0x5d, 0xb3, 0x75)),
    ("#3fa99a", Color32::from_rgb(0x3f, 0xa9, 0x9a)),
    ("#5a8fd6", Color32::from_rgb(0x5a, 0x8f, 0xd6)),
    ("#9a6ac9", Color32::from_rgb(0x9a, 0x6a, 0xc9)),
    ("#8b8b8b", Color32::from_rgb(0x8b, 0x8b, 0x8b)),
];

fn choices(collections: &pocket_core::CollectionTree) -> Vec<(pocket_core::Collection, usize)> {
    let mut out = Vec::new();
    fn walk(
        tree: &pocket_core::CollectionTree,
        parent: Option<&str>,
        depth: usize,
        out: &mut Vec<(pocket_core::Collection, usize)>,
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

fn onboarding_modal(ctx: &egui::Context, app: &mut PocketApp) {
    let palette = app.look().palette;
    let mut open = app.show_onboarding;
    egui::Window::new("Bienvenido a Open Pocket")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(480.0, 0.0))
        .frame(modal_frame(app))
        .show(ctx, |ui| {
            heading(ui, "Bienvenido a Open Pocket", app);
            ui.add_space(4.0);
            hint(
                ui,
                "Tu biblioteca está vacía (0 marcadores). Elige cómo quieres empezar:",
                app,
            );
            ui.add_space(12.0);
            hairline(ui, app.look());
            ui.add_space(12.0);

            ui.vertical(|ui| {
                ui.label(
                    RichText::new("1. Importar desde Raindrop o navegador")
                        .strong()
                        .color(palette.ink),
                );
                hint(
                    ui,
                    "Trae tus marcadores, colecciones y etiquetas desde HTML, CSV, JSON o tu navegador.",
                    app,
                );
                ui.add_space(6.0);
                if primary_button(ui, "Importar datos (Ajustes → Datos)", app.look()).clicked() {
                    app.show_onboarding = false;
                    app.show_settings = true;
                    app.settings_tab = crate::app::SettingsTab::Data;
                }

                ui.add_space(14.0);
                ui.label(
                    RichText::new("2. Crear tu primera colección o marcador")
                        .strong()
                        .color(palette.ink),
                );
                hint(
                    ui,
                    "Empieza organizando carpetas o guardando tu primer enlace.",
                    app,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(Button::new("Nueva colección")).clicked() {
                        app.show_onboarding = false;
                        app.collection_dialog = Some(crate::app::CollectionDialog {
                            id: None,
                            parent: None,
                            title: String::new(),
                            color: None,
                            error: None,
                        });
                    }
                    if ui.add(Button::new("Nuevo marcador")).clicked() {
                        app.show_onboarding = false;
                        app.push(Action::OpenAdd);
                    }
                });

                ui.add_space(14.0);
                ui.label(
                    RichText::new("3. Cargar ejemplos o empezar ahora")
                        .strong()
                        .color(palette.ink),
                );
                hint(
                    ui,
                    "Prueba la app al instante con colecciones y marcadores de ejemplo.",
                    app,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(Button::new("Cargar ejemplos")).clicked() {
                        app.push(Action::LoadSampleLibrary);
                    }
                    if ui.add(Button::new("Empezar a usar la app")).clicked() {
                        app.push(Action::CloseOnboarding);
                    }
                });
            });
        });
    if !open {
        app.show_onboarding = false;
    }
}
