//! Left sidebar: brand, search, smart views, nested collections and tags.

use dewdrop_core::CollectionTree;
use egui::{
    Align, Align2, Button, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, RichText,
    ScrollArea, Sense, Stroke, TextEdit, Ui, vec2,
};

use crate::app::{Action, DewdropApp, DragItem, View};
use crate::theme::{Look, RADIUS_MEDIUM, RADIUS_SMALL};
use crate::ui::{hairline, primary_button, section_label, truncate};

/// Draw the whole sidebar.
pub fn sidebar(ui: &mut Ui, app: &mut DewdropApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let mut actions: Vec<Action> = Vec::new();

    // Brand row.
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Dewdrop")
                .font(FontId::new(20.0, crate::fonts::serif_family()))
                .color(palette.accent),
        );
        ui.add_space(2.0);
        egui::Frame::NONE
            .fill(palette.paper)
            .corner_radius(CornerRadius::same(RADIUS_SMALL))
            .inner_margin(Margin::symmetric(5, 1))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("local")
                        .font(FontId::proportional(10.0))
                        .color(palette.ink_faint),
                );
            });
    });
    ui.add_space(10.0);

    let width = ui.available_width();
    if primary_button(ui, "+  New bookmark", &look)
        .on_hover_text("Ctrl+N")
        .clicked()
    {
        actions.push(Action::OpenAdd);
    }
    ui.add_space(8.0);

    // Search box.
    let focus = app.consume_focus_search();
    let search = egui::Frame::NONE
        .fill(palette.paper)
        .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
        .stroke(Stroke::new(1.0, palette.line))
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.set_width(width - 20.0);
            let response = ui.add(
                TextEdit::singleline(app.query_mut())
                    .id(egui::Id::new("sidebar-search"))
                    .hint_text("Search…   Ctrl+K")
                    .frame(false)
                    .desired_width(f32::INFINITY),
            );
            if focus {
                response.request_focus();
            }
            response.changed()
        });
    if search.inner {
        let query = app.query().to_string();
        app.set_query(query);
    }
    if let Some(error) = &app.query_error {
        ui.label(
            RichText::new(truncate(error, 46))
                .font(FontId::proportional(10.5))
                .color(palette.error),
        )
        .on_hover_text(error);
    }

    ui.add_space(8.0);
    egui::TopBottomPanel::bottom("sidebar-footer")
        .frame(egui::Frame::NONE)
        .show_inside(ui, |ui| {
            ui.add_space(4.0);
            hairline(ui, &look);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.set_width(ui.available_width());
                let sync = app.sync().clone();
                let dot = if !sync.git_available || !sync.has_remote {
                    palette.ink_faint
                } else if !sync.conflicts.is_empty() {
                    palette.error
                } else if sync.pending_changes > 0 || sync.ahead > 0 {
                    palette.warn
                } else {
                    palette.ok
                };
                let text = if !sync.git_available {
                    "Git unavailable".to_string()
                } else if !sync.has_remote {
                    "Local only".to_string()
                } else if !sync.conflicts.is_empty() {
                    format!("{} conflicts", sync.conflicts.len())
                } else if sync.pending_changes > 0 || sync.ahead > 0 {
                    "Pending changes".to_string()
                } else {
                    "Synced".to_string()
                };
                ui.add_space(8.0);
                let response = ui.add(
                    Button::new(
                        RichText::new(text)
                            .font(look.ui_small.clone())
                            .color(palette.ink_soft),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE)
                    .min_size(vec2(0.0, 20.0)),
                );
                let center = egui::pos2(response.rect.left() + 4.0, response.rect.center().y);
                ui.painter().circle_filled(center, 3.0, dot);
                response.on_hover_text("Sync now").clicked().then(|| {
                    actions.push(Action::Sync);
                });
            });
            ui.horizontal(|ui| {
                for (label, action) in [
                    ("Settings", Action::OpenSettings),
                    ("AI", Action::OpenAi),
                    ("Duplicates", Action::OpenDuplicates),
                ] {
                    if ui
                        .add(
                            Button::new(
                                RichText::new(label)
                                    .font(FontId::proportional(11.5))
                                    .color(palette.ink_faint),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(vec2(0.0, 18.0)),
                        )
                        .clicked()
                    {
                        actions.push(action);
                    }
                }
            });
        });

    ScrollArea::vertical()
        .id_salt("sidebar-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Smart views.
            nav_row(
                ui,
                &look,
                "All",
                count_all(app),
                matches!(app.view, View::All),
                View::All,
                &mut actions,
            );
            let unsorted_drop = nav_row(
                ui,
                &look,
                "Unsorted",
                app.stats.unsorted,
                matches!(app.view, View::Unsorted),
                View::Unsorted,
                &mut actions,
            );
            if let Some(item) = unsorted_drop.dnd_release_payload::<DragItem>() {
                match &*item {
                    DragItem::Bookmarks(ids) => {
                        actions.push(Action::MoveBookmarks(ids.clone(), None));
                    }
                    DragItem::Collection(id) => {
                        actions.push(Action::MoveCollection {
                            id: id.clone(),
                            parent: None,
                        });
                    }
                }
            }
            nav_row(
                ui,
                &look,
                "Favorites",
                app.stats.favorites,
                matches!(app.view, View::Favorites),
                View::Favorites,
                &mut actions,
            );
            nav_row(
                ui,
                &look,
                "Highlights",
                app.stats.highlights,
                matches!(app.view, View::Highlights),
                View::Highlights,
                &mut actions,
            );
            nav_row(
                ui,
                &look,
                "Trash",
                app.stats.trashed,
                matches!(app.view, View::Trash),
                View::Trash,
                &mut actions,
            );

            ui.add_space(10.0);
            hairline(ui, &look);
            ui.add_space(8.0);

            // Collections header, also a drop target for the root.
            ui.horizontal(|ui| {
                section_label(ui, "Collections", &look);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("+").color(palette.ink_soft))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(vec2(20.0, 18.0)),
                        )
                        .on_hover_text("New collection")
                        .clicked()
                    {
                        actions.push(Action::NewCollection);
                    }
                    ui.menu_button(RichText::new("…").color(palette.ink_faint), |ui| {
                        if ui.button("Expand all").clicked() {
                            actions.push(Action::ExpandAll);
                            ui.close();
                        }
                        if ui.button("Collapse all").clicked() {
                            actions.push(Action::CollapseAll);
                            ui.close();
                        }
                    });
                });
            });
            let header = ui.allocate_response(vec2(ui.available_width(), 4.0), Sense::hover());
            if header.dnd_hover_payload::<DragItem>().is_some() {
                let rect = header.rect.expand2(vec2(0.0, 3.0));
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(RADIUS_SMALL),
                    palette.accent_soft,
                );
            }
            if let Some(item) = header.dnd_release_payload::<DragItem>() {
                match &*item {
                    DragItem::Bookmarks(ids) => {
                        actions.push(Action::MoveBookmarks(ids.clone(), None));
                    }
                    DragItem::Collection(id) => {
                        actions.push(Action::MoveCollection {
                            id: id.clone(),
                            parent: None,
                        });
                    }
                }
            }

            let flattened = flatten(&app.collections, &app.expanded);
            if flattened.is_empty() {
                ui.label(
                    RichText::new("No collections yet")
                        .font(look.ui_small.clone())
                        .color(palette.ink_faint),
                );
            }
            for (collection, depth) in flattened {
                collection_row(ui, app, &look, &collection, depth, &mut actions);
            }

            ui.add_space(12.0);
            hairline(ui, &look);
            ui.add_space(8.0);

            // Tags.
            section_label(ui, "Tags", &look);
            ui.add_space(2.0);
            let limit = if app.show_tags_all {
                app.tags.len()
            } else {
                12
            };
            if app.tags.is_empty() {
                ui.label(
                    RichText::new("No tags yet")
                        .font(look.ui_small.clone())
                        .color(palette.ink_faint),
                );
            }
            for tag in app.tags.iter().take(limit) {
                let response = tag_row(
                    ui,
                    &look,
                    &tag.tag,
                    tag.count,
                    matches!(&app.view, View::Tag(active) if active == &tag.tag),
                );
                if response.clicked() {
                    actions.push(Action::SetView(View::Tag(tag.tag.clone())));
                }
            }
            if app.tags.len() > 12 {
                let label = if app.show_tags_all {
                    "Show less".to_string()
                } else {
                    format!("Show all {} tags", app.tags.len())
                };
                if ui
                    .add(
                        Button::new(RichText::new(label).font(look.ui_small.clone()))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    )
                    .clicked()
                {
                    app.show_tags_all = !app.show_tags_all;
                }
            }
        });

    for action in actions {
        app.push(action);
    }
}

