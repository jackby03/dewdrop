//! Widgets and panels of the desktop application.
//!
//! The UI is immediate mode and reads state through the accessors exposed by
//! [`crate::app::PocketApp`]; user intents are pushed back as
//! [`crate::app::Action`] values, so nothing here performs I/O directly.

mod dialogs;
mod reader;

use egui::{
    Align, CornerRadius, FontFamily, FontId, Layout, Margin, Response, RichText, Sense, TextEdit,
    Ui, UiBuilder, vec2,
};

use crate::app::{Action, Filter, PocketApp};
use crate::theme::Look;

pub use dialogs::{add_dialog, ai, delete_dialog, duplicates, settings};
pub use reader::details;

/// Wordmark and global toolbar.
pub fn toolbar(ui: &mut Ui, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Open Pocket")
                .font(FontId::new(20.0, FontFamily::Proportional))
                .strong()
                .color(palette.accent),
        );
        ui.add_space(6.0);
        egui::Frame::NONE
            .fill(palette.paper_alt)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.label(RichText::new("local").small().color(palette.ink_faint));
            });

        ui.add_space(18.0);
        let reserved = 420.0;
        let search_width = (ui.available_width() - reserved).max(160.0);
        ui.allocate_ui_with_layout(
            vec2(search_width, 36.0),
            Layout::left_to_right(Align::Center),
            |ui| search_field(ui, app, &look),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ghost_button(ui, "Ajustes", &look).clicked() {
                app.push(Action::OpenSettings);
            }
            ui.add_space(2.0);
            sync_button(ui, app, &look);
            ui.add_space(2.0);
            if ghost_button(ui, "IA", &look)
                .on_hover_text("Organizar carpetas y etiquetas con un modelo")
                .clicked()
            {
                app.push(Action::OpenAi);
            }
            ui.add_space(2.0);
            if primary_button(ui, "Añadir", &look).clicked() {
                app.push(Action::OpenAdd);
            }
            ui.add_space(2.0);
        });
    });
}

fn search_field(ui: &mut Ui, app: &mut PocketApp, look: &Look) {
    let focus = app.consume_focus_search();
    let id = egui::Id::new("open-pocket-search");
    let mut changed = false;

    egui::Frame::NONE
        .fill(look.palette.paper_alt)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let response = ui.add(
                TextEdit::singleline(app.query_mut())
                    .id(id)
                    .hint_text("Buscar en la biblioteca…  (Ctrl+K)")
                    .frame(false)
                    .desired_width(f32::INFINITY),
            );
            changed = response.changed();
            if focus {
                response.request_focus();
            }
        });

    if changed {
        let query = app.query().to_string();
        app.set_query(query);
    }
}

fn sync_button(ui: &mut Ui, app: &mut PocketApp, look: &Look) {
    let sync = app.sync().clone();
    let (text, color) = if !sync.git_available {
        ("Git no disponible", look.palette.error)
    } else if !sync.has_remote {
        ("Sin remoto", look.palette.ink_faint)
    } else if !sync.conflicts.is_empty() {
        ("Conflictos", look.palette.error)
    } else if sync.pending_changes > 0 || sync.ahead > 0 {
        ("Pendiente", look.palette.warn)
    } else if sync.behind > 0 {
        ("Por descargar", look.palette.accent)
    } else {
        ("Al día", look.palette.ok)
    };

    let response = ghost_button(ui, &format!("  {text}"), look);
    let center = egui::pos2(response.rect.left() + 11.0, response.rect.center().y);
    ui.painter().circle_filled(center, 3.5, color);

    if response.clicked() {
        app.push(Action::Sync);
    }
    let detail = match &sync.remote {
        Some(remote) => format!("{} · rama {}", remote, sync.branch),
        None => "Configura un repositorio en Ajustes → Sincronización".to_string(),
    };
    response.on_hover_text(format!("{}\n{detail}", sync.summary()));
}

/// Thin bar at the bottom with context and counters.
pub fn status_bar(ui: &mut Ui, app: &PocketApp) {
    let look = app.look();
    let palette = look.palette;
    ui.horizontal(|ui| {
        if let Some((message, at)) = app.status_line()
            && at.elapsed().as_secs() < 12
        {
            ui.label(
                RichText::new(message.clone())
                    .small()
                    .color(palette.ink_soft),
            );
        }
        if app.jobs() > 0 {
            ui.add(egui::Spinner::new().size(12.0));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let stats = app.stats();
            ui.label(
                RichText::new(format!(
                    "{} marcadores · {} favoritos",
                    stats.articles, stats.favorites
                ))
                .small()
                .color(palette.ink_faint),
            );
            ui.add_space(14.0);
            let api = if !app.api_enabled() {
                RichText::new("API local desactivada")
                    .small()
                    .color(palette.ink_faint)
            } else if app.api_error().is_some() {
                RichText::new("API local: error")
                    .small()
                    .color(palette.error)
            } else {
                RichText::new(format!("API · {}", app.api_info().base_url))
                    .small()
                    .color(palette.ink_faint)
            };
            ui.label(api).on_hover_text(
                "Dirección que usa la extensión del navegador. \
                 El token y el puerto se cambian en Ajustes → API local.",
            );
        });
    });
}

