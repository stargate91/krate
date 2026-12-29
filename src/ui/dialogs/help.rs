use eframe::egui;

use crate::ui::dialogs::{dialog_footer, dialog_scroll_box, dialog_shell};
use crate::ui::{ActiveDialog, KrateApp};

const SHORTCUT_GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "File & Folders",
        &[
            ("Ctrl+S", "Save modified tags"),
            ("Ctrl+Shift+S", "Force rewrite selected tags"),
            ("Ctrl+R", "Remove all tags from selected files"),
            ("Ctrl+T", "Read / reload tags from disk"),
            ("Ctrl+P", "Save playlist (all visible files)"),
            ("Ctrl+Shift+P", "Batch generate playlists per folder"),
            ("Ctrl+E", "Export metadata"),
            ("Ctrl+D", "Open / Change directory"),
            ("Ctrl+H", "Add directory"),
            ("Ctrl+M", "Open favorite directory"),
            ("Ctrl+O", "Options"),
            ("Alt+F4", "Exit"),
        ],
    ),
    (
        "Edit & Selection",
        &[
            ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
            ("Ctrl+X / Ctrl+C / Ctrl+V", "Cut / Copy / Paste tags (when track list focused)"),
            ("Ctrl+Shift+C / Ctrl+Shift+V", "Copy / Move selected files to folder"),
            ("Ctrl+A / Ctrl+U / Ctrl+Shift+A", "Select all / Clear selection / Invert selection"),
            ("Ctrl+F", "Focus Filter bar"),
            ("F2", "Inline edit active column cell"),
            ("Del", "Remove selected rows from list"),
            ("Ctrl+Del / Ctrl+Shift+Del", "Delete selected files from disk"),
            ("Alt+Up / Alt+Down", "Move selected tracks up / down"),
            ("Alt+PgUp / Alt+PgDn", "Move selected tracks to top / bottom"),
        ],
    ),
    (
        "View, Converters & Actions",
        &[
            ("F5", "Refresh / Rescan workspace"),
            ("F3", "Show / hide Filter bar"),
            ("Ctrl+Q", "Show / hide Tag Panel"),
            ("Alt+T", "Extended Tags dialog"),
            ("Ctrl+Alt+M", "Manage Embedded Covers"),
            ("Alt+1 .. Alt+5", "Tag->File, File->Tag, File->File, Text->Tag, Tag->Tag"),
            ("Ctrl+K", "Auto-Numbering Wizard"),
            ("Alt+6 / Alt+Shift+6", "Action Groups / Quick Action"),
            ("Ctrl+I", "Online Tag Sources (repeat last)"),
            ("Ctrl+Shift+T", "Preview selected track in built-in player"),
            ("Ctrl+1 .. Ctrl+0", "Launch configured external tools"),
        ],
    ),
];

pub fn show_help_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut close_clicked = false;

    dialog_shell(
        ctx,
        &mut close_clicked,
        "krate_help_dialog_v2",
        "Krate Help & Shortcuts",
        &mut open,
        [580.0, 440.0],
        [460.0, 320.0],
        |close_clicked, ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    *close_clicked = true;
                }
            });
        },
        |_, ui| {
            ui.horizontal(|ui| {
                ui.strong(format!("Krate v{}", env!("CARGO_PKG_VERSION")));
                ui.label(
                    egui::RichText::new("— Fast Cross-Platform Audio Tag Editor")
                        .color(ui.visuals().weak_text_color()),
                );
            });
            ui.add_space(4.0);

            dialog_scroll_box(ui, "help_shortcuts_scroll", |ui| {
                for &(group_name, rows) in SHORTCUT_GROUPS {
                    ui.add_space(4.0);
                    ui.strong(group_name);
                    egui::Grid::new(("help_group", group_name))
                        .striped(true)
                        .num_columns(2)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            for &(keys, desc) in rows {
                                ui.label(egui::RichText::new(keys).monospace().strong());
                                ui.label(desc);
                                ui.end_row();
                            }
                        });
                    ui.add_space(4.0);
                }
            });
        },
    );

    if close_clicked || !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

