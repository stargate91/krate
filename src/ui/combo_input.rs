use eframe::egui;

/// Renders a single-line editable text input with an integrated right-side chevron (`▾`)
/// that toggles a dropdown popup anchored directly to the full input frame.
///
/// Clicking or focusing the text box does not open the dropdown; only clicking the chevron
/// toggles it. Returns the `TextEdit` response.
pub fn combo_text_input(
    ui: &mut egui::Ui,
    edit_id: egui::Id,
    text: &mut String,
    width: Option<f32>,
    hint_text: Option<&str>,
    chevron_tooltip: &str,
    min_popup_width: f32,
    popup_contents: impl FnOnce(&mut egui::Ui, f32),
) -> egui::Response {
    let popup_id = edit_id.with("combo_popup");
    if !ui.is_enabled() && egui::Popup::is_id_open(ui.ctx(), popup_id) {
        egui::Popup::close_id(ui.ctx(), popup_id);
    }

    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let has_focus = ui.ctx().memory(|m| m.has_focus(edit_id));
    let stroke = if has_focus || is_open {
        ui.visuals().selection.stroke
    } else {
        ui.visuals().widgets.inactive.bg_stroke
    };

    let target_w = width.unwrap_or_else(|| ui.available_width());
    let frame_margin_x = 4.0;
    let chevron_w = 18.0;
    let inner_avail = (target_w - frame_margin_x * 2.0 - 2.0).max(36.0);
    let text_w = (inner_avail - chevron_w - 2.0).max(16.0);

    let frame_resp = egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(stroke)
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(frame_margin_x as i8, 1))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;

                let mut edit = egui::TextEdit::singleline(text)
                    .id(edit_id)
                    .frame(egui::Frame::NONE)
                    .desired_width(text_w);
                if let Some(hint) = hint_text {
                    edit = edit.hint_text(hint);
                }
                let edit_resp = ui.add(edit);

                let chevron_resp = ui
                    .scope(|ui| {
                        let w = &mut ui.visuals_mut().widgets;
                        w.inactive.weak_bg_fill = if is_open {
                            w.open.weak_bg_fill
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        w.inactive.bg_fill = if is_open {
                            w.open.bg_fill
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        w.inactive.bg_stroke = egui::Stroke::NONE;
                        ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                        ui.spacing_mut().interact_size = egui::vec2(chevron_w, 18.0);
                        ui.add(egui::Button::new("▾").min_size(egui::vec2(chevron_w, 18.0)))
                            .on_hover_text(chevron_tooltip)
                    })
                    .inner;

                (edit_resp, chevron_resp)
            })
            .inner
        });

    let (edit_resp, chevron_resp) = frame_resp.inner;
    let popup_w = frame_resp.response.rect.width().max(min_popup_width);

    egui::Popup::menu(&chevron_resp)
        .id(popup_id)
        .anchor(&frame_resp.response)
        .width(popup_w)
        .gap(0.0)
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            popup_contents(ui, popup_w);
        });

    edit_resp
}