/// Left column: library filters, folders, sites and tags.
pub fn filters(ui: &mut Ui, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;

    let panel = ui.max_rect();
    let footer_height = 128.0;
    let content_bottom = (panel.bottom() - footer_height).max(panel.top() + 120.0);
    let content_rect =
        egui::Rect::from_min_max(panel.min, egui::pos2(panel.right(), content_bottom));

    let mut content = ui.new_child(
        UiBuilder::new()
            .max_rect(content_rect)
            .layout(Layout::top_down(Align::Min)),
    );

    egui::ScrollArea::vertical()
        .id_salt("sidebar-sections")
        .auto_shrink([false, false])
        .show(&mut content, |ui| {
            let no_extra_filter = app.selected_tag().is_none()
                && app.selected_folder().is_none()
                && !app.selected_unfiled()
                && app.selected_domain().is_none();

            section(ui, "BIBLIOTECA", &look);
            let stats = app.stats().clone();
            for filter in Filter::ALL {
                let selected = no_extra_filter && filter == app.filter();
                if filter_row(ui, filter.label(), filter.count(&stats), selected, &look).clicked() {
                    app.push(Action::SetFilter(filter));
                }
            }

            section(ui, "CARPETAS", &look);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("＋ Nueva carpeta")
                            .small()
                            .color(palette.accent),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::NONE),
                )
                .clicked()
            {
                app.push(Action::FocusFolder);
            }
            if filter_row(
                ui,
                "Sin carpeta",
                app.unfiled_count(),
                app.selected_unfiled(),
                &look,
            )
            .clicked()
            {
                app.push(Action::FilterUnfiled);
            }
            let folders = app.folders().to_vec();
            if folders.is_empty() {
                ui.label(
                    RichText::new("Ninguna todavía: usa el asistente IA o mueve un marcador.")
                        .small()
                        .color(palette.ink_faint),
                );
            }
            for folder in folders {
                let depth = folder.path.matches('/').count();
                let name = folder.path.rsplit('/').next().unwrap_or(&folder.path);
                let label = format!("{}{name}", "  ".repeat(depth));
                let selected = app.selected_folder() == Some(folder.path.as_str());
                if filter_row(ui, &label, folder.count, selected, &look).clicked() {
                    app.push(Action::FilterFolder(Some(folder.path.clone())));
                }
            }

            section(ui, "SITIOS", &look);
            let domains: Vec<_> = app
                .domains()
                .iter()
                .filter(|domain| domain.count > 1)
                .take(8)
                .cloned()
                .collect();
            if domains.is_empty() {
                ui.label(
                    RichText::new("Sin dominios repetidos")
                        .small()
                        .color(palette.ink_faint),
                );
            }
            for domain in domains {
                let selected = app.selected_domain() == Some(domain.domain.as_str());
                if filter_row(ui, &domain.domain, domain.count, selected, &look).clicked() {
                    app.push(Action::FilterDomain(Some(domain.domain.clone())));
                }
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("Ver los {} sitios", app.domain_total()))
                            .small()
                            .color(palette.accent),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::NONE),
                )
                .clicked()
            {
                app.push(Action::OpenDuplicates);
            }

            section(ui, "ETIQUETAS", &look);
            let tags = app.tags().to_vec();
            if tags.is_empty() {
                ui.label(
                    RichText::new("Aún no hay etiquetas")
                        .small()
                        .color(palette.ink_faint),
                );
            }
            for tag in tags {
                let selected = app.selected_tag() == Some(tag.tag.as_str());
                if filter_row(ui, &format!("#{}", tag.tag), tag.count, selected, &look).clicked() {
                    app.push(Action::FilterTag(Some(tag.tag.clone())));
                }
            }
            ui.add_space(8.0);
        });

    let footer_rect =
        egui::Rect::from_min_max(egui::pos2(panel.left(), content_bottom + 8.0), panel.max);
    let mut footer = ui.new_child(
        UiBuilder::new()
            .max_rect(footer_rect)
            .layout(Layout::top_down(Align::Min)),
    );

    let sync = app.sync().clone();
    let card_width = footer.available_width();
    footer.allocate_ui_with_layout(vec2(card_width, 66.0), Layout::top_down(Align::Min), |ui| {
        egui::Frame::NONE
            .fill(palette.card)
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 9))
            .stroke(egui::Stroke::new(1.0, palette.line))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("SINCRONIZACIÓN")
                        .small()
                        .color(palette.ink_faint),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(sync.summary())
                        .small()
                        .color(palette.ink_soft),
                );
                if let Some(remote) = &sync.remote {
                    let short = remote
                        .rsplit(['/', ':'])
                        .next()
                        .unwrap_or(remote)
                        .trim_end_matches(".git");
                    ui.label(RichText::new(short).small().color(palette.ink_faint));
                }
            });
    });
    footer.add_space(6.0);
    footer.label(
        RichText::new("Ctrl+K buscar · Ctrl+N añadir · J/K navegar")
            .small()
            .color(palette.ink_faint),
    );
}

