//! Widgets and panels of the desktop application.
//!
//! The UI is immediate mode and reads state from [`crate::app::DewdropApp`];
//! user intents are pushed back as [`crate::app::Action`] values, so nothing
//! here performs I/O directly except decoding a cached cover image.

mod content;
mod details;
mod dialogs;
mod highlights;
mod modals;
mod sidebar;

use dewdrop_core::highlights::HighlightColor;
use egui::{
    Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, Ui, vec2,
};

use crate::theme::Look;

pub use content::content;
pub use details::details;
pub use dialogs::{ai, duplicates, settings};
pub use highlights::highlights_page;
pub use modals::dialogs;
pub use sidebar::sidebar;

/// Solid colour used for one highlight token.
pub fn highlight_color(color: HighlightColor) -> Color32 {
    match color {
        HighlightColor::Yellow => Color32::from_rgb(0xf2, 0xd0, 0x4c),
        HighlightColor::Red => Color32::from_rgb(0xe8, 0x5d, 0x66),
        HighlightColor::Orange => Color32::from_rgb(0xee, 0x94, 0x48),
        HighlightColor::Green => Color32::from_rgb(0x5d, 0xb3, 0x75),
        HighlightColor::Teal => Color32::from_rgb(0x3f, 0xa9, 0x9a),
        HighlightColor::Blue => Color32::from_rgb(0x5a, 0x8f, 0xd6),
        HighlightColor::Indigo => Color32::from_rgb(0x6f, 0x74, 0xc9),
        HighlightColor::Purple => Color32::from_rgb(0x9a, 0x6a, 0xc9),
        HighlightColor::Pink => Color32::from_rgb(0xd8, 0x6f, 0xa8),
        HighlightColor::Brown => Color32::from_rgb(0x9c, 0x7a, 0x5c),
        HighlightColor::Gray => Color32::from_rgb(0x8b, 0x8b, 0x8b),
        HighlightColor::Cyan => Color32::from_rgb(0x4f, 0xb6, 0xc9),
    }
}

const DOMAIN_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x4f, 0x6d, 0xa8),
    Color32::from_rgb(0x8a, 0x5a, 0xa0),
    Color32::from_rgb(0x3f, 0x8a, 0x7a),
    Color32::from_rgb(0xb0, 0x6a, 0x3c),
    Color32::from_rgb(0x9c, 0x4f, 0x5e),
    Color32::from_rgb(0x6a, 0x7a, 0x3f),
    Color32::from_rgb(0x3f, 0x76, 0x9c),
    Color32::from_rgb(0x7a, 0x5f, 0x8a),
];

/// Deterministic colour for a domain, used by covers without an image.
pub fn domain_color(domain: &str) -> Color32 {
    let hash = domain.bytes().fold(0u32, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(u32::from(byte))
    });
    DOMAIN_COLORS[(hash as usize) % DOMAIN_COLORS.len()]
}

/// Mix two colours.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (f32::from(a.r()) * (1.0 - t) + f32::from(b.r()) * t) as u8,
        (f32::from(a.g()) * (1.0 - t) + f32::from(b.g()) * t) as u8,
        (f32::from(a.b()) * (1.0 - t) + f32::from(b.b()) * t) as u8,
        255,
    )
}

/// Initial shown on a fallback cover.
pub fn initial(text: &str) -> String {
    text.trim()
        .chars()
        .find(|character| character.is_alphanumeric())
        .map(|character| character.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "#".to_string())
}

/// Draw the deterministic gradient cover used when there is no image.
pub fn paint_placeholder(painter: &Painter, rect: Rect, label: &str, domain: &str, look: &Look) {
    let base = domain_color(domain);
    let light = mix(base, Color32::WHITE, 0.18);
    let dark = mix(base, Color32::BLACK, 0.28);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), light);
    mesh.colored_vertex(rect.right_top(), base);
    mesh.colored_vertex(rect.right_bottom(), dark);
    mesh.colored_vertex(rect.left_bottom(), mix(base, Color32::BLACK, 0.12));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));

    let size = (rect.height() * 0.34).clamp(18.0, 54.0);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial(label),
        FontId::proportional(size),
        Color32::from_white_alpha(210),
    );
    if rect.height() > 60.0 {
        painter.text(
            rect.left_bottom() + vec2(10.0, -8.0),
            Align2::LEFT_BOTTOM,
            truncate(domain, 32),
            look.ui_small.clone(),
            Color32::from_white_alpha(190),
        );
    }
}

/// Draw a stored cover texture, cropped to fill `rect`.
pub fn paint_texture(painter: &Painter, rect: Rect, texture: &egui::TextureHandle) {
    let size = texture.size_vec2();
    let target_aspect = rect.width() / rect.height().max(1.0);
    let image_aspect = size.x / size.y.max(1.0);
    let uv = if image_aspect > target_aspect {
        let width = target_aspect / image_aspect;
        Rect::from_min_max(
            Pos2::new((1.0 - width) / 2.0, 0.0),
            Pos2::new((1.0 + width) / 2.0, 1.0),
        )
    } else {
        let height = image_aspect / target_aspect;
        Rect::from_min_max(
            Pos2::new(0.0, (1.0 - height) / 2.0),
            Pos2::new(1.0, (1.0 + height) / 2.0),
        )
    };
    painter.image(texture.id(), rect, uv, Color32::WHITE);
}

