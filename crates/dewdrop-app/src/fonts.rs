//! Typography: prefer the system's own reading faces over the bundled defaults.
//!
//! egui ships with a small set of fonts; a reading app looks much better with a
//! real serif for the article and the platform UI font for the chrome. We never
//! fail when a font is missing: candidates are tried in order and the defaults
//! are kept as fallbacks.

use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily};

/// Name of the custom serif family used for article text.
pub const SERIF_FAMILY: &str = "op-serif";

/// Serif candidates, best first.
const SERIF: &[&str] = &[
    // Windows
    "C:/Windows/Fonts/georgia.ttf",
    "C:/Windows/Fonts/cambria.ttc",
    "C:/Windows/Fonts/pala.ttf",
    "C:/Windows/Fonts/constan.ttf",
    "C:/Windows/Fonts/times.ttf",
    // macOS
    "/System/Library/Fonts/Supplemental/Georgia.ttf",
    "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
    "/System/Library/Fonts/NewYork.ttf",
    // Linux
    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf",
    "/usr/share/fonts/opentype/noto/NotoSerif-Regular.ttf",
];

/// Sans-serif candidates for the interface.
const SANS: &[&str] = &[
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/tahoma.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
];

/// Monospace candidates for code blocks.
const MONO: &[&str] = &[
    "C:/Windows/Fonts/consola.ttf",
    "C:/Windows/Fonts/CascadiaMono.ttf",
    "C:/Windows/Fonts/cour.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/System/Library/Fonts/SFNSMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
];

/// The serif family, ready to use in a [`egui::FontId`].
#[must_use]
pub fn serif_family() -> FontFamily {
    FontFamily::Name(SERIF_FAMILY.into())
}

/// File name of the serif face that was loaded, for the settings screen.
#[derive(Debug, Clone, Default)]
pub struct LoadedFonts {
    pub serif: Option<String>,
    pub sans: Option<String>,
    pub mono: Option<String>,
}

/// Install the best available fonts into the context.
#[must_use]
pub fn install(ctx: &Context) -> LoadedFonts {
    let mut fonts = FontDefinitions::default();
    let mut loaded = LoadedFonts::default();

    let default_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    // Serif: a dedicated family that falls back to the default proportional set.
    let mut serif_chain: Vec<String> = Vec::new();
    if let Some((name, bytes)) = first_available(SERIF) {
        loaded.serif = Some(name.clone());
        fonts.font_data.insert(
            SERIF_FAMILY.to_string(),
            Arc::new(FontData::from_owned(bytes)),
        );
        serif_chain.push(SERIF_FAMILY.to_string());
    }
    serif_chain.extend(default_proportional.clone());
    fonts.families.insert(serif_family(), serif_chain);

    if let Some((name, bytes)) = first_available(SANS) {
        loaded.sans = Some(name);
        fonts
            .font_data
            .insert("op-sans".to_string(), Arc::new(FontData::from_owned(bytes)));
        let mut chain = vec!["op-sans".to_string()];
        chain.extend(default_proportional);
        fonts.families.insert(FontFamily::Proportional, chain);
    }

    if let Some((name, bytes)) = first_available(MONO) {
        loaded.mono = Some(name);
        fonts
            .font_data
            .insert("op-mono".to_string(), Arc::new(FontData::from_owned(bytes)));
        let mut chain = vec!["op-mono".to_string()];
        chain.extend(default_monospace);
        fonts.families.insert(FontFamily::Monospace, chain);
    }

    ctx.set_fonts(fonts);
    loaded
}

fn first_available(candidates: &[&str]) -> Option<(String, Vec<u8>)> {
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path)
            && !bytes.is_empty()
        {
            let name = std::path::Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| (*path).to_string());
            return Some((name, bytes));
        }
    }
    None
}
