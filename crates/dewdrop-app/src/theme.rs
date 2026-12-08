//! Visual identity.
//!
//! Dewdrop is a quiet personal archive: cool neutrals, ink-like text, one
//! teal accent for interaction and red reserved for errors and destructive
//! actions. The type scale is the interface one; the system serif is used for
//! titles so the app reads like a library, not like a dashboard.

use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, ThemePreference,
    Visuals,
};

use crate::fonts;

/// Corner radius of chips and small badges.
pub const RADIUS_SMALL: u8 = 4;
/// Corner radius of buttons, inputs and rows.
pub const RADIUS_MEDIUM: u8 = 8;
/// Corner radius of cards and panels.
pub const RADIUS_LARGE: u8 = 12;
/// Corner radius of modal windows.
pub const RADIUS_MODAL: u8 = 16;

/// Colours for one theme.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Main canvas.
    pub paper: Color32,
    /// Sidebar and toolbar background.
    pub paper_alt: Color32,
    /// Cards and raised rows.
    pub card: Color32,
    /// Primary text.
    pub ink: Color32,
    /// Secondary text (metadata).
    pub ink_soft: Color32,
    /// Tertiary text (hints, counts). Kept at AA contrast.
    pub ink_faint: Color32,
    /// Hairlines and separators.
    pub line: Color32,
    /// Teal accent: links, active elements and focus.
    pub accent: Color32,
    /// Accent used as a background.
    pub accent_soft: Color32,
    /// Success / warning / error indicators.
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
}

impl Palette {
    /// White canvas with the teal accent.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            paper: Color32::from_rgb(0xff, 0xff, 0xff),
            paper_alt: Color32::from_rgb(0xf5, 0xf6, 0xf8),
            card: Color32::from_rgb(0xff, 0xff, 0xff),
            ink: Color32::from_rgb(0x17, 0x1a, 0x20),
            ink_soft: Color32::from_rgb(0x5b, 0x62, 0x70),
            ink_faint: Color32::from_rgb(0x73, 0x7a, 0x87),
            line: Color32::from_rgb(0xe4, 0xe6, 0xeb),
            accent: Color32::from_rgb(0x0f, 0x76, 0x6e),
            accent_soft: Color32::from_rgb(0xe6, 0xf4, 0xf1),
            ok: Color32::from_rgb(0x2f, 0x7d, 0x4f),
            warn: Color32::from_rgb(0xa1, 0x5c, 0x00),
            error: Color32::from_rgb(0xc6, 0x28, 0x28),
        }
    }

    /// Neutral dark grey, never pure black.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            paper: Color32::from_rgb(0x11, 0x13, 0x18),
            paper_alt: Color32::from_rgb(0x17, 0x1a, 0x20),
            card: Color32::from_rgb(0x1d, 0x21, 0x29),
            ink: Color32::from_rgb(0xec, 0xed, 0xef),
            ink_soft: Color32::from_rgb(0xa7, 0xad, 0xb8),
            ink_faint: Color32::from_rgb(0x8a, 0x90, 0x9c),
            line: Color32::from_rgb(0x2a, 0x2f, 0x38),
            accent: Color32::from_rgb(0x2d, 0xd4, 0xbf),
            accent_soft: Color32::from_rgb(0x12, 0x3b, 0x36),
            ok: Color32::from_rgb(0x6f, 0xbf, 0x8f),
            warn: Color32::from_rgb(0xe0, 0xa4, 0x4c),
            error: Color32::from_rgb(0xff, 0x6b, 0x6b),
        }
    }
}

/// The active theme, ready to be passed to the widgets.
#[derive(Debug, Clone)]
pub struct Look {
    pub palette: Palette,
    /// Big titles (details pane, dialogs), in the system serif.
    pub heading_large: FontId,
    pub mono: FontId,
    /// Interface text.
    pub ui: FontId,
    pub ui_small: FontId,
}

/// Apply the palette, typography and spacing to the context.
pub fn apply(ctx: &Context, preference: ThemePreference) -> Look {
    ctx.set_theme(preference);
    let dark = ctx.theme() == egui::Theme::Dark;
    let palette = if dark {
        Palette::dark()
    } else {
        Palette::light()
    };

    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.panel_fill = palette.paper;
    visuals.window_fill = palette.paper;
    visuals.extreme_bg_color = palette.paper_alt;
    visuals.faint_bg_color = palette.paper_alt;
    visuals.override_text_color = Some(palette.ink);
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.error;
    visuals.selection.bg_fill = palette.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.window_stroke = Stroke::new(1.0, palette.line);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_MODAL);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_LARGE);
    visuals.button_frame = true;
    visuals.striped = false;

    visuals.widgets.noninteractive.bg_fill = palette.paper;
    visuals.widgets.noninteractive.weak_bg_fill = palette.paper;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_MEDIUM);

    visuals.widgets.inactive.bg_fill = palette.paper_alt;
    visuals.widgets.inactive.weak_bg_fill = palette.paper_alt;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_MEDIUM);

    visuals.widgets.hovered.bg_fill = palette.accent_soft;
    visuals.widgets.hovered.weak_bg_fill = palette.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_MEDIUM);

    visuals.widgets.active.bg_fill = palette.accent_soft;
    visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_MEDIUM);

    visuals.widgets.open.bg_fill = palette.paper_alt;
    visuals.widgets.open.weak_bg_fill = palette.paper_alt;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.open.corner_radius = CornerRadius::same(RADIUS_MEDIUM);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.indent = 16.0;
    style.spacing.interact_size.y = 26.0;
    style.spacing.combo_width = 190.0;

    let sans = FontFamily::Proportional;
    let mono = FontFamily::Monospace;
    let serif = fonts::serif_family();
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(11.5, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.5, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(13.5, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(20.0, serif.clone()));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::new(12.5, mono.clone()));
    ctx.set_style(style);

    Look {
        palette,
        heading_large: FontId::new(20.0, serif),
        mono: FontId::new(12.5, mono),
        ui: FontId::new(13.5, sans.clone()),
        ui_small: FontId::new(12.0, sans),
    }
}