fn section(ui: &mut Ui, label: &str, look: &Look) {
    ui.add_space(12.0);
    ui.label(
        RichText::new(label)
            .font(FontId::new(11.0, FontFamily::Proportional))
            .color(look.palette.ink_faint),
    );
    ui.add_space(4.0);
}

/// Middle column: the article list.
pub fn article_list(ui: &mut Ui, app: &mut PocketApp) {
    let look = app.look().clone();
    let palette = look.palette;

    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(18.0);
        let count = app.hits().len();
        ui.label(
            RichText::new(format!(
                "{count} marcador{}",
                if count == 1 { "" } else { "es" }
            ))
            .small()
            .color(palette.ink_faint),
        );
        if let Some(folder) = app.selected_folder() {
            active_chip(ui, folder, &look);
            if ui.small_button("×").clicked() {
                app.push(Action::FilterFolder(None));
            }
        }
        if app.selected_unfiled() {
            active_chip(ui, "sin carpeta", &look);
            if ui.small_button("×").clicked() {
                app.push(Action::FilterFolder(None));
            }
        }
        if let Some(domain) = app.selected_domain() {
            active_chip(ui, domain, &look);
            if ui.small_button("×").clicked() {
                app.push(Action::FilterDomain(None));
            }
        }
        if let Some(tag) = app.selected_tag() {
            active_chip(ui, &format!("#{tag}"), &look);
            if ui.small_button("×").clicked() {
                app.push(Action::FilterTag(None));
            }
        }
    });
    ui.add_space(8.0);
    ui.separator();

    let hits = app.hits().to_vec();
    let selected = app.selected().map(str::to_string);

    if hits.is_empty() {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Nada por aquí")
                    .font(look.heading_large.clone())
                    .color(palette.ink_soft),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(if app.query().is_empty() {
                    "Guarda una página con «Añadir» o desde la extensión."
                } else {
                    "Prueba con otra búsqueda o quita el filtro."
                })
                .small()
                .color(palette.ink_faint),
            );
        });
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("article-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for hit in hits {
                let is_selected = selected.as_deref() == Some(hit.id.as_str());
                let response = article_row(ui, &hit, is_selected, &look, app);
                if response.double_clicked() {
                    app.push(Action::OpenUrl(hit.url.clone()));
                } else if response.clicked() {
                    app.push(Action::Select(hit.id.clone()));
                }
            }
        });
}

// ---------------------------------------------------------------------------
// Shared widgets
// ---------------------------------------------------------------------------