/// Small accent button used for the main action of a panel.
pub fn primary_button(ui: &mut Ui, label: &str, look: &Look) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE))
            .fill(look.palette.accent)
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_MEDIUM))
            .min_size(vec2(0.0, 30.0)),
    )
}

/// Quiet text button.
pub fn ghost_button(ui: &mut Ui, label: &str, look: &Look) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(look.palette.ink_soft))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_MEDIUM))
            .min_size(vec2(0.0, 28.0)),
    )
}

/// Toggle-style chip, used for tags, filters and view modes.
pub fn chip(ui: &mut Ui, label: &str, look: &Look, active: bool) -> Response {
    let (fill, text) = if active {
        (look.palette.accent_soft, look.palette.accent)
    } else {
        (look.palette.paper_alt, look.palette.ink_soft)
    };
    ui.add(
        egui::Button::new(RichText::new(label).font(look.ui_small.clone()).color(text))
            .fill(fill)
            .stroke(Stroke::new(
                1.0,
                if active {
                    look.palette.accent
                } else {
                    look.palette.line
                },
            ))
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_SMALL))
            .min_size(vec2(0.0, 22.0)),
    )
}

/// Section caption used above sidebar groups and settings blocks.
pub fn section_label(ui: &mut Ui, label: &str, look: &Look) {
    ui.label(
        RichText::new(label)
            .font(FontId::proportional(11.5))
            .color(look.palette.ink_soft)
            .strong(),
    );
}

/// Hairline separator.
pub fn hairline(ui: &mut Ui, look: &Look) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, look.palette.line);
}

/// Host of a URL, without `www.`, for row metadata.
pub fn url_host(url: &str) -> String {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    if host.is_empty() {
        url.to_string()
    } else {
        host.trim_start_matches("www.").to_string()
    }
}

/// First `max` characters, with an ellipsis when shortened.
pub fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// `1 marcador`, `12 marcadores`.
pub fn plural(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

/// Bottom status bar: migration notice, messages, selection and API state.
pub fn status_bar(ui: &mut Ui, app: &mut crate::app::DewdropApp) {
    let look = app.look().clone();
    let palette = look.palette;
    ui.horizontal(|ui| {
        ui.set_width(ui.available_width());
        let message = app
            .status_line()
            .filter(|(_, at)| at.elapsed().as_secs() < 12)
            .map(|(text, _)| text.clone());
        let left = if let Some(message) = message {
            let is_error = message.starts_with("error");
            RichText::new(message)
                .font(look.ui_small.clone())
                .color(if is_error {
                    palette.error
                } else {
                    palette.ink_soft
                })
        } else if app.migration_visible
            && let Some(report) = &app.migration
            && report.migrated
        {
            RichText::new(report.summary())
                .font(look.ui_small.clone())
                .color(palette.ok)
        } else {
            RichText::new(crate::ui::content::shortcut_hint())
                .font(look.ui_small.clone())
                .color(palette.ink_faint)
        };
        ui.label(left);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("? Shortcuts")
                            .font(FontId::proportional(10.5))
                            .color(palette.ink_faint),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE),
                )
                .clicked()
            {
                app.push(crate::app::Action::ToggleShortcuts);
            }
            ui.label(
                RichText::new(format!("v{}", dewdrop_core::VERSION))
                    .font(FontId::proportional(10.5))
                    .color(palette.ink_faint),
            );
            let api = if app.api_error().is_some() {
                "API error".to_string()
            } else if app.api_enabled() {
                app.api_info().base_url.clone()
            } else {
                "API off".to_string()
            };
            ui.label(RichText::new(api).font(FontId::monospace(10.5)).color(
                if app.api_error().is_some() {
                    palette.error
                } else {
                    palette.ink_faint
                },
            ));
            if app.selected_ids.len() > 1 {
                ui.label(
                    RichText::new(format!("{} selected", app.selected_ids.len()))
                        .font(FontId::proportional(10.5))
                        .color(palette.accent),
                );
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_host_removes_scheme_www_and_path() {
        assert_eq!(url_host("https://www.example.com/a?b=1"), "example.com");
        assert_eq!(url_host("http://127.0.0.1:47821/v1"), "127.0.0.1");
        assert_eq!(url_host("not a url"), "not a url");
    }

    #[test]
    fn fallback_covers_are_deterministic() {
        assert_eq!(domain_color("example.com"), domain_color("example.com"));
        assert_eq!(initial("  ¿Qué es esto?"), "Q");
        assert_eq!(initial("   "), "#");
    }
}