fn count_all(app: &DewdropApp) -> usize {
    app.stats.articles.saturating_sub(app.stats.trashed)
}

/// One smart-view row. Returns its response for drag & drop targets.
fn nav_row(
    ui: &mut Ui,
    look: &Look,
    label: &str,
    count: usize,
    active: bool,
    target: View,
    actions: &mut Vec<Action>,
) -> egui::Response {
    let palette = look.palette;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let hovered = response.hovered();
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.accent_soft);
    } else if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.paper);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        if active { palette.accent } else { palette.ink },
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(11.0),
        palette.ink_faint,
    );
    if response.clicked() {
        actions.push(Action::SetView(target));
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response
}

fn tag_row(ui: &mut Ui, look: &Look, tag: &str, count: usize, active: bool) -> egui::Response {
    let palette = look.palette;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.accent_soft);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.paper);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("#{tag}"),
        FontId::proportional(12.5),
        if active {
            palette.accent
        } else {
            palette.ink_soft
        },
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(10.5),
        palette.ink_faint,
    );
    response
}

fn collection_row(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    collection: &dewdrop_core::Collection,
    depth: usize,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let active = matches!(&app.view, View::Collection(id) if id == &collection.id);
    let has_children = !app.collections.children(Some(&collection.id)).is_empty();
    let expanded = app.expanded.contains(&collection.id);
    let count = app.collection_count(&collection.id);

    let width = ui.available_width();
    let indent = (depth.min(10) * 13) as f32;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 27.0), Sense::click_and_drag());
    let hovered = response.hovered();
    let drop_hover = response.dnd_hover_payload::<DragItem>().is_some();

    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.accent_soft);
    } else if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.paper);
    }
    if drop_hover {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(RADIUS_MEDIUM),
            Stroke::new(1.5, palette.accent),
            egui::StrokeKind::Inside,
        );
    }

    let caret_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + indent, rect.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    let caret = ui.interact(caret_rect, response.id.with("caret"), Sense::click());
    let mut text_x = rect.left() + indent + 16.0;
    if has_children {
        let center = caret_rect.center();
        let color = palette.ink_faint;
        let points = if expanded {
            vec![
                egui::pos2(center.x - 4.0, center.y - 2.0),
                egui::pos2(center.x + 4.0, center.y - 2.0),
                egui::pos2(center.x, center.y + 3.0),
            ]
        } else {
            vec![
                egui::pos2(center.x - 2.0, center.y - 4.0),
                egui::pos2(center.x + 3.0, center.y),
                egui::pos2(center.x - 2.0, center.y + 4.0),
            ]
        };
        ui.painter()
            .add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    }
    if let Some(color) = collection.color.as_deref().and_then(parse_color) {
        ui.painter()
            .circle_filled(egui::pos2(text_x + 3.0, rect.center().y), 3.2, color);
        text_x += 12.0;
    }
    let title = truncate(&collection.title, 30);
    ui.painter().text(
        egui::pos2(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        if active { palette.accent } else { palette.ink },
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(10.5),
        palette.ink_faint,
    );

    if caret.clicked() && has_children {
        actions.push(Action::ToggleExpand(collection.id.clone()));
    } else if response.clicked() {
        actions.push(Action::SetView(View::Collection(collection.id.clone())));
    }
    if response.double_clicked() && has_children {
        actions.push(Action::ToggleExpand(collection.id.clone()));
    }
    if response.dragged() {
        response.dnd_set_drag_payload(DragItem::Collection(collection.id.clone()));
    }

    if let Some(item) = response.dnd_release_payload::<DragItem>() {
        match &*item {
            DragItem::Bookmarks(ids) => {
                actions.push(Action::MoveBookmarks(
                    ids.clone(),
                    Some(collection.id.clone()),
                ));
            }
            DragItem::Collection(moved) if moved != &collection.id => {
                actions.push(Action::MoveCollection {
                    id: moved.clone(),
                    parent: Some(collection.id.clone()),
                });
            }
            DragItem::Collection(_) => {}
        }
    }

    let id = collection.id.clone();
    let title = collection.title.clone();
    response.context_menu(|ui| {
        ui.set_min_width(210.0);
        ui.label(RichText::new(&title).strong().color(palette.ink));
        ui.separator();
        if ui.button("Open").clicked() {
            actions.push(Action::SetView(View::Collection(id.clone())));
            ui.close();
        }
        if ui.button("New subcollection…").clicked() {
            actions.push(Action::NewSubcollection(id.clone()));
            ui.close();
        }
        if ui.button("Rename…").clicked() {
            actions.push(Action::EditCollection(id.clone()));
            ui.close();
        }
        if collection.parent_id.is_some() && ui.button("Move to root").clicked() {
            actions.push(Action::MoveCollection {
                id: id.clone(),
                parent: None,
            });
            ui.close();
        }
        ui.menu_button("Sort", |ui| {
            if ui.button("Move up").clicked() {
                actions.push(Action::ReorderCollection {
                    id: id.clone(),
                    delta: -1,
                });
                ui.close();
            }
            if ui.button("Move down").clicked() {
                actions.push(Action::ReorderCollection {
                    id: id.clone(),
                    delta: 1,
                });
                ui.close();
            }
        });
        ui.menu_button("Color", |ui| {
            ui.horizontal_wrapped(|ui| {
                for color in COLOR_SWATCHES {
                    let (rect, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 8.0, color.1);
                    if response.clicked() {
                        actions.push(Action::SetCollectionColor {
                            id: id.clone(),
                            color: Some(color.0.to_string()),
                        });
                        ui.close();
                    }
                    response.on_hover_text(color.0);
                }
            });
            if ui.button("No color").clicked() {
                actions.push(Action::SetCollectionColor {
                    id: id.clone(),
                    color: None,
                });
                ui.close();
            }
        });
        ui.separator();
        if ui
            .button(RichText::new("Delete collection…").color(palette.error))
            .clicked()
        {
            actions.push(Action::AskDeleteCollection(id.clone()));
            ui.close();
        }
    });
}

