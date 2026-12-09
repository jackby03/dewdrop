//! Content panel: header, view switch, selection bar and the bookmark views.

use dewdrop_core::index::SearchHit;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, RichText, ScrollArea,
    Sense, Stroke, TextEdit, Ui, vec2,
};

use crate::app::{Action, DewdropApp, DragItem, SortKey, View, ViewMode};
use crate::theme::{Look, RADIUS_LARGE, RADIUS_MEDIUM, RADIUS_SMALL};
use crate::ui::{
    chip, domain_color, ghost_button, hairline, initial, paint_placeholder, paint_texture, plural,
    primary_button, truncate, url_host,
};

/// Draw the bookmark list and its header.
pub fn content(ui: &mut Ui, app: &mut DewdropApp) {
    let look = app.look().clone();
    let mut actions: Vec<Action> = Vec::new();

    header(ui, app, &look, &mut actions);
    filters(ui, app, &look, &mut actions);
    if app.selected_ids.len() > 1 {
        selection_bar(ui, app, &look, &mut actions);
    }
    ui.add_space(2.0);

    if app.hits.is_empty() {
        empty_state(ui, app, &look, &mut actions);
    } else {
        ScrollArea::vertical()
            .id_salt(("content", app.view_mode == ViewMode::Grid))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let hits = app.hits.clone();
                match app.view_mode {
                    ViewMode::List => {
                        for hit in &hits {
                            list_row(ui, app, &look, hit, &mut actions);
                        }
                    }
                    ViewMode::Simple => {
                        for hit in &hits {
                            simple_row(ui, app, &look, hit, &mut actions);
                        }
                    }
                    ViewMode::Grid => grid(ui, app, &look, &hits, &mut actions),
                }
                if hits.len() >= crate::app::PAGE_SIZE * app.page.max(1)
                    && hits.len() < app.view_count()
                {
                    ui.add_space(14.0);
                    ui.vertical_centered(|ui| {
                        if ghost_button(ui, "Load more", &look).clicked() {
                            actions.push(Action::LoadMore);
                        }
                    });
                }
            });
    }

    for action in actions {
        app.push(action);
    }
}

fn header(ui: &mut Ui, app: &mut DewdropApp, look: &Look, actions: &mut Vec<Action>) {
    let palette = look.palette;
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.set_width(ui.available_width());
        if ghost_button(ui, "☰", look)
            .on_hover_text("Toggle sidebar (Ctrl+B)")
            .clicked()
        {
            actions.push(Action::ToggleSidebar);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = truncate(&app.view_title(), 52);
            ui.label(
                RichText::new(title)
                    .font(look.heading_large.clone())
                    .color(palette.ink),
            );
            let total = app.view_count();
            let loaded = app.hits.len();
            let summary = if loaded < total {
                format!("{} of {}", plural(loaded, "bookmark", "bookmarks"), total)
            } else {
                plural(total, "bookmark", "bookmarks")
            };
            ui.label(
                RichText::new(summary)
                    .font(look.ui_small.clone())
                    .color(palette.ink_faint),
            );
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if app.view.is_trash() && primary_button(ui, "Empty trash…", look).clicked() {
                actions.push(Action::AskEmptyTrash);
            }
            if ghost_button(ui, "Details", look).clicked() {
                actions.push(Action::ToggleDetails);
            }
            ui.add_space(2.0);
            sort_menu(ui, app, look, actions);
            ui.add_space(4.0);
            for mode in ViewMode::ALL.into_iter().rev() {
                let active = app.view_mode == mode;
                if chip(ui, mode.label(), look, active).clicked() {
                    actions.push(Action::SetViewMode(mode));
                }
            }
        });
    });
    ui.add_space(6.0);
    hairline(ui, look);
}

