//! Visual identity.
//!
//! The palette and the components follow the look of Pocket (getpocket.com): a
//! neutral white/smoke surface, one red accent, soft rounded cards and a
//! sans-serif interface. Open Pocket is a bookmark manager, so the type scale is
//! the interface one (there is no reading pane).

use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, ThemePreference,
    Visuals,
};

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
    /// Tertiary text (hints, counts).
    pub ink_faint: Color32,
    /// Hairlines and separators.
    pub line: Color32,
    /// Pocket red: links and active elements.
    pub accent: Color32,
    /// Accent used as a background.
    pub accent_soft: Color32,
    /// Success / warning / error indicators.
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
}

impl Palette {
    /// White canvas with the Pocket red accent.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            paper: Color32::from_rgb(0xff, 0xff, 0xff),
            paper_alt: Color32::from_rgb(0xf7, 0xf7, 0xf7),
            card: Color32::from_rgb(0xff, 0xff, 0xff),
            ink: Color32::from_rgb(0x1a, 0x1a, 0x1a),
            ink_soft: Color32::from_rgb(0x6b, 0x6b, 0x6b),
            ink_faint: Color32::from_rgb(0x9b, 0x9b, 0x9b),
            line: Color32::from_rgb(0xe5, 0xe5, 0xe5),
            accent: Color32::from_rgb(0xef, 0x40, 0x56),
            accent_soft: Color32::from_rgb(0xfd, 0xec, 0xef),
            ok: Color32::from_rgb(0x2e, 0x7d, 0x4f),
            warn: Color32::from_rgb(0xb2, 0x6b, 0x00),
            error: Color32::from_rgb(0xc6, 0x28, 0x28),
        }
    }

    /// Neutral dark grey, never pure black.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            paper: Color32::from_rgb(0x12, 0x12, 0x12),
            paper_alt: Color32::from_rgb(0x1a, 0x1a, 0x1a),
            card: Color32::from_rgb(0x20, 0x20, 0x20),
            ink: Color32::from_rgb(0xed, 0xed, 0xed),
            ink_soft: Color32::from_rgb(0xa6, 0xa6, 0xa6),
            ink_faint: Color32::from_rgb(0x7a, 0x7a, 0x7a),
            line: Color32::from_rgb(0x2c, 0x2c, 0x2c),
            accent: Color32::from_rgb(0xff, 0x5c, 0x6c),
            accent_soft: Color32::from_rgb(0x3a, 0x1a, 0x20),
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
    /// Big titles (details pane, dialogs).
    pub heading_large: FontId,
    /// Row title in the library list.
    pub list_title: FontId,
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
    visuals.window_corner_radius = 16.into();
    visuals.menu_corner_radius = 12.into();
    visuals.button_frame = true;
    visuals.striped = false;

    visuals.widgets.noninteractive.bg_fill = palette.paper;
    visuals.widgets.noninteractive.weak_bg_fill = palette.paper;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = palette.paper_alt;
    visuals.widgets.inactive.weak_bg_fill = palette.paper_alt;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    visuals.widgets.hovered.bg_fill = palette.accent_soft;
    visuals.widgets.hovered.weak_bg_fill = palette.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);

    visuals.widgets.active.bg_fill = palette.accent_soft;
    visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);

    visuals.widgets.open.bg_fill = palette.paper_alt;
    visuals.widgets.open.weak_bg_fill = palette.paper_alt;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.line);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.window_margin = Margin::same(18);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.indent = 18.0;
    style.spacing.interact_size.y = 28.0;
    style.spacing.combo_width = 190.0;

    let sans = FontFamily::Proportional;
    let mono = FontFamily::Monospace;
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(12.0, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.5, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(14.0, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(22.0, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::new(13.0, mono.clone()));
    ctx.set_style(style);

    Look {
        palette,
        heading_large: FontId::new(23.0, sans.clone()),
        list_title: FontId::new(16.0, sans.clone()),
        mono: FontId::new(13.0, mono),
        ui: FontId::new(14.0, sans.clone()),
        ui_small: FontId::new(12.5, sans),
    }
}
