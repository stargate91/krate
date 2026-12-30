use eframe::egui;

use crate::core::actions::{ActionGroup, group_action_groups_by_folder};
use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::online_types::OnlineProvider;
use crate::core::websources::WebSourceDef;
use crate::ui::ActiveDialog;
use crate::ui::icons::{IconKind, paint_icon};

pub(crate) enum SharedConvertAction {
    OpenDialog(ActiveDialog),
    ImportCueTags,
}

pub(crate) enum SharedTagSourceAction {
    OpenProvider(OnlineProvider, Option<DiscogsSearchMode>),
    OpenCoverSearch,
    RepeatLast,
}

/// Renders a menu item with optional left icon gutter and right-aligned shortcut hint.
pub(crate) fn menu_item_row(
    ui: &mut egui::Ui,
    enabled: bool,
    icon: Option<IconKind>,
    reserve_icon_gutter: bool,
    label: &str,
    shortcut: &str,
    min_width: f32,
) -> bool {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let label_galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), font.clone(), egui::Color32::WHITE);
    let sc_galley = if shortcut.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(shortcut.to_string(), font, egui::Color32::WHITE),
        )
    };
    let icon_gutter = if reserve_icon_gutter || icon.is_some() {
        20.0
    } else {
        0.0
    };
    let pad_x = 6.0;
    let gap = if sc_galley.is_some() { 18.0 } else { 0.0 };
    let needed_w = pad_x * 2.0
        + icon_gutter
        + label_galley.size().x
        + sc_galley.as_ref().map_or(0.0, |g| g.size().x)
        + gap;
    let width = needed_w.max(ui.available_width()).max(min_width);
    let height = ui.spacing().interact_size.y;

    let clicked = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let visuals = ui.style().interact(&resp);
                if resp.hovered() && enabled {
                    ui.painter().rect_filled(
                        rect,
                        visuals.corner_radius,
                        ui.visuals().widgets.hovered.weak_bg_fill,
                    );
                }
                let fg = if enabled {
                    visuals.text_color()
                } else {
                    ui.visuals().weak_text_color()
                };
                if let Some(kind) = icon {
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + pad_x + 7.0, rect.center().y),
                        egui::vec2(14.0, 14.0),
                    );
                    paint_icon(ui.painter(), icon_rect, kind, fg);
                }
                ui.painter().galley(
                    egui::pos2(
                        rect.min.x + pad_x + icon_gutter,
                        rect.center().y - label_galley.size().y * 0.5,
                    ),
                    label_galley,
                    fg,
                );
                if let Some(scg) = sc_galley {
                    let sc_color = if enabled {
                        ui.visuals().weak_text_color()
                    } else {
                        ui.visuals().weak_text_color().gamma_multiply(0.6)
                    };
                    ui.painter().galley(
                        egui::pos2(
                            rect.max.x - pad_x - scg.size().x,
                            rect.center().y - scg.size().y * 0.5,
                        ),
                        scg,
                        sc_color,
                    );
                }
            }
            resp.clicked()
        })
        .inner;

    if clicked {
        ui.close();
    }
    clicked
}

pub(crate) fn render_convert_menu_items(
    ui: &mut egui::Ui,
    s: &Strings,
    enabled: bool,
    show_icons: bool,
    show_shortcuts: bool,
) -> Option<SharedConvertAction> {
    let mut act = None;
    let sc = |v: &'static str| if show_shortcuts { v } else { "" };
    let ic = |k: IconKind| show_icons.then_some(k);
    let min_w = if show_icons { 195.0 } else { 210.0 };

    if menu_item_row(ui, enabled, ic(IconKind::TagToFile), show_icons, s.menu_t2f, sc("Alt+1"), min_w) {
        act = Some(SharedConvertAction::OpenDialog(ActiveDialog::TagToFilename));
    }
    if menu_item_row(ui, enabled, ic(IconKind::FileToTag), show_icons, s.menu_f2t, sc("Alt+2"), min_w) {
        act = Some(SharedConvertAction::OpenDialog(ActiveDialog::FilenameToTag));
    }
    if menu_item_row(ui, enabled, ic(IconKind::FileToFile), show_icons, s.menu_f2f, sc("Alt+3"), min_w) {
        act = Some(SharedConvertAction::OpenDialog(ActiveDialog::FilenameToFilename));
    }
    if menu_item_row(ui, enabled, ic(IconKind::TextToTag), show_icons, s.menu_text_to_tag, sc("Alt+4"), min_w) {
        act = Some(SharedConvertAction::OpenDialog(ActiveDialog::TextToTag));
    }
    if menu_item_row(ui, enabled, ic(IconKind::TagToTag), show_icons, s.menu_t2t, sc("Alt+5"), min_w) {
        act = Some(SharedConvertAction::OpenDialog(ActiveDialog::TagToTag));
    }
    if menu_item_row(ui, enabled, None, show_icons, "Import Tags from CUE...", "", min_w) {
        act = Some(SharedConvertAction::ImportCueTags);
    }
    ui.separator();
    if menu_item_row(ui, enabled, ic(IconKind::Hash), show_icons, s.menu_numbering, sc("Ctrl+K"), min_w) {
        act = Some(SharedConvertAction::OpenDialog(ActiveDialog::TrackNumbering));
    }
    act
}

