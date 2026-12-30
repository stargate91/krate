use rusqlite::params;
use serde::{Serialize, de::DeserializeOwned};

use crate::core::actions::ActionGroup;
use crate::core::settings::{
    AppSettings, ColumnDef, ExternalToolDef, FieldMappingRule, TagPanelFieldDef,
};

use super::{HistoryKind, LibraryDb, unix_now_secs};

/// Single source of truth for scalar/JSON-backed `AppSettings` keys stored in `app_config`.
macro_rules! for_each_scalar_setting {
    ($cb:ident $(, $extra:tt)*) => {
        $cb!(
            $($extra,)*
            theme,
            custom_genres,
            use_only_custom_genres,
            show_filter_bar,
            filter_auto_apply,
            tag_to_filename_pattern,
            filename_to_tag_pattern,
            f2f_from_pattern,
            f2f_to_pattern,
            t2t_target_field,
            t2t_pattern,
            text_to_tag_pattern,
            pad_track_in_pattern,
            prune_empty_dirs_on_move,
            move_companion_files_on_rename,
            filename_char_replacements,
            last_folder,
            reload_last_folder_on_startup,
            scan_subdirectories,
            auto_save_on_batch,
            auto_save_on_selection_change,
            show_tag_panel,
            natural_sorting,
            show_grid_lines,
            favorite_directory,
            list_chapters_as_files,
            library_enabled,
            library_include_dirs,
            editor_panel_width,
            show_only_dirty,
            cover_keep_aspect_ratio,
            tag_config,
            preserve_mtime,
            playlist_batch_pattern,
            locale,
            numbering_options,
            recent_folders,
            filter_history,
            filter_entries,
            pattern_history,
            favorite_patterns
        );
    };
}

fn load_kv_field<T: DeserializeOwned>(
    map: &std::collections::HashMap<String, String>,
    key: &str,
    target: &mut T,
) {
    if let Some(raw) = map.get(key) {
        match serde_json::from_str::<T>(raw) {
            Ok(v) => *target = v,
            Err(e) => {
                tracing::warn!(key, error = %e, "Failed deserializing app_config key; keeping default");
            }
        }
    }
}

fn save_kv_field<T: Serialize>(
    stmt: &mut rusqlite::Statement<'_>,
    key: &str,
    val: &T,
    now: i64,
) -> Result<(), String> {
    let json = serde_json::to_string(val)
        .map_err(|e| format!("Serialize app_config '{key}' failed: {e}"))?;
    stmt.execute(params![key, json, now])
        .map_err(|e| format!("Write app_config '{key}' failed: {e}"))?;
    Ok(())
}

