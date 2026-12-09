//! Modal dialogs: new bookmark, collections, confirmations, cover and help.

use egui::{
    Align, Button, Color32, CornerRadius, Layout, Margin, RichText, ScrollArea, Stroke, TextEdit,
    Ui, vec2,
};

use crate::app::{Action, Confirm, DewdropApp};
use crate::theme::{RADIUS_MEDIUM, RADIUS_MODAL};
use crate::ui::{hairline, primary_button, settings, truncate};

/// Draw every modal that may be open.
pub fn dialogs(ctx: &egui::Context, app: &mut DewdropApp) {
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

fn modal_frame(app: &DewdropApp) -> egui::Frame {
    let palette = app.look().palette;
    egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CornerRadius::same(RADIUS_MODAL))
        .inner_margin(Margin::same(22))
        .stroke(Stroke::new(1.0, palette.line))
}

fn heading(ui: &mut Ui, text: &str, app: &DewdropApp) {
    let look = app.look();
    ui.label(
        RichText::new(text)
            .font(look.heading_large.clone())
            .strong()
            .color(look.palette.ink),
    );
}

fn hint(ui: &mut Ui, text: &str, app: &DewdropApp) {
    let look = app.look();
    ui.label(
        RichText::new(text)
            .font(look.ui_small.clone())
            .color(look.palette.ink_soft),
    );
}

