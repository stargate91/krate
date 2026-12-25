use eframe::egui;

use crate::core::actions::{CoverBatchAction, CoverExportOverwrite};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::i18n::Strings;
use crate::core::model::CoverKind;

use super::action_editor::{PatternFieldCtx, render_pattern_input};

pub(super) fn render_cover_action_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    cov: &mut CoverBatchAction,
    mut pat_ctx: Option<PatternFieldCtx<'_>>,
) {
    match cov {
        CoverBatchAction::ImportFromFile {
            pattern,
            pic_type,
            delete_existing,
        } => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_file_pattern);
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_cov_imp_pat"),
                    pattern,
                    240.0,
                    &mut pat_ctx,
                );
            });
            ui.horizontal(|ui| {
                ui.label(s.editor_cover_kind);
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_imp_kind"))
                    .selected_text(pic_type.label())
                    .show_ui(ui, |ui| {
                        for kind in CoverKind::ALL {
                            ui.selectable_value(pic_type, kind, kind.label());
                        }
                    });
                ui.checkbox(delete_existing, "Delete existing cover art before importing");
            });
        }
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            filter_kind,
        } => {
            ui.horizontal(|ui| {
                ui.checkbox(update_type, s.editor_cover_kind);
                if *update_type {
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_prop_kind"))
                        .selected_text(pic_type.label())
                        .show_ui(ui, |ui| {
                            for kind in CoverKind::ALL {
                                ui.selectable_value(pic_type, kind, kind.label());
                            }
                        });
                }
                ui.label("Only source type:");
                let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_prop_fk"))
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(filter_kind, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(filter_kind, Some(kind), kind.label());
                        }
                    });
            });
            let mut has_desc = description.is_some();
            let mut desc_buf = description.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                if ui.checkbox(&mut has_desc, "Set description:").changed() {
                    *description = has_desc.then_some(desc_buf.clone());
                }
                if has_desc {
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_cov_prop_desc"),
                        &mut desc_buf,
                        250.0,
                        &mut pat_ctx,
                    );
                    *description = Some(desc_buf);
                }
            });
        }
        CoverBatchAction::ExportToFile {
            pattern,
            filter_kind,
            export_all,
            overwrite_mode,
            skip_duplicates,
        } => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_file_pattern);
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_cov_exp_pat"),
                    pattern,
                    240.0,
                    &mut pat_ctx,
                );
            });
            ui.horizontal(|ui| {
                ui.label("Filter cover type:");
                let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_exp_fk"))
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(filter_kind, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(filter_kind, Some(kind), kind.label());
                        }
                    });
                ui.checkbox(export_all, "Export all embedded covers");
            });
            ui.horizontal(|ui| {
                ui.label("If file exists:");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_exp_ow"))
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
                ui.checkbox(skip_duplicates, "Do not export duplicate covers");
            });
        }
        CoverBatchAction::AdjustCover {
            max_dim,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            let mut dim_val = max_dim.unwrap_or(0);
            let mut kb_val = max_size_kb.unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_max_dim);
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
                ui.label("Filter cover type:");
                let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_adj_fk"))
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(filter_kind, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(filter_kind, Some(kind), kind.label());
                        }
                    });
            });
        }
    }
}

