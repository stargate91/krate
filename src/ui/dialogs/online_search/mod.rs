mod adjust_step;
mod results_step;
mod search_step;
mod state;
mod track_matcher;

use eframe::egui;

use crate::core::online_types::OnlineProvider;
use crate::ui::cover_preview::show_cover_lightbox_window;
use crate::ui::{ActiveDialog, KrateApp};

use adjust_step::{ensure_mb_cover_zoom_texture, render_step_adjust_tags};
use results_step::render_step_results_list;
use search_step::render_step_search_by;

pub use state::{OnlineSearchDialogState, OnlineSearchStep};

pub(super) fn left_cell_label(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    text: impl Into<egui::WidgetText>,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(text).truncate());
        },
    );
}

pub(super) fn left_cell_selectable(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    selected: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            ui.selectable_label(selected, text)
        },
    )
    .inner
}

pub fn show_online_search_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_release = false;

    let screen = ctx.content_rect();
    let (win_id, win_title, default_size, min_size, max_size) = match app.dialogs.online.step {
        OnlineSearchStep::SearchBy => {
            let src_desc = if app.dialogs.online.provider == OnlineProvider::Discogs {
                format!("Discogs ({})", app.dialogs.online.discogs_mode.label())
            } else {
                app.dialogs.online.provider.label()
            };
            (
                "online_step_search_v2",
                format!("Search by — {src_desc}"),
                egui::vec2(390.0, 140.0),
                egui::vec2(320.0, 120.0),
                egui::vec2(580.0, 260.0),
            )
        }
        OnlineSearchStep::ResultsList => (
            "online_step_results_v3",
            "List of search results...".to_string(),
            egui::vec2(900.0, 420.0),
            egui::vec2(620.0, 260.0),
            screen.size() * 0.92,
        ),
        OnlineSearchStep::AdjustTags => {
            let sub = app
                .dialogs
                .online
                .selected_detail
                .as_ref()
                .map(|d| format!("{}: {} - {}", app.dialogs.online.provider.label(), d.artist, d.title))
                .unwrap_or_else(|| "Adjust tag information".to_string());
            (
                "online_step_adjust_v2",
                sub,
                egui::vec2(960.0, 560.0),
                egui::vec2(740.0, 440.0),
                screen.size() * 0.94,
            )
        }
    };

    let clamped_default = egui::vec2(
        default_size.x.min(max_size.x.max(min_size.x)),
        default_size.y.min(max_size.y.max(min_size.y)),
    );
    let default_pos = screen.center() - clamped_default * 0.5;

    egui::Window::new(win_title)
        .id(egui::Id::unique(win_id))
        .open(&mut open)
        .default_pos(default_pos)
        .default_size(clamped_default)
        .min_size(min_size)
        .max_size(max_size)
        .resizable(true)
        .show(ctx, |ui| match app.dialogs.online.step {
            OnlineSearchStep::SearchBy => render_step_search_by(app, s, ui),
            OnlineSearchStep::ResultsList => render_step_results_list(app, s, ctx, ui),
            OnlineSearchStep::AdjustTags => {
                render_step_adjust_tags(app, s, ctx, ui, &mut should_apply_release);
            }
        });

    if app.dialogs.online.cover_zoom_open
        && let Some(art) = app
            .dialogs
            .online
            .covers
            .get(app.dialogs.online.cover_preview_idx)
            .cloned()
        && let Some(detail) = app.dialogs.online.selected_detail.clone()
    {
        let tex_key = format!("{}_{}", detail.id, app.dialogs.online.cover_preview_idx);
        if let Some(tex_id) =
            ensure_mb_cover_zoom_texture(&mut app.dialogs.online, ctx, &art, &tex_key)
        {
            show_cover_lightbox_window(
                ctx,
                "Cover Art Preview",
                tex_id,
                &art,
                520.0,
                &mut app.dialogs.online.cover_zoom_open,
            );
        } else {
            app.dialogs.online.cover_zoom_open = false;
            app.dialogs.online.error = Some("Failed decoding cover image for zoom preview.".to_string());
        }
    }

    if should_apply_release {
        app.apply_selected_online_release();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