fn sort_menu(ui: &mut Ui, app: &DewdropApp, look: &Look, actions: &mut Vec<Action>) {
    let arrow = if app.sort_desc { "↓" } else { "↑" };
    let label = format!("{} {}", app.sort.short_label(), arrow);
    ui.menu_button(RichText::new(label).font(look.ui_small.clone()), |ui| {
        ui.set_min_width(190.0);
        for key in SortKey::ALL {
            if ui.selectable_label(app.sort == key, key.label()).clicked() {
                actions.push(Action::SetSort(key));
                ui.close();
            }
        }
        ui.separator();
        if ui
            .button(if app.sort_desc {
                "Ascending order"
            } else {
                "Descending order"
            })
            .clicked()
        {
            actions.push(Action::ToggleSortDir);
            ui.close();
        }
    });
}

fn filters(ui: &mut Ui, app: &mut DewdropApp, look: &Look, actions: &mut Vec<Action>) {
    let palette = look.palette;
    let query = app.query.clone();
    let has_view_chip = matches!(app.view, View::Tag(_) | View::Domain(_));
    if query.trim().is_empty() && !has_view_chip {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if !query.trim().is_empty() {
            let label = format!("Search: {}", truncate(&query, 42));
            if chip(ui, &label, look, true)
                .on_hover_text("Clear search")
                .clicked()
            {
                actions.push(Action::ClearQuery);
            }
        }
        match &app.view {
            View::Tag(tag) => {
                if chip(ui, &format!("#{tag}  ×"), look, true).clicked() {
                    actions.push(Action::SetView(View::All));
                }
            }
            View::Domain(domain) => {
                if chip(ui, &format!("{domain}  ×"), look, true).clicked() {
                    actions.push(Action::SetView(View::All));
                }
            }
            View::Collection(_) => {
                ui.label(
                    RichText::new("Includes subcollections")
                        .font(look.ui_small.clone())
                        .color(palette.ink_faint),
                );
            }
            _ => {}
        }
    });
    ui.add_space(2.0);
}

fn selection_bar(ui: &mut Ui, app: &mut DewdropApp, look: &Look, actions: &mut Vec<Action>) {
    let palette = look.palette;
    let count = app.selected_ids.len();
    egui::Frame::NONE
        .fill(palette.accent_soft)
        .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{count} selected"))
                        .font(look.ui_small.clone())
                        .strong()
                        .color(palette.accent),
                );
                ui.add_space(6.0);
                ui.menu_button("Move to…", |ui| {
                    ui.set_min_width(220.0);
                    if ui.button("Unsorted").clicked() {
                        actions.push(Action::MoveSelection(None));
                        ui.close();
                    }
                    for (collection, depth) in choices(&app.collections) {
                        let label = format!("{}{}", "  ".repeat(depth), collection.title);
                        if ui.button(label).clicked() {
                            actions.push(Action::MoveSelection(Some(collection.id)));
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Tag", |ui| {
                    ui.set_min_width(220.0);
                    let response = ui.add(
                        TextEdit::singleline(&mut app.batch_tag)
                            .hint_text("tag")
                            .desired_width(200.0),
                    );
                    let submitted = response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if ui.button("Add to selection").clicked() || submitted {
                        let tag = app.batch_tag.clone();
                        actions.push(Action::TagSelection(tag));
                        ui.close();
                    }
                });
                if ui.button("Favorite").clicked() {
                    actions.push(Action::FavoriteSelection(true));
                }
                if app.view.is_trash() {
                    if ui.button("Restore").clicked() {
                        for id in app.selected_ids.iter() {
                            actions.push(Action::Restore(id.clone()));
                        }
                    }
                    if ui
                        .button(RichText::new("Delete…").color(palette.error))
                        .clicked()
                    {
                        let ids: Vec<String> = app.selected_ids.iter().cloned().collect();
                        actions.push(Action::AskDeleteBookmarks(ids));
                    }
                } else if ui.button("Trash").clicked() {
                    actions.push(Action::TrashSelection);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Clear selection").clicked() {
                        actions.push(Action::ClearSelection);
                    }
                });
            });
        });
    ui.add_space(4.0);
}