impl LibraryDb {
    pub fn save_app_settings(&mut self, s: &AppSettings) -> Result<(), String> {
        let now = unix_now_secs();
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Begin app_settings save tx failed: {e}"))?;
        {
            let mut kv = tx
                .prepare_cached(
                    "INSERT INTO app_config (key, value_json, updated_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET
                         value_json = excluded.value_json,
                         updated_at = excluded.updated_at",
                )
                .map_err(|e| format!("Prepare app_config upsert failed: {e}"))?;

            macro_rules! save_fields {
                ($($field:ident),+) => {
                    $(save_kv_field(&mut kv, stringify!($field), &s.$field, now)?;)+
                };
            }
            for_each_scalar_setting!(save_fields);
        }

        // Normalized collections
        tx.execute("DELETE FROM action_groups", [])
            .map_err(|e| format!("Clear action_groups failed: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached("INSERT INTO action_groups (ord, name, payload_json) VALUES (?1, ?2, ?3)")
                .map_err(|e| format!("Prepare action_groups insert failed: {e}"))?;
            for (ord, grp) in s.action_groups.iter().enumerate() {
                let json = serde_json::to_string(grp)
                    .map_err(|e| format!("Serialize action_group failed: {e}"))?;
                stmt.execute(params![ord as i64, grp.name, json])
                    .map_err(|e| format!("Insert action_group failed: {e}"))?;
            }
        }

        tx.execute("DELETE FROM column_defs", [])
            .map_err(|e| format!("Clear column_defs failed: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached("INSERT INTO column_defs (ord, id, payload_json) VALUES (?1, ?2, ?3)")
                .map_err(|e| format!("Prepare column_defs insert failed: {e}"))?;
            for (ord, col) in s.column_defs.iter().enumerate() {
                let json = serde_json::to_string(col)
                    .map_err(|e| format!("Serialize column_def failed: {e}"))?;
                stmt.execute(params![ord as i64, col.id, json])
                    .map_err(|e| format!("Insert column_def failed: {e}"))?;
            }
        }

        tx.execute("DELETE FROM tag_panel_fields", [])
            .map_err(|e| format!("Clear tag_panel_fields failed: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached("INSERT INTO tag_panel_fields (ord, payload_json) VALUES (?1, ?2)")
                .map_err(|e| format!("Prepare tag_panel_fields insert failed: {e}"))?;
            for (ord, fld) in s.tag_panel_fields.iter().enumerate() {
                let json = serde_json::to_string(fld)
                    .map_err(|e| format!("Serialize tag_panel_field failed: {e}"))?;
                stmt.execute(params![ord as i64, json])
                    .map_err(|e| format!("Insert tag_panel_field failed: {e}"))?;
            }
        }

        tx.execute("DELETE FROM field_mappings", [])
            .map_err(|e| format!("Clear field_mappings failed: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached("INSERT INTO field_mappings (ord, payload_json) VALUES (?1, ?2)")
                .map_err(|e| format!("Prepare field_mappings insert failed: {e}"))?;
            for (ord, rule) in s.field_mappings.iter().enumerate() {
                let json = serde_json::to_string(rule)
                    .map_err(|e| format!("Serialize field_mapping failed: {e}"))?;
                stmt.execute(params![ord as i64, json])
                    .map_err(|e| format!("Insert field_mapping failed: {e}"))?;
            }
        }

        tx.execute("DELETE FROM external_tools", [])
            .map_err(|e| format!("Clear external_tools failed: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached("INSERT INTO external_tools (ord, payload_json) VALUES (?1, ?2)")
                .map_err(|e| format!("Prepare external_tools insert failed: {e}"))?;
            for (ord, tool) in s.external_tools.iter().enumerate() {
                let json = serde_json::to_string(tool)
                    .map_err(|e| format!("Serialize external_tool failed: {e}"))?;
                stmt.execute(params![ord as i64, json])
                    .map_err(|e| format!("Insert external_tool failed: {e}"))?;
            }
        }

        tx.commit()
            .map_err(|e| format!("Commit app_settings tx failed: {e}"))?;

        // Seed history_entries for existing lists so usage tracking stays populated.
        for f in s.recent_folders.iter().rev() {
            let _ = self.record_history_item(HistoryKind::RecentFolder, f, false);
        }
        for q in s.filter_history.iter().rev() {
            let _ = self.record_history_item(HistoryKind::FilterQuery, q, false);
        }
        for p in s.pattern_history.iter().rev() {
            let _ = self.record_history_item(HistoryKind::Pattern, p, false);
        }
        for fp in s.favorite_patterns.iter().rev() {
            let _ = self.record_history_item(HistoryKind::FavoritePattern, fp, true);
        }

        Ok(())
    }

    pub fn load_app_settings(&self) -> Result<Option<AppSettings>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value_json FROM app_config")
            .map_err(|e| format!("Prepare app_config load failed: {e}"))?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| format!("Query app_config failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read app_config row failed: {e}"))?;
        drop(stmt);

        if rows.is_empty() {
            return Ok(None);
        }

        let map: std::collections::HashMap<String, String> = rows.into_iter().collect();
        let mut s = AppSettings::default();

        macro_rules! load_fields {
            ($($field:ident),+) => {
                $(load_kv_field(&map, stringify!($field), &mut s.$field);)+
            };
        }
        for_each_scalar_setting!(load_fields);

        if let Some(groups) = self.load_ordered_json::<ActionGroup>("SELECT payload_json FROM action_groups ORDER BY ord ASC")?
            && !groups.is_empty()
        {
            s.action_groups = groups;
        }
        if let Some(cols) = self.load_ordered_json::<ColumnDef>("SELECT payload_json FROM column_defs ORDER BY ord ASC")?
            && !cols.is_empty()
        {
            s.column_defs = cols;
        }
        if let Some(fields) = self.load_ordered_json::<TagPanelFieldDef>("SELECT payload_json FROM tag_panel_fields ORDER BY ord ASC")?
            && !fields.is_empty()
        {
            s.tag_panel_fields = fields;
        }
        if let Some(mappings) = self.load_ordered_json::<FieldMappingRule>("SELECT payload_json FROM field_mappings ORDER BY ord ASC")? {
            s.field_mappings = mappings;
        }
        if let Some(tools) = self.load_ordered_json::<ExternalToolDef>("SELECT payload_json FROM external_tools ORDER BY ord ASC")? {
            s.external_tools = tools;
        }

        s.normalize();
        Ok(Some(s))
    }

    fn load_ordered_json<T: DeserializeOwned>(&self, sql: &str) -> Result<Option<Vec<T>>, String> {
        let mut stmt = self
            .conn
            .prepare(sql)
            .map_err(|e| format!("Prepare ordered JSON query failed: {e}"))?;
        let raw_list: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| format!("Execute ordered JSON query failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read ordered JSON row failed: {e}"))?;
        if raw_list.is_empty() {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(raw_list.len());
        for raw in raw_list {
            match serde_json::from_str::<T>(&raw) {
                Ok(v) => out.push(v),
                Err(e) => {
                    tracing::warn!(error = %e, "Skipping invalid serialized item in config table");
                }
            }
        }
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn granular_app_settings_isolates_corrupt_key_and_tracks_history() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("cfg.db");
        let mut db = LibraryDb::open(&db_path).unwrap();

        let mut s = AppSettings::default();
        s.playlist_batch_pattern = "p.m3u".to_string();
        s.recent_folders = vec!["C:/Music/A".to_string(), "C:/Music/B".to_string()];
        db.save_app_settings(&s).unwrap();

        // Corrupt just one unrelated key; all other settings must survive!
        db.conn
            .execute(
                "UPDATE app_config SET value_json = '{not valid' WHERE key = 'theme'",
                [],
            )
            .unwrap();

        let loaded = db.load_app_settings().unwrap().unwrap();
        assert_eq!(loaded.playlist_batch_pattern, "p.m3u");
        assert_eq!(loaded.theme, AppSettings::default().theme);

        db.record_history_item(HistoryKind::RecentFolder, "C:/Music/A", false)
            .unwrap();
        let items = db.list_history_items(HistoryKind::RecentFolder, 10).unwrap();
        assert_eq!(items[0].value, "C:/Music/A");
        assert!(items[0].use_count >= 2);
    }
}
