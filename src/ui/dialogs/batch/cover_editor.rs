use eframe::egui;

use crate::core::actions::{CoverBatchAction, CoverExportOverwrite};
use crate::core::cover_ops::{CoverResizeMode, CoverTargetFormat};
use crate::core::i18n::Strings;
use crate::core::model::CoverKind;

use super::action_editor::{PatternFieldCtx, render_pattern_input};

pub(super) fn render_cover_action_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    ctrl_w: f32,
    cov: &mut CoverBatchAction,
    mut pat_ctx: Option<PatternFieldCtx<'_>>,
) {
    match cov {
        CoverBatchAction::ImportFromFile {
            pattern,
            pic_type,
            delete_existing,
        } => {
            egui::Grid::new(format!("{id_prefix}_cov_imp_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_cover_file_pattern);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_cov_imp_pat"),
                        pattern,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                    ui.label(s.editor_cover_kind);
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_imp_kind"))
                        .width(ctrl_w)
                        .selected_text(pic_type.label())
                        .show_ui(ui, |ui| {
                            for kind in CoverKind::ALL {
                                ui.selectable_value(pic_type, kind, kind.label());
                            }
                        });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(delete_existing, "Delete existing cover art before importing");
                    ui.end_row();
                });
        }
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            filter_kind,
        } => {
            egui::Grid::new(format!("{id_prefix}_cov_prop_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.checkbox(update_type, s.editor_cover_kind);
                    ui.add_enabled_ui(*update_type, |ui| {
                        egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_prop_kind"))
                            .width(ctrl_w)
                            .selected_text(pic_type.label())
                            .show_ui(ui, |ui| {
                                for kind in CoverKind::ALL {
                                    ui.selectable_value(pic_type, kind, kind.label());
                                }
                            });
                    });
                    ui.end_row();
                    ui.label("Only source type:");
                    let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_prop_fk"))
                        .width(ctrl_w)
                        .selected_text(fk_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(filter_kind, None, "Any");
                            for kind in CoverKind::ALL {
                                ui.selectable_value(filter_kind, Some(kind), kind.label());
                            }
                        });
                    ui.end_row();
                    let mut has_desc = description.is_some();
                    let mut desc_buf = description.clone().unwrap_or_default();
                    if ui.checkbox(&mut has_desc, "Set description:").changed() {
                        *description = has_desc.then_some(desc_buf.clone());
                    }
                    ui.add_enabled_ui(has_desc, |ui| {
                        render_pattern_input(
                            ui,
                            &format!("{id_prefix}_cov_prop_desc"),
                            &mut desc_buf,
                            ctrl_w,
                            &mut pat_ctx,
                        );
                    });
                    if has_desc {
                        *description = Some(desc_buf);
                    }
                    ui.end_row();
                });
        }
        CoverBatchAction::ExportToFile {
            pattern,
            filter_kind,
            export_all,
            overwrite_mode,
            skip_duplicates,
        } => {
            egui::Grid::new(format!("{id_prefix}_cov_exp_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_cover_file_pattern);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_cov_exp_pat"),
                        pattern,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                    ui.label("Filter cover type:");
                    let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_exp_fk"))
                        .width(ctrl_w)
                        .selected_text(fk_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(filter_kind, None, "Any");
                            for kind in CoverKind::ALL {
                                ui.selectable_value(filter_kind, Some(kind), kind.label());
                            }
                        });
                    ui.end_row();
                    ui.label("If file exists:");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_exp_ow"))
                        .width(ctrl_w)
                        .selected_text(overwrite_mode.label())
                        .show_ui(ui, |ui| {
                            for m in [
                                CoverExportOverwrite::Rename,
                                CoverExportOverwrite::Overwrite,
                                CoverExportOverwrite::Skip,
                            ] {
                                ui.selectable_value(overwrite_mode, m, m.label());
                            }
                        });
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.checkbox(export_all, "Export all");
                        ui.checkbox(skip_duplicates, "Skip duplicates");
                    });
                    ui.end_row();
                });
        }
        CoverBatchAction::AdjustCover {
            max_dim,
            resize_mode,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            let mut dim_val = max_dim.unwrap_or(0);
            let mut kb_val = max_size_kb.unwrap_or(0);
            egui::Grid::new(format!("{id_prefix}_cov_adj_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_cover_max_dim);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::DragValue::new(&mut dim_val).range(0..=4096))
                            .changed()
                        {
                            *max_dim = (dim_val > 0).then_some(dim_val);
                        }
                        ui.label("Max KB (0 = unlimited):");
                        if ui
                            .add(egui::DragValue::new(&mut kb_val).range(0..=20480))
                            .changed()
                        {
                            *max_size_kb = (kb_val > 0).then_some(kb_val);
                        }
                    });
                    ui.end_row();
                    ui.label("Resize mode:");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_adj_resize_mode"))
                        .width(ctrl_w)
                        .selected_text(resize_mode.label())
                        .show_ui(ui, |ui| {
                            for rm in CoverResizeMode::ALL {
                                ui.selectable_value(resize_mode, rm, rm.label());
                            }
                        });
                    ui.end_row();
                    ui.label("Target format:");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_adj_fmt"))
                            .selected_text(target_format.label())
                            .show_ui(ui, |ui| {
                                for fmt in [
                                    CoverTargetFormat::KeepOriginal,
                                    CoverTargetFormat::Jpeg,
                                    CoverTargetFormat::Png,
                                ] {
                                    ui.selectable_value(target_format, fmt, fmt.label());
                                }
                            });
                        ui.label(s.lbl_cover_quality);
                        ui.add(egui::DragValue::new(quality).range(10..=100));
                    });
                    ui.end_row();
                    ui.label("Filter cover type:");
                    let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_adj_fk"))
                        .width(ctrl_w)
                        .selected_text(fk_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(filter_kind, None, "Any");
                            for kind in CoverKind::ALL {
                                ui.selectable_value(filter_kind, Some(kind), kind.label());
                            }
                        });
                    ui.end_row();
                });
        }
    }
}