fn list_row(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    hit: &SearchHit,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let selected = app.selected_ids.contains(&hit.id);
    let focused = app.selected.as_deref() == Some(hit.id.as_str());
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 62.0), Sense::click_and_drag());
    let hovered = response.hovered();

    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.accent_soft);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.left_top(), vec2(3.0, rect.height())),
            CornerRadius::same(RADIUS_SMALL),
            palette.accent,
        );
    } else if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), palette.paper_alt);
    }
    if focused && !selected {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(RADIUS_MEDIUM),
            Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Inside,
        );
    }

    let thumb = egui::Rect::from_min_size(rect.left_top() + vec2(10.0, 11.0), vec2(40.0, 40.0));
    cover_thumb(ui, app, hit, thumb);

    let text_left = thumb.right() + 10.0;
    let right_reserved = 78.0;
    let text_width = (rect.right() - right_reserved - text_left).max(60.0);
    let title = if hit.title.trim().is_empty() {
        hit.url.as_str()
    } else {
        hit.title.as_str()
    };
    let title = truncate(title, (text_width / 7.2) as usize);
    ui.painter().text(
        egui::pos2(text_left, rect.top() + 14.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(if focused { 14.5 } else { 14.0 }),
        palette.ink,
    );

    let mut meta = vec![
        url_host(&hit.url),
        dewdrop_core::time::relative_age(&hit.saved_at),
    ];
    if !hit.tags.is_empty() {
        let tags: Vec<String> = hit
            .tags
            .iter()
            .take(2)
            .map(|tag| format!("#{tag}"))
            .collect();
        meta.push(tags.join(" "));
    }
    if hit.trashed {
        meta.push("in trash".to_string());
    }
    if hit.status == dewdrop_core::Status::Archived {
        meta.push("archived".to_string());
    }
    let meta = truncate(&meta.join("  ·  "), (text_width / 6.2) as usize);
    ui.painter().text(
        egui::pos2(text_left, rect.top() + 35.0),
        Align2::LEFT_TOP,
        meta,
        look.ui_small.clone(),
        palette.ink_faint,
    );

    // Star and highlight counter.
    let star_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 22.0, rect.center().y),
        vec2(26.0, 26.0),
    );
    let star = ui.interact(star_rect, response.id.with("star"), Sense::click());
    ui.painter().text(
        star_rect.center(),
        Align2::CENTER_CENTER,
        if hit.favorite { "★" } else { "☆" },
        FontId::proportional(16.0),
        if hit.favorite {
            palette.accent
        } else {
            palette.ink_faint
        },
    );
    if star.clicked() {
        actions.push(Action::ToggleFavorite(hit.id.clone()));
    }
    if hit.highlight_count > 0 {
        let marker = egui::pos2(rect.right() - 62.0, rect.center().y);
        ui.painter().rect_filled(
            egui::Rect::from_center_size(marker, vec2(9.0, 4.0)),
            CornerRadius::same(RADIUS_SMALL),
            Color32::from_rgb(0xf2, 0xd0, 0x4c),
        );
        ui.painter().text(
            egui::pos2(marker.x + 8.0, marker.y),
            Align2::LEFT_CENTER,
            hit.highlight_count.to_string(),
            FontId::proportional(10.5),
            palette.ink_faint,
        );
    }

    if response.dragged() {
        response.dnd_set_drag_payload(drag_payload(app, hit));
    }
    click_row(ui, app, &response, hit, actions);
    context_menu(&response, app, look, hit, actions);
}