pub(crate) fn render_action_groups_menu_items(
    ui: &mut egui::Ui,
    action_groups: &[ActionGroup],
    enabled: bool,
) -> Option<ActionGroup> {
    let mut chosen = None;
    let grouped = group_action_groups_by_folder(action_groups);
    for (folder, items) in grouped.folders {
        ui.menu_button(folder, |ui| {
            for (lbl, grp) in items {
                if ui.add_enabled(enabled, egui::Button::new(lbl)).clicked() {
                    chosen = Some(grp);
                    ui.close();
                }
            }
        });
    }
    for grp in grouped.root_groups {
        if ui
            .add_enabled(enabled, egui::Button::new(&grp.name))
            .clicked()
        {
            chosen = Some(grp);
            ui.close();
        }
    }
    chosen
}

pub(crate) fn render_tag_sources_menu_items(
    ui: &mut egui::Ui,
    web_sources: &[WebSourceDef],
    last_provider: &OnlineProvider,
    enabled: bool,
    show_icons: bool,
    include_cover_search: bool,
    repeat_shortcut: &str,
) -> Option<SharedTagSourceAction> {
    let mut act = None;
    let min_w = if show_icons { 195.0 } else { 210.0 };
    let ic = |k: IconKind| show_icons.then_some(k);

    if menu_item_row(ui, enabled, ic(IconKind::Globe), show_icons, "MusicBrainz...", "", min_w) {
        act = Some(SharedTagSourceAction::OpenProvider(OnlineProvider::MusicBrainz, None));
    }
    ui.menu_button("Discogs", |ui| {
        for mode in DiscogsSearchMode::ALL {
            if menu_item_row(ui, enabled, None, false, mode.label(), "", 175.0) {
                act = Some(SharedTagSourceAction::OpenProvider(
                    OnlineProvider::Discogs,
                    Some(mode),
                ));
            }
        }
    });
    if menu_item_row(ui, enabled, None, show_icons, "Apple Music (Countries)...", "", min_w) {
        act = Some(SharedTagSourceAction::OpenProvider(OnlineProvider::AppleMusic, None));
    }
    if menu_item_row(ui, enabled, None, show_icons, "iTunes Store (Countries)...", "", min_w) {
        act = Some(SharedTagSourceAction::OpenProvider(OnlineProvider::Itunes, None));
    }
    if menu_item_row(ui, enabled, None, show_icons, "Deezer...", "", min_w) {
        act = Some(SharedTagSourceAction::OpenProvider(OnlineProvider::Deezer, None));
    }
    ui.separator();
    if menu_item_row(ui, enabled, None, show_icons, "AcoustID (Fingerprint)...", "", min_w) {
        act = Some(SharedTagSourceAction::OpenProvider(OnlineProvider::AcoustId, None));
    }
    let custom_ws: Vec<_> = web_sources
        .iter()
        .filter(|w| w.name != "iTunes Store")
        .collect();
    if !custom_ws.is_empty() {
        ui.separator();
        for ws in custom_ws {
            if ui.add_enabled(enabled, egui::Button::new(&ws.name)).clicked() {
                act = Some(SharedTagSourceAction::OpenProvider(
                    OnlineProvider::WebSource(ws.name.clone()),
                    None,
                ));
                ui.close();
            }
        }
    }
    ui.separator();
    if include_cover_search
        && menu_item_row(ui, enabled, None, show_icons, "Cover Art Search...", "", min_w)
    {
        act = Some(SharedTagSourceAction::OpenCoverSearch);
    }
    let repeat_lbl = format!("Repeat ({})", last_provider.label());
    if menu_item_row(ui, enabled, None, show_icons, &repeat_lbl, repeat_shortcut, min_w) {
        act = Some(SharedTagSourceAction::RepeatLast);
    }
    act
}
