use crate::core::actions::{BatchAction, CaseMode, CoverBatchAction, FieldTarget};
use crate::core::i18n::Strings;
use crate::core::model::FieldKey;
use crate::core::settings::{ColumnId, ThemeMode};

impl Strings {
    pub fn field_label(&self, key: FieldKey) -> &'static str {
        match key {
            FieldKey::Title => self.field_title,
            FieldKey::Artist => self.field_artist,
            FieldKey::Album => self.field_album,
            FieldKey::AlbumArtist => self.field_album_artist,
            FieldKey::Composer => self.field_composer,
            FieldKey::Year => self.field_year,
            FieldKey::Track => self.field_track,
            FieldKey::TrackTotal => self.field_track_total,
            FieldKey::Disc => self.field_disc,
            FieldKey::DiscTotal => self.field_disc_total,
            FieldKey::Genre => self.field_genre,
            FieldKey::Comment => self.field_comment,
        }
    }

    pub fn column_label(&self, col: ColumnId) -> &'static str {
        match col {
            ColumnId::Modified => self.column_modified,
            ColumnId::FileName => self.column_filename,
            ColumnId::Title => self.column_title,
            ColumnId::Artist => self.column_artist,
            ColumnId::Album => self.column_album,
            ColumnId::AlbumArtist => self.column_album_artist,
            ColumnId::Composer => self.column_composer,
            ColumnId::Year => self.column_year,
            ColumnId::Track => self.column_track,
            ColumnId::Genre => self.column_genre,
            ColumnId::Duration => self.column_duration,
            ColumnId::Bitrate => self.column_bitrate,
            ColumnId::Format => self.column_format,
            ColumnId::TagTypes => self.column_tag_types,
        }
    }

    pub fn theme_label(&self, mode: ThemeMode) -> &'static str {
        match mode {
            ThemeMode::Dark => self.theme_dark,
            ThemeMode::Light => self.theme_light,
            ThemeMode::System => self.theme_system,
        }
    }

    pub fn case_mode_label(&self, mode: CaseMode) -> &'static str {
        match mode {
            CaseMode::TitleCase => self.case_title,
            CaseMode::Upper => self.case_upper,
            CaseMode::Lower => self.case_lower,
            CaseMode::SentenceCase => self.case_sentence,
        }
    }

    pub fn field_target_label(&self, target: &FieldTarget) -> String {
        match target {
            FieldTarget::AllTextFields => format!("_TAG ({})", self.target_all_text_fields),
            FieldTarget::AllWithFilename => "_ALL (Tags + Filename)".to_string(),
            FieldTarget::Filename => "_FILENAME".to_string(),
            FieldTarget::Single(k) => self.field_label(*k).to_string(),
            FieldTarget::Custom(name) => name.clone(),
        }
    }

    pub fn describe_action(&self, action: &BatchAction) -> String {
        match action {
            BatchAction::ChangeCaseCustom {
                target,
                mode,
                word_delimiters,
                preserve_uppercase,
                ..
            } => {
                let suffix = if *preserve_uppercase { " [keep UPPER]" } else { "" };
                if word_delimiters.is_empty() {
                    format!(
                        "{} ({}): {}{suffix}",
                        self.action_case_prefix,
                        self.field_target_label(target),
                        self.case_mode_label(*mode)
                    )
                } else {
                    format!(
                        "{} ({}): {} [{word_delimiters}]{suffix}",
                        self.action_case_prefix,
                        self.field_target_label(target),
                        self.case_mode_label(*mode)
                    )
                }
            }
            BatchAction::TrimWhitespace {
                target,
                collapse_inner,
            } => {
                if *collapse_inner {
                    format!(
                        "{} ({})",
                        self.action_trim_collapse,
                        self.field_target_label(target)
                    )
                } else {
                    format!(
                        "{} ({})",
                        self.action_trim_edges,
                        self.field_target_label(target)
                    )
                }
            }
            BatchAction::RegexReplace {
                target,
                pattern,
                replacement,
                ..
            } => format!(
                "{} ({}): /{pattern}/ -> \"{replacement}\"",
                self.action_regex_prefix,
                self.field_target_label(target)
            ),
            BatchAction::FormatAnyField {
                field_name,
                template,
                ..
            } => format!("{} ({field_name}): {template}", self.action_format_prefix),
            BatchAction::SimpleReplace {
                target,
                find,
                replace,
                ..
            } => format!(
                "{} ({}): \"{find}\" -> \"{replace}\"",
                self.action_replace_prefix,
                self.field_target_label(target)
            ),
            BatchAction::GuessValues {
                source_template,
                target_pattern,
            } => format!(
                "{}: {source_template} -> {target_pattern}",
                self.action_guess_prefix
            ),
            BatchAction::ConvertCodepage { target, codepage } => format!(
                "Codepage ({}): {codepage}",
                self.field_target_label(target)
            ),
            BatchAction::ImportTextFile {
                target_field,
                file_pattern,
            } => format!("Import Text ({target_field}): {file_pattern}"),
            BatchAction::GeneratePlaylistStep { template_path, .. } => {
                format!("Playlist Step: {template_path}")
            }
            BatchAction::ExportStep { output_path_pattern, .. } => {
                format!("Export Step: {output_path_pattern}")
            }
            BatchAction::Cover(c) => describe_cover_action(c),
            BatchAction::SplitFieldBySeparator {
                field_name,
                separator,
            } => format!(
                "{} ({field_name}): \"{separator}\"",
                self.action_split_prefix
            ),
            BatchAction::MergeDuplicateFields {
                field_name,
                separator,
                ..
            } => format!(
                "{} ({field_name}): \"{separator}\"",
                self.action_merge_prefix
            ),
            BatchAction::RemoveDuplicateFields { field_name } => format!(
                "{} ({})",
                self.action_dedupe_prefix,
                field_name.as_deref().unwrap_or("*")
            ),
            BatchAction::RemoveFields { fields } => format!(
                "{}: {}",
                self.action_remove_fields_prefix,
                fields.join(", ")
            ),
            BatchAction::RemoveFieldsExcept { keep_fields } => format!(
                "{}: {}",
                self.action_keep_fields_prefix,
                keep_fields.join(", ")
            ),
        }
    }
}

fn describe_cover_action(c: &CoverBatchAction) -> String {
    match c {
        CoverBatchAction::ImportFromFile {
            pattern, pic_type, ..
        } => format!("Import Cover ({}): {pattern}", pic_type.label()),
        CoverBatchAction::ExportToFile { pattern, .. } => format!("Export Cover: {pattern}"),
        CoverBatchAction::AdjustCover {
            max_dim,
            target_format,
            max_size_kb,
            ..
        } => format!(
            "Adjust Cover ({}, max={:?}, kb={:?})",
            target_format.label(),
            max_dim,
            max_size_kb
        ),
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            ..
        } => format!(
            "Set Cover Props (type={}, desc={:?})",
            if *update_type { pic_type.label() } else { "keep" },
            description
        ),
    }
}