fn simple_row(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    hit: &SearchHit,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let selected = app.selected_ids.contains(&hit.id);
    let focused = app.selected.as_deref() == Some(hit.id.as_str());
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 27.0), Sense::click_and_drag());
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SMALL), palette.accent_soft);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SMALL), palette.paper_alt);
    }
    if focused && !selected {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            CornerRadius::same(RADIUS_SMALL),
            Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let title = if hit.title.trim().is_empty() {
        hit.url.as_str()
    } else {
        hit.title.as_str()
    };
    let title = truncate(title, ((rect.width() - 210.0) / 7.0).max(12.0) as usize);
    ui.painter().text(
        egui::pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.0),
        palette.ink,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 30.0, rect.center().y),
        Align2::RIGHT_CENTER,
        url_host(&hit.url),
        look.ui_small.clone(),
        palette.ink_faint,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        if hit.favorite { "★" } else { "☆" },
        FontId::proportional(12.0),
        if hit.favorite {
            palette.accent
        } else {
            palette.ink_faint
        },
    );
    if response.dragged() {
        response.dnd_set_drag_payload(drag_payload(app, hit));
    }
    click_row(ui, app, &response, hit, actions);
    context_menu(&response, app, look, hit, actions);
}

fn grid(
    ui: &mut Ui,
    app: &mut DewdropApp,
    look: &Look,
    hits: &[SearchHit],
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    let gap = 12.0;
    let available = ui.available_width();
    let min = 186.0;
    let columns = (((available + gap) / (min + gap)).floor() as usize).clamp(1, 5);
    let card_width =
        ((available - gap * (columns.saturating_sub(1) as f32)) / columns as f32).max(150.0);
    ui.spacing_mut().item_spacing = vec2(gap, gap);
    ui.horizontal_wrapped(|ui| {
        for hit in hits {
            let selected = app.selected_ids.contains(&hit.id);
            let focused = app.selected.as_deref() == Some(hit.id.as_str());
            let (rect, response) =
                ui.allocate_exact_size(vec2(card_width, 184.0), Sense::click_and_drag());
            if selected {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(RADIUS_LARGE),
                    palette.accent_soft,
                );
            } else if response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(RADIUS_LARGE), palette.paper_alt);
            } else {
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(RADIUS_LARGE),
                    Stroke::new(1.0, palette.line),
                    egui::StrokeKind::Inside,
                );
            }
            if focused && !selected {
                ui.painter().rect_stroke(
                    rect.shrink(1.0),
                    CornerRadius::same(RADIUS_LARGE),
                    Stroke::new(1.5, palette.accent),
                    egui::StrokeKind::Inside,
                );
            }

            let cover = egui::Rect::from_min_size(
                rect.left_top() + vec2(7.0, 7.0),
                vec2(rect.width() - 14.0, 104.0),
            );
            if let Some(cover_path) = hit
                .cover
                .as_deref()
                .and_then(|path| app.asset_texture(ui.ctx(), path))
            {
                paint_texture(ui.painter(), cover, &cover_path);
            } else {
                paint_placeholder(
                    ui.painter(),
                    cover,
                    if hit.title.trim().is_empty() {
                        &hit.url
                    } else {
                        &hit.title
                    },
                    &hit.domain,
                    look,
                );
            }

            let title = if hit.title.trim().is_empty() {
                hit.url.as_str()
            } else {
                hit.title.as_str()
            };
            let title = truncate(title, ((card_width - 18.0) / 6.8) as usize);
            ui.painter().text(
                egui::pos2(rect.left() + 9.0, cover.bottom() + 8.0),
                Align2::LEFT_TOP,
                title,
                FontId::proportional(13.0),
                palette.ink,
            );
            ui.painter().text(
                egui::pos2(rect.left() + 9.0, rect.bottom() - 18.0),
                Align2::LEFT_BOTTOM,
                truncate(&url_host(&hit.url), ((card_width - 40.0) / 6.2) as usize),
                look.ui_small.clone(),
                palette.ink_faint,
            );

            let star_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 26.0, rect.bottom() - 28.0),
                vec2(20.0, 20.0),
            );
            let star = ui.interact(star_rect, response.id.with("star"), Sense::click());
            ui.painter().text(
                star_rect.center(),
                Align2::CENTER_CENTER,
                if hit.favorite { "★" } else { "☆" },
                FontId::proportional(14.0),
                if hit.favorite {
                    palette.accent
                } else {
                    palette.ink_faint
                },
            );
            if star.clicked() {
                actions.push(Action::ToggleFavorite(hit.id.clone()));
            }

            if response.dragged() {
                response.dnd_set_drag_payload(drag_payload(app, hit));
            }
            click_row(ui, app, &response, hit, actions);
            context_menu(&response, app, look, hit, actions);
        }
    });
}