fn article_row(
    ui: &mut Ui,
    hit: &pocket_core::index::SearchHit,
    selected: bool,
    look: &Look,
    app: &mut PocketApp,
) -> Response {
    let palette = look.palette;
    let width = ui.available_width();
    let height = 96.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());

    let background = if selected {
        palette.accent_soft
    } else if response.hovered() {
        palette.paper_alt
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(
        rect.shrink2(vec2(8.0, 3.0)),
        CornerRadius::same(10),
        background,
    );

    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, rect.top() + 16.0),
            vec2(3.0, height - 32.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), palette.accent);
    }

    let inner = rect.shrink2(vec2(20.0, 12.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_width(inner.width());
    child.spacing_mut().item_spacing.y = 3.0;

    child.add(
        egui::Label::new(
            RichText::new(hit.title.trim())
                .font(look.list_title.clone())
                .color(palette.ink)
                .strong(),
        )
        .wrap_mode(egui::TextWrapMode::Truncate),
    );

    let mut parts = vec![url_host(&hit.url)];
    if let Some(folder) = &hit.folder {
        parts.push(folder.clone());
    }
    parts.push(pocket_core::time::relative_age(&hit.saved_at));
    if hit.favorite {
        parts.push("★".to_string());
    }
    let meta = parts.join(" · ");
    child.label(RichText::new(meta).small().color(palette.ink_faint));

    if !hit.tags.is_empty() {
        let tags = hit
            .tags
            .iter()
            .take(3)
            .map(|tag| format!("#{tag}"))
            .collect::<Vec<_>>()
            .join("   ");
        child.label(RichText::new(tags).small().color(palette.accent));
    }

    response.context_menu(|ui| {
        if ui.button("Abrir en el navegador").clicked() {
            app.push(Action::OpenUrl(hit.url.clone()));
        }
        let folders = app.folders().to_vec();
        ui.menu_button("Mover a carpeta", |ui| {
            if ui.button("Sin carpeta").clicked() {
                app.push(Action::SetFolder(hit.id.clone(), String::new()));
            }
            if folders.is_empty() {
                ui.label(
                    RichText::new("Aún no hay carpetas")
                        .small()
                        .color(look.palette.ink_faint),
                );
            }
            for folder in &folders {
                if ui.button(&folder.path).clicked() {
                    app.push(Action::SetFolder(hit.id.clone(), folder.path.clone()));
                }
            }
            ui.separator();
            if ui.button("Nueva carpeta…").clicked() {
                app.push(Action::Select(hit.id.clone()));
                app.push(Action::FocusFolder);
            }
        });
        if ui.button("Favorito").clicked() {
            app.push(Action::ToggleFavorite(hit.id.clone()));
        }
        if ui.button("Archivar").clicked() {
            app.push(Action::Archive(hit.id.clone()));
        }
        ui.separator();
        if ui.button("Eliminar").clicked() {
            app.push(Action::AskDelete(hit.id.clone()));
        }
    });
    response
}

fn active_chip(ui: &mut Ui, text: &str, look: &Look) {
    let palette = look.palette;
    egui::Frame::NONE
        .fill(palette.accent_soft)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(palette.accent));
        });
}

fn filter_row(ui: &mut Ui, label: &str, count: usize, selected: bool, look: &Look) -> Response {
    let palette = look.palette;
    let width = ui.available_width();
    let height = 30.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let background = if selected {
        palette.accent_soft
    } else if response.hovered() {
        palette.paper
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(
        rect.shrink2(vec2(0.0, 1.0)),
        CornerRadius::same(8),
        background,
    );
    if selected {
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 1.0, rect.top() + 8.0),
            vec2(2.0, height - 16.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(1), palette.accent);
    }

    let inner = rect.shrink2(vec2(10.0, 0.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let color = if selected {
        palette.accent
    } else {
        palette.ink
    };
    child.label(RichText::new(label).color(color).font(look.ui.clone()));
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(RichText::new(count.to_string()).small().color(if selected {
            palette.accent
        } else {
            palette.ink_faint
        }));
    });
    response
}

fn primary_button(ui: &mut Ui, label: &str, look: &Look) -> Response {
    let palette = look.palette;
    ui.add(
        egui::Button::new(RichText::new(label).color(egui::Color32::WHITE).strong())
            .fill(palette.accent)
            .corner_radius(CornerRadius::same(18))
            .min_size(vec2(92.0, 36.0)),
    )
}

fn ghost_button(ui: &mut Ui, label: &str, look: &Look) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(look.palette.ink_soft))
            .fill(look.palette.paper_alt)
            .stroke(egui::Stroke::NONE)
            .corner_radius(CornerRadius::same(18))
            .min_size(vec2(0.0, 36.0)),
    )
}

/// Host part of a URL, without `www.`.
#[must_use]
pub fn url_host(url: &str) -> String {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme);
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host
        .split(':')
        .next()
        .unwrap_or(host)
        .trim_start_matches("www.");
    if host.is_empty() {
        url.to_string()
    } else {
        host.to_string()
    }
}

/// Rounded chip used for tags and filters.
pub fn chip(ui: &mut Ui, text: &str, look: &Look, active: bool) -> Response {
    let palette = look.palette;
    let (fill, color, stroke) = if active {
        (palette.accent, egui::Color32::WHITE, egui::Stroke::NONE)
    } else {
        (palette.paper_alt, palette.ink_soft, egui::Stroke::NONE)
    };
    ui.add(
        egui::Button::new(RichText::new(text).small().color(color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(13))
            .min_size(vec2(0.0, 26.0)),
    )
}

/// Thin separator used inside cards.
pub fn hairline(ui: &mut Ui, look: &Look) {
    let rect = ui.available_rect_before_wrap();
    let y = rect.top() + 1.0;
    ui.painter().hline(
        rect.left()..=rect.right(),
        y,
        egui::Stroke::new(1.0, look.palette.line),
    );
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_host_strips_scheme_and_www() {
        assert_eq!(url_host("https://www.example.com/a/b?c=1"), "example.com");
        assert_eq!(url_host("http://127.0.0.1:47821/v1"), "127.0.0.1");
        assert_eq!(url_host("https://user@example.org/x"), "example.org");
        assert_eq!(url_host("no-url"), "no-url");
    }
}
