//! Visual identity: warm paper, ink text and a single rust accent.
//!
//! The palette is intentionally small. Reading apps fail when the chrome competes
//! with the text, so everything that is not the article uses low-contrast warm
//! grays, and only interactive elements get the accent.

use egui::{
    Color32, Context, FontFamily, FontId, Margin, Stroke, TextStyle, ThemePreference, Visuals,
};

use crate::fonts;

/// Colours for one theme.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Main canvas.
    pub paper: Color32,
    /// Sidebar and toolbar background.
    pub paper_alt: Color32,
    /// Cards and selected rows.
    pub card: Color32,
    /// Primary text (article body and titles).
    pub ink: Color32,
    /// Secondary text (metadata).
    pub ink_soft: Color32,
    /// Tertiary text (hints, counts).
    pub ink_faint: Color32,
    /// Hairlines and separators.
    pub line: Color32,
    /// Accent: links and active elements.
    pub accent: Color32,
    /// Accent with a light background role.
    pub accent_soft: Color32,
    /// Code block background.
    pub code_bg: Color32,
    /// Success / pending / error indicators.
    pub ok: Color32,
    pub warn: Color32,
    pub error: Color32,
}

impl Palette {
    /// Warm paper, readable in daylight.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            paper: Color32::from_rgb(0xfb, 0xf8, 0xf2),
            paper_alt: Color32::from_rgb(0xf3, 0xed, 0xe3),
            card: Color32::from_rgb(0xff, 0xfd, 0xf8),
            ink: Color32::from_rgb(0x24, 0x1f, 0x1a),
            ink_soft: Color32::from_rgb(0x6b, 0x62, 0x59),
            ink_faint: Color32::from_rgb(0x9a, 0x90, 0x86),
            line: Color32::from_rgb(0xe3, 0xd9, 0xc9),
            accent: Color32::from_rgb(0xb4, 0x55, 0x2d),
            accent_soft: Color32::from_rgb(0xf0, 0xd9, 0xcc),
            code_bg: Color32::from_rgb(0xf1, 0xea, 0xdf),
            ok: Color32::from_rgb(0x4f, 0x77, 0x4a),
            warn: Color32::from_rgb(0xb0, 0x7a, 0x1f),
            error: Color32::from_rgb(0xa3, 0x3b, 0x32),
        }
    }

    /// Night reading: warm dark greys, never pure black.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            paper: Color32::from_rgb(0x16, 0x13, 0x10),
            paper_alt: Color32::from_rgb(0x1c, 0x18, 0x14),
            card: Color32::from_rgb(0x22, 0x1d, 0x18),
            ink: Color32::from_rgb(0xec, 0xe4, 0xd8),
            ink_soft: Color32::from_rgb(0xa8, 0x9c, 0x8d),
            ink_faint: Color32::from_rgb(0x74, 0x6a, 0x5e),
            line: Color32::from_rgb(0x31, 0x2a, 0x23),
            accent: Color32::from_rgb(0xe0, 0x8a, 0x5f),
            accent_soft: Color32::from_rgb(0x4a, 0x2b, 0x1a),
            code_bg: Color32::from_rgb(0x1e, 0x1a, 0x16),
            ok: Color32::from_rgb(0x8f, 0xb5, 0x86),
            warn: Color32::from_rgb(0xd9, 0xa8, 0x57),
            error: Color32::from_rgb(0xe0, 0x7b, 0x70),
        }
    }
}

/// The active theme, ready to be passed to the widgets.
#[derive(Debug, Clone)]
pub struct Look {
    pub palette: Palette,
    pub body: FontId,
    pub body_small: FontId,
    pub serif: FontId,
    pub serif_large: FontId,
    pub serif_title: FontId,
    pub serif_section: FontId,
    pub serif_subsection: FontId,
    pub mono: FontId,
    /// Interface text (metadata rows, dialogs).
    pub sans: FontId,
    pub sans_small: FontId,
    pub max_line_width: f32,
}

impl Look {
    /// Font used for one heading level of the article.
    #[must_use]
    pub fn heading(&self, level: usize) -> FontId {
        match level {
            1 => self.serif_title.clone(),
            2 => self.serif_large.clone(),
            3 => self.serif_section.clone(),
            4 => self.serif_subsection.clone(),
            _ => self.body.clone(),
        }
    }

    /// Spacing before a heading of `level`.
    #[must_use]
    pub fn heading_gap(&self, level: usize) -> f32 {
        match level {
            1 | 2 => 26.0,
            _ => 20.0,
        }
    }
}

/// Apply the palette, typography and spacing to the context.
///
/// Returns the derived [`Look`] so widgets do not have to recompute font sizes.
pub fn apply(
    ctx: &Context,
    preference: ThemePreference,
    font_size: f32,
    max_line_width: f32,
) -> Look {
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
    visuals.extreme_bg_color = palette.code_bg;
    visuals.faint_bg_color = palette.paper_alt;
    visuals.override_text_color = Some(palette.ink);
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.error;
    visuals.selection.bg_fill = palette.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, palette.ink);
    visuals.window_stroke = Stroke::new(1.0, palette.line);
    visuals.window_corner_radius = 14.into();
    visuals.menu_corner_radius = 8.into();
    visuals.button_frame = true;
    visuals.striped = false;

    visuals.widgets.noninteractive.bg_fill = palette.paper;
    visuals.widgets.noninteractive.weak_bg_fill = palette.paper;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.ink);

    visuals.widgets.inactive.bg_fill = palette.paper_alt;
    visuals.widgets.inactive.weak_bg_fill = palette.paper_alt;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.line);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.inactive.corner_radius = 8.into();

    visuals.widgets.hovered.bg_fill = palette.accent_soft;
    visuals.widgets.hovered.weak_bg_fill = palette.accent_soft;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.hovered.corner_radius = 8.into();

    visuals.widgets.active.bg_fill = palette.accent_soft;
    visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.ink);
    visuals.widgets.active.corner_radius = 8.into();

    visuals.widgets.open.bg_fill = palette.card;
    visuals.widgets.open.weak_bg_fill = palette.card;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.line);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(18);
    style.spacing.menu_margin = Margin::same(8);
    style.spacing.indent = 18.0;
    style.spacing.interact_size.y = 26.0;
    style.spacing.combo_width = 190.0;

    let sans = FontFamily::Proportional;
    let mono = FontFamily::Monospace;
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(12.0, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(15.0, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(14.0, sans.clone()));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(24.0, fonts::serif_family()));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::new(13.5, mono.clone()));
    ctx.set_style(style);

    let serif = fonts::serif_family();
    Look {
        palette,
        body: FontId::new(font_size, serif.clone()),
        body_small: FontId::new(font_size - 3.0, serif.clone()),
        serif: FontId::new(16.0, serif.clone()),
        serif_large: FontId::new(21.0, serif.clone()),
        serif_title: FontId::new(31.0, serif.clone()),
        serif_section: FontId::new(font_size + 3.0, serif.clone()),
        serif_subsection: FontId::new(font_size + 1.0, serif.clone()),
        mono: FontId::new(13.0, mono),
        sans: FontId::new(14.0, sans.clone()),
        sans_small: FontId::new(12.5, sans),
        max_line_width,
    }
}