fn drag_payload(app: &DewdropApp, hit: &SearchHit) -> DragItem {
    if app.selected_ids.contains(&hit.id) && app.selected_ids.len() > 1 {
        DragItem::Bookmarks(app.selected_ids.iter().cloned().collect())
    } else {
        DragItem::Bookmarks(vec![hit.id.clone()])
    }
}

fn click_row(
    ui: &Ui,
    _app: &mut DewdropApp,
    response: &egui::Response,
    hit: &SearchHit,
    actions: &mut Vec<Action>,
) {
    if response.double_clicked() {
        actions.push(Action::OpenUrl(hit.url.clone()));
        return;
    }
    if response.clicked() {
        let modifiers = ui.input(|input| input.modifiers);
        if modifiers.command {
            actions.push(Action::ToggleSelect(hit.id.clone()));
        } else if modifiers.shift {
            actions.push(Action::SelectRange(hit.id.clone()));
        } else {
            actions.push(Action::Select(hit.id.clone()));
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

fn context_menu(
    response: &egui::Response,
    app: &DewdropApp,
    look: &Look,
    hit: &SearchHit,
    actions: &mut Vec<Action>,
) {
    let palette = look.palette;
    response.context_menu(|ui| {
        ui.set_min_width(210.0);
        ui.label(
            RichText::new(truncate(&hit.title, 46))
                .strong()
                .color(palette.ink),
        );
        ui.separator();
        if ui.button("Open in browser").clicked() {
            actions.push(Action::OpenUrl(hit.url.clone()));
            ui.close();
        }
        if ui.button("Show details").clicked() {
            actions.push(Action::Select(hit.id.clone()));
            ui.close();
        }
        if ui.button("Copy URL").clicked() {
            actions.push(Action::CopyText(hit.url.clone()));
            ui.close();
        }
        if ui
            .button(if hit.favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            })
            .clicked()
        {
            actions.push(Action::ToggleFavorite(hit.id.clone()));
            ui.close();
        }
        ui.menu_button("Move to", |ui| {
            ui.set_min_width(210.0);
            if ui.button("Unsorted").clicked() {
                actions.push(Action::MoveBookmarks(vec![hit.id.clone()], None));
                ui.close();
            }
            for (collection, depth) in choices(&app.collections) {
                let label = format!("{}{}", "  ".repeat(depth), collection.title);
                if ui.button(label).clicked() {
                    actions.push(Action::MoveBookmarks(
                        vec![hit.id.clone()],
                        Some(collection.id),
                    ));
                    ui.close();
                }
            }
        });
        if !app.view.is_trash() {
            if ui.button("Archive").clicked() {
                actions.push(Action::Archive(hit.id.clone()));
                ui.close();
            }
            if ui
                .button(RichText::new("Move to trash").color(palette.error))
                .clicked()
            {
                actions.push(Action::Trash(hit.id.clone()));
                ui.close();
            }
        } else {
            if ui.button("Restore").clicked() {
                actions.push(Action::Restore(hit.id.clone()));
                ui.close();
            }
            if ui
                .button(RichText::new("Delete permanently…").color(palette.error))
                .clicked()
            {
                actions.push(Action::AskDeleteBookmarks(vec![hit.id.clone()]));
                ui.close();
            }
        }
    });
}

fn cover_thumb(ui: &mut Ui, app: &mut DewdropApp, hit: &SearchHit, rect: egui::Rect) {
    if let Some(path) = hit.cover.as_deref()
        && let Some(texture) = app.asset_texture(ui.ctx(), path)
    {
        paint_texture(ui.painter(), rect, &texture);
        return;
    }
    let color = domain_color(&hit.domain);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_MEDIUM), color);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial(if hit.title.trim().is_empty() {
            &hit.url
        } else {
            &hit.title
        }),
        FontId::proportional(16.0),
        Color32::from_white_alpha(220),
    );
}