const COLOR_SWATCHES: [(&str, Color32); 8] = [
    ("#e85d66", Color32::from_rgb(0xe8, 0x5d, 0x66)),
    ("#ee9448", Color32::from_rgb(0xee, 0x94, 0x48)),
    ("#f2d04c", Color32::from_rgb(0xf2, 0xd0, 0x4c)),
    ("#5db375", Color32::from_rgb(0x5d, 0xb3, 0x75)),
    ("#3fa99a", Color32::from_rgb(0x3f, 0xa9, 0x9a)),
    ("#5a8fd6", Color32::from_rgb(0x5a, 0x8f, 0xd6)),
    ("#9a6ac9", Color32::from_rgb(0x9a, 0x6a, 0xc9)),
    ("#8b8b8b", Color32::from_rgb(0x8b, 0x8b, 0x8b)),
];

fn parse_color(value: &str) -> Option<Color32> {
    let hex = value.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let red = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let green = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color32::from_rgb(red, green, blue))
}

fn flatten(
    tree: &CollectionTree,
    expanded: &std::collections::BTreeSet<String>,
) -> Vec<(dewdrop_core::Collection, usize)> {
    let mut out = Vec::new();
    fn walk(
        tree: &CollectionTree,
        expanded: &std::collections::BTreeSet<String>,
        parent: Option<&str>,
        depth: usize,
        out: &mut Vec<(dewdrop_core::Collection, usize)>,
    ) {
        if depth > 10 {
            return;
        }
        for child in tree.children(parent) {
            out.push((child.clone(), depth));
            if expanded.contains(&child.id) {
                walk(tree, expanded, Some(&child.id), depth + 1, out);
            }
        }
    }
    walk(tree, expanded, None, 0, &mut out);
    out
}
