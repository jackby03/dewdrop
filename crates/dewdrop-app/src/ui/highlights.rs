//! Global highlights page: every quote in the library, searchable.

use egui::{
    Align, Button, Color32, CornerRadius, FontId, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, vec2,
};

use crate::app::{Action, DewdropApp};
use crate::theme::{Look, RADIUS_LARGE, RADIUS_MEDIUM, RADIUS_SMALL};
use crate::ui::{ghost_button, hairline, highlight_color, plural, truncate};

/// Draw the global highlights page.
pub fn highlights_page(ui: &mut Ui, app: &mut DewdropApp) {
    let look = app.look().clone();
    let palette = look.palette;
    let mut actions: Vec<Action> = Vec::new();

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new("Highlights")
                    .font(FontId::proportional(22.0))
                    .strong()
                    .color(palette.ink),
            );
            ui.label(
                RichText::new(plural(
                    app.highlight_entries.len(),
                    "highlight across the library",
                    "highlights across the library",
                ))
                .font(look.ui_small.clone())
                .color(palette.ink_faint),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            egui::Frame::NONE
                .fill(palette.paper_alt)
                .corner_radius(CornerRadius::same(RADIUS_MEDIUM))
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(Margin::symmetric(9, 5))
                .show(ui, |ui| {
                    ui.set_width(240.0);
                    let response = ui.add(
                        TextEdit::singleline(&mut app.highlight_query)
                            .hint_text("Buscar en los highlights…")
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                    if response.changed() {
                        actions.push(Action::SetHighlightQuery(app.highlight_query.clone()));
                    }
                });
        });
    });
    ui.add_space(6.0);
    hairline(ui, &look);
    ui.add_space(4.0);

    if app.highlight_entries.is_empty() {
        ui.add_space(50.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(if app.highlight_query.trim().is_empty() {
                    "No highlights yet"
                } else {
                    "No matching highlights"
                })
                .font(FontId::proportional(20.0))
                .strong()
                .color(palette.ink),
            );
            ui.label(
                RichText::new(
                    "Open a bookmark and add a highlight in the details panel. \
                     They will all appear here with their notes and links.",
                )
                .font(look.ui.clone())
                .color(palette.ink_soft),
            );
            if !app.highlight_query.trim().is_empty()
                && ghost_button(ui, "Clear search", &look).clicked()
            {
                actions.push(Action::SetHighlightQuery(String::new()));
            }
        });
        for action in actions {
            app.push(action);
        }
        return;
    }

    let entries = app.highlight_entries.clone();
    ScrollArea::vertical()
        .id_salt("highlights-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for entry in &entries {
                let card = egui::Frame::NONE
                    .fill(palette.paper_alt)
                    .corner_radius(CornerRadius::same(RADIUS_LARGE))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let bar_rect =
                                egui::Rect::from_min_size(ui.cursor().min, vec2(3.0, 70.0));
                            ui.painter().rect_filled(
                                bar_rect,
                                CornerRadius::same(RADIUS_SMALL),
                                highlight_color(entry.highlight.color),
                            );
                            ui.add_space(10.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&entry.highlight.text)
                                        .font(FontId::proportional(15.0))
                                        .color(palette.ink),
                                );
                                if !entry.highlight.note.trim().is_empty() {
                                    ui.label(
                                        RichText::new(&entry.highlight.note)
                                            .font(look.ui_small.clone())
                                            .color(palette.ink_soft),
                                    );
                                }
                                ui.add_space(3.0);
                                ui.horizontal(|ui| {
                                    let source = format!(
                                        "{}  ·  {}",
                                        truncate(&entry.article_title, 44),
                                        entry.domain
                                    );
                                    ui.label(
                                        RichText::new(source)
                                            .font(FontId::proportional(11.0))
                                            .color(palette.ink_faint),
                                    );
                                    ui.label(
                                        RichText::new(dewdrop_core::time::human_date(
                                            &entry.highlight.created_at,
                                        ))
                                        .font(FontId::proportional(10.5))
                                        .color(palette.ink_faint),
                                    );
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Go to bookmark")
                                                    .font(FontId::proportional(10.5))
                                                    .color(palette.accent),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE),
                                        )
                                        .clicked()
                                    {
                                        actions
                                            .push(Action::OpenHighlight(entry.article_id.clone()));
                                    }
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Delete")
                                                    .font(FontId::proportional(10.5))
                                                    .color(palette.error),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE),
                                        )
                                        .clicked()
                                    {
                                        actions.push(Action::AskDeleteHighlight {
                                            article_id: entry.article_id.clone(),
                                            highlight_id: entry.highlight.id.clone(),
                                        });
                                    }
                                });
                            });
                        });
                    });
                let response = ui.interact(
                    card.response.rect,
                    card.response.id.with("open"),
                    Sense::click(),
                );
                if response.double_clicked() {
                    actions.push(Action::OpenHighlight(entry.article_id.clone()));
                }
                ui.add_space(8.0);
            }
        });

    for action in actions {
        app.push(action);
    }
}

/// Small colour legend shown at the bottom of the page.
#[allow(dead_code)]
fn legend(ui: &mut Ui, look: &Look) {
    ui.horizontal(|ui| {
        for color in dewdrop_core::highlights::HighlightColor::ALL {
            let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), 4.0, highlight_color(color));
        }
        ui.label(
            RichText::new("each color groups one kind of quote")
                .font(FontId::proportional(10.5))
                .color(look.palette.ink_faint),
        );
    });
}