fn empty_state(ui: &mut Ui, app: &mut DewdropApp, look: &Look, actions: &mut Vec<Action>) {
    let palette = look.palette;
    ui.add_space(46.0);
    ui.vertical_centered(|ui| {
        if !app.query.trim().is_empty() {
            ui.label(
                RichText::new("No results")
                    .font(FontId::proportional(20.0))
                    .strong()
                    .color(palette.ink),
            );
            ui.label(
                RichText::new(format!(
                    "No bookmarks match “{}”.",
                    truncate(&app.query, 60)
                ))
                .font(look.ui.clone())
                .color(palette.ink_soft),
            );
            ui.add_space(10.0);
            if ghost_button(ui, "Clear search", look).clicked() {
                actions.push(Action::ClearQuery);
            }
            return;
        }
        match &app.view {
            View::Trash => {
                ui.label(
                    RichText::new("Trash is empty")
                        .font(FontId::proportional(20.0))
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new("Deleted bookmarks will appear here.")
                        .font(look.ui.clone())
                        .color(palette.ink_soft),
                );
            }
            View::Highlights => {}
            View::Collection(id) => {
                ui.label(
                    RichText::new("This collection is empty")
                        .font(FontId::proportional(21.0))
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new(
                        "Drag bookmarks from another view, add a new one, or create a subcollection.",
                    )
                    .font(look.ui.clone())
                    .color(palette.ink_soft),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Add bookmark", look).clicked() {
                        actions.push(Action::OpenAdd);
                    }
                    if ghost_button(ui, "New subcollection", look).clicked() {
                        actions.push(Action::NewSubcollection(id.clone()));
                    }
                });
            }
            View::Tag(tag) => {
                ui.label(
                    RichText::new(format!("Nothing with #{tag}"))
                        .font(FontId::proportional(21.0))
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new("Try removing this tag from a bookmark.")
                        .font(look.ui.clone())
                        .color(palette.ink_soft),
                );
            }
            View::Domain(domain) => {
                ui.label(
                    RichText::new(format!("Nothing from {domain}"))
                        .font(FontId::proportional(21.0))
                        .strong()
                        .color(palette.ink),
                );
            }
            View::Unsorted => {
                ui.label(
                    RichText::new("Everything is organized")
                        .font(FontId::proportional(21.0))
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new("No bookmarks left in Unsorted.")
                        .font(look.ui.clone())
                        .color(palette.ink_soft),
                );
            }
            View::Favorites => {
                ui.label(
                    RichText::new("No favorites yet")
                        .font(FontId::proportional(21.0))
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new("Click the star on a bookmark to save it here.")
                        .font(look.ui.clone())
                        .color(palette.ink_soft),
                );
            }
            View::All => {
                ui.label(
                    RichText::new("Your library is empty")
                        .font(FontId::proportional(22.0))
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new(
                        "Save a link or import your Raindrop library. \
                         Nothing leaves this computer.",
                    )
                    .font(look.ui.clone())
                    .color(palette.ink_soft),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Add bookmark", look).clicked() {
                        actions.push(Action::OpenAdd);
                    }
                    if ghost_button(ui, "Import…", look).clicked() {
                        actions.push(Action::OpenDataSettings);
                    }
                });
                ui.add_space(18.0);
                ui.label(
                    RichText::new("Ctrl+K search · Ctrl+N new · ? shortcuts")
                        .font(look.ui_small.clone())
                        .color(palette.ink_faint),
                );
            }
        }
    });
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

/// Hint kept for the status bar.
pub fn shortcut_hint() -> &'static str {
    "Ctrl+K search · J/K navigate · X select · F favorite · E edit · Del trash"
}