fn add_modal(ctx: &egui::Context, app: &mut DewdropApp) {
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
            heading(ui, "Save a bookmark", app);
            hint(
                ui,
                "The link and its metadata are saved to your local library; the page opens in your browser.",
                app,
            );

            let url_id = egui::Id::new("add-url");
            let response = ui.add(
                TextEdit::singleline(&mut app.add_url)
                    .id(url_id)
                    .hint_text("https://example.com/article")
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
                    .hint_text("Title (optional: fetched from page)")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Collection")
                        .font(look.ui_small.clone())
                        .color(palette.ink_soft),
                );
                let selected = app
                    .add_collection
                    .as_deref()
                    .and_then(|id| app.collections.path(id).ok())
                    .unwrap_or_else(|| "Unsorted".to_string());
                egui::ComboBox::from_id_salt("add-collection")
                    .selected_text(selected)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(app.add_collection.is_none(), "Unsorted")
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
                    .hint_text("comma-separated tags")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.add(
                TextEdit::singleline(&mut app.add_description)
                    .hint_text("Short description (optional)")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.add(
                TextEdit::multiline(&mut app.add_notes)
                    .hint_text("Notes (optional)")
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.checkbox(&mut app.add_favorite, "Add to favorites");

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
                        Button::new(RichText::new("Save").color(Color32::WHITE))
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
                            .min_size(vec2(108.0, 32.0)),
                    );
                    if save.clicked() || (submit && !app.add_url.trim().is_empty()) {
                        submit = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        });

    if submit && !app.add_url.trim().is_empty() {
        app.push(Action::AddArticle {
            url: app.add_url.trim().to_string(),
            title: app.add_title.clone(),
            tags: dewdrop_core::service::parse_tag_input(&app.add_tags),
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

fn collection_modal(ctx: &egui::Context, app: &mut DewdropApp) {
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
    let choices: Vec<(dewdrop_core::Collection, usize)> = choices(&app.collections)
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
                    "Edit collection"
                } else {
                    "New collection"
                },
                app,
            );
            let response = ui.add(
                TextEdit::singleline(&mut dialog.title)
                    .hint_text("Collection name")
                    .desired_width(f32::INFINITY)
                    .margin(Margin::symmetric(10, 8)),
            );
            if editing && ui.memory(|memory| memory.focused().is_none()) {
                response.request_focus();
            }

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Inside")
                        .font(look.ui_small.clone())
                        .color(palette.ink_soft),
                );
                let selected = dialog
                    .parent
                    .as_deref()
                    .and_then(|id| app.collections.path(id).ok())
                    .unwrap_or_else(|| "Root".to_string());
                egui::ComboBox::from_id_salt("collection-parent")
                    .selected_text(selected)
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(dialog.parent.is_none(), "Root")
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
                if ui.button("No color").clicked() {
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
                                RichText::new(if editing { "Save" } else { "Create" })
                                    .color(Color32::WHITE),
                            )
                            .fill(palette.accent)
                            .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
                            .min_size(vec2(100.0, 32.0)),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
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

fn confirm_modal(ctx: &egui::Context, app: &mut DewdropApp) {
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
                    "Delete bookmark permanently?"
                } else {
                    "Delete bookmarks permanently?"
                }
                .to_string(),
                format!(
                    "{count} bookmark(s) will be removed from the library: article.json, content.md \
                     and their associated files. This cannot be undone."
                ),
                "Delete",
            )
        }
        Confirm::DeleteCollection(id) => {
            let title = app
                .collections
                .get(id)
                .map(|collection| collection.title.clone())
                .unwrap_or_else(|| "the collection".to_string());
            let count = app.collection_count(id);
            (
                "Delete collection?".to_string(),
                format!(
                    "\"{title}\" and its subcollections will be removed. The {count} bookmarks inside \
                     will move to Unsorted; no bookmarks are deleted."
                ),
                "Delete collection",
            )
        }
        Confirm::EmptyTrash => (
            "Empty trash?".to_string(),
            format!(
                "All {} bookmarks in Trash will be permanently deleted, along with their \
                 files. This cannot be undone.",
                app.stats.trashed
            ),
            "Empty trash",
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
                "Delete highlight?".to_string(),
                if quote.is_empty() {
                    "The highlight will be removed from this bookmark.".to_string()
                } else {
                    format!("\"{quote}\" will be removed from this bookmark.")
                },
                "Delete",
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
                                .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
                                .min_size(vec2(120.0, 32.0)),
                        )
                        .clicked()
                    {
                        confirmed = true;
                    }
                    if ui.button("Cancel").clicked() {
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

fn cover_modal(ctx: &egui::Context, app: &mut DewdropApp) {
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
            heading(ui, "Cover from a URL", app);
            hint(
                ui,
                "Paste an image URL (jpg, png, webp, or gif). It is downloaded once and \
                 saved inside the library; the app will not ask for it again.",
                app,
            );
            let response = ui.add(
                TextEdit::singleline(&mut app.cover_url)
                    .hint_text("https://example.com/image.jpg")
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
                            Button::new(RichText::new("Download cover").color(Color32::WHITE))
                                .fill(palette.accent)
                                .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
                                .min_size(vec2(150.0, 32.0)),
                        )
                        .clicked()
                    {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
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

fn shortcuts_modal(ctx: &egui::Context, app: &mut DewdropApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let frame = modal_frame(app);
    let mut close = false;
    egui::Modal::new(egui::Id::new("shortcuts-modal"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(470.0);
            heading(ui, "Shortcuts", app);
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                let rows = [
                    ("Ctrl+K  /  /", "Search"),
                    ("Ctrl+N", "New bookmark"),
                    ("Ctrl+,", "Settings"),
                    ("Ctrl+S", "Save details"),
                    ("Ctrl+A", "Select all"),
                    ("Ctrl+B", "Show or hide the sidebar"),
                    ("J  /  K", "Next / previous"),
                    ("X", "Select the current bookmark"),
                    ("F", "Favorite"),
                    ("E", "Edit title"),
                    ("Enter", "Open in browser"),
                    ("Del", "Move to trash (permanent in trash)"),
                    ("Esc", "Close dialog, clear search or selection"),
                    ("?", "This help"),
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
                        "Drag bookmarks to a collection on the left to move them. \
                         Drag a collection onto another to nest it.",
                    )
                    .font(look.ui_small.clone())
                    .color(palette.ink_faint),
                );
            });
            ui.add_space(6.0);
            if primary_button(ui, "Close", &look).clicked() {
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

fn onboarding_modal(ctx: &egui::Context, app: &mut DewdropApp) {
    let palette = app.look().palette;
    let mut open = app.show_onboarding;
    egui::Window::new("Welcome to Dewdrop")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(480.0, 0.0))
        .frame(modal_frame(app))
        .show(ctx, |ui| {
            heading(ui, "Welcome to Dewdrop", app);
            ui.add_space(4.0);
            hint(
                ui,
                "Your library is empty (0 bookmarks). Choose how you want to start:",
                app,
            );
            ui.add_space(12.0);
            hairline(ui, app.look());
            ui.add_space(12.0);

            ui.vertical(|ui| {
                ui.label(
                    RichText::new("1. Import from Raindrop or browser")
                        .strong()
                        .color(palette.ink),
                );
                hint(
                    ui,
                    "Bring your bookmarks, collections, and tags from HTML, CSV, JSON, or your browser.",
                    app,
                );
                ui.add_space(6.0);
                if primary_button(ui, "Import data (Settings → Data)", app.look()).clicked() {
                    app.show_onboarding = false;
                    app.show_settings = true;
                    app.settings_tab = crate::app::SettingsTab::Data;
                }

                ui.add_space(14.0);
                ui.label(
                    RichText::new("2. Create your first collection or bookmark")
                        .strong()
                        .color(palette.ink),
                );
                hint(
                    ui,
                    "Start by organizing folders or saving your first link.",
                    app,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(Button::new("New collection")).clicked() {
                        app.show_onboarding = false;
                        app.collection_dialog = Some(crate::app::CollectionDialog {
                            id: None,
                            parent: None,
                            title: String::new(),
                            color: None,
                            error: None,
                        });
                    }
                    if ui.add(Button::new("New bookmark")).clicked() {
                        app.show_onboarding = false;
                        app.push(Action::OpenAdd);
                    }
                });

                ui.add_space(14.0);
                ui.label(
                    RichText::new("3. Load examples or start now")
                        .strong()
                        .color(palette.ink),
                );
                hint(
                    ui,
                    "Try the app right away with sample collections and bookmarks.",
                    app,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(Button::new("Load examples")).clicked() {
                        app.push(Action::LoadSampleLibrary);
                    }
                    if ui.add(Button::new("Start using the app")).clicked() {
                        app.push(Action::CloseOnboarding);
                    }
                });
            });
        });
    if !open {
        app.show_onboarding = false;
    }
}
