use rusqlite::params;
use serde::{Serialize, de::DeserializeOwned};

use crate::core::actions::ActionGroup;
use crate::core::settings::{
    AppSettings, ColumnDef, ExternalToolDef, FieldMappingRule, TagPanelFieldDef,
};

use super::{LibraryDb, unix_now_secs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryKind {
    RecentFolder,
    FilterQuery,
    Pattern,
    FavoritePattern,
}

impl HistoryKind {
    fn as_str(self) -> &'static str {
        match self {
            HistoryKind::RecentFolder => "recent_folder",
            HistoryKind::FilterQuery => "filter_query",
            HistoryKind::Pattern => "pattern",
            HistoryKind::FavoritePattern => "favorite_pattern",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HistoryItem {
    pub value: String,
    pub use_count: i64,
    pub last_used_at: i64,
    pub pinned: bool,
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
    pub fn record_history_item(
        &self,
        kind: HistoryKind,
        value: &str,
        pinned: bool,
    ) -> Result<(), String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let now = unix_now_secs();
        self.conn
            .execute(
                "INSERT INTO history_entries (kind, value, use_count, last_used_at, pinned)
                 VALUES (?1, ?2, 1, ?3, ?4)
                 ON CONFLICT(kind, value) DO UPDATE SET
                     use_count = history_entries.use_count + 1,
                     last_used_at = excluded.last_used_at,
                     pinned = MAX(history_entries.pinned, excluded.pinned)",
                params![kind.as_str(), trimmed, now, i64::from(pinned)],
            )
            .map_err(|e| format!("Failed recording history entry: {e}"))?;
        Ok(())
    }

    pub fn list_history_items(
        &self,
        kind: HistoryKind,
        limit: usize,
    ) -> Result<Vec<HistoryItem>, String> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT value, use_count, last_used_at, pinned
                 FROM history_entries
                 WHERE kind = ?1
                 ORDER BY pinned DESC, last_used_at DESC, use_count DESC
                 LIMIT ?2",
            )
            .map_err(|e| format!("Prepare history query failed: {e}"))?;
        let rows = stmt
            .query_map(params![kind.as_str(), limit.clamp(1, 500) as i64], |r| {
                Ok(HistoryItem {
                    value: r.get(0)?,
                    use_count: r.get(1)?,
                    last_used_at: r.get(2)?,
                    pinned: r.get::<_, i64>(3)? != 0,
                })
            })
            .map_err(|e| format!("Execute history query failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read history row failed: {e}"))?;
        Ok(rows)
    }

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

            save_kv_field(&mut kv, "theme", &s.theme, now)?;
            save_kv_field(&mut kv, "custom_genres", &s.custom_genres, now)?;
            save_kv_field(&mut kv, "use_only_custom_genres", &s.use_only_custom_genres, now)?;
            save_kv_field(&mut kv, "show_filter_bar", &s.show_filter_bar, now)?;
            save_kv_field(&mut kv, "filter_auto_apply", &s.filter_auto_apply, now)?;
            save_kv_field(&mut kv, "tag_to_filename_pattern", &s.tag_to_filename_pattern, now)?;
            save_kv_field(&mut kv, "filename_to_tag_pattern", &s.filename_to_tag_pattern, now)?;
            save_kv_field(&mut kv, "f2f_from_pattern", &s.f2f_from_pattern, now)?;
            save_kv_field(&mut kv, "f2f_to_pattern", &s.f2f_to_pattern, now)?;
            save_kv_field(&mut kv, "t2t_target_field", &s.t2t_target_field, now)?;
            save_kv_field(&mut kv, "t2t_pattern", &s.t2t_pattern, now)?;
            save_kv_field(&mut kv, "text_to_tag_pattern", &s.text_to_tag_pattern, now)?;
            save_kv_field(&mut kv, "pad_track_in_pattern", &s.pad_track_in_pattern, now)?;
            save_kv_field(&mut kv, "prune_empty_dirs_on_move", &s.prune_empty_dirs_on_move, now)?;
            save_kv_field(&mut kv, "move_companion_files_on_rename", &s.move_companion_files_on_rename, now)?;
            save_kv_field(&mut kv, "filename_char_replacements", &s.filename_char_replacements, now)?;
            save_kv_field(&mut kv, "last_folder", &s.last_folder, now)?;
            save_kv_field(&mut kv, "reload_last_folder_on_startup", &s.reload_last_folder_on_startup, now)?;
            save_kv_field(&mut kv, "scan_subdirectories", &s.scan_subdirectories, now)?;
            save_kv_field(&mut kv, "auto_save_on_batch", &s.auto_save_on_batch, now)?;
            save_kv_field(&mut kv, "auto_save_on_selection_change", &s.auto_save_on_selection_change, now)?;
            save_kv_field(&mut kv, "show_tag_panel", &s.show_tag_panel, now)?;
            save_kv_field(&mut kv, "natural_sorting", &s.natural_sorting, now)?;
            save_kv_field(&mut kv, "show_grid_lines", &s.show_grid_lines, now)?;
            save_kv_field(&mut kv, "favorite_directory", &s.favorite_directory, now)?;
            save_kv_field(&mut kv, "list_chapters_as_files", &s.list_chapters_as_files, now)?;
            save_kv_field(&mut kv, "library_enabled", &s.library_enabled, now)?;
            save_kv_field(&mut kv, "library_include_dirs", &s.library_include_dirs, now)?;
            save_kv_field(&mut kv, "editor_panel_width", &s.editor_panel_width, now)?;
            save_kv_field(&mut kv, "show_only_dirty", &s.show_only_dirty, now)?;
            save_kv_field(&mut kv, "tag_config", &s.tag_config, now)?;
            save_kv_field(&mut kv, "preserve_mtime", &s.preserve_mtime, now)?;
            save_kv_field(&mut kv, "discogs_token", &s.discogs_token, now)?;
            save_kv_field(&mut kv, "acoustid_api_key", &s.acoustid_api_key, now)?;
            save_kv_field(&mut kv, "discogs_fetch_all_covers", &s.discogs_fetch_all_covers, now)?;
            save_kv_field(&mut kv, "playlist_batch_pattern", &s.playlist_batch_pattern, now)?;
            save_kv_field(&mut kv, "locale", &s.locale, now)?;
            save_kv_field(&mut kv, "numbering_options", &s.numbering_options, now)?;
            save_kv_field(&mut kv, "recent_folders", &s.recent_folders, now)?;
            save_kv_field(&mut kv, "filter_history", &s.filter_history, now)?;
            save_kv_field(&mut kv, "pattern_history", &s.pattern_history, now)?;
            save_kv_field(&mut kv, "favorite_patterns", &s.favorite_patterns, now)?;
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

        load_kv_field(&map, "theme", &mut s.theme);
        load_kv_field(&map, "custom_genres", &mut s.custom_genres);
        load_kv_field(&map, "use_only_custom_genres", &mut s.use_only_custom_genres);
        load_kv_field(&map, "show_filter_bar", &mut s.show_filter_bar);
        load_kv_field(&map, "filter_auto_apply", &mut s.filter_auto_apply);
        load_kv_field(&map, "tag_to_filename_pattern", &mut s.tag_to_filename_pattern);
        load_kv_field(&map, "filename_to_tag_pattern", &mut s.filename_to_tag_pattern);
        load_kv_field(&map, "f2f_from_pattern", &mut s.f2f_from_pattern);
        load_kv_field(&map, "f2f_to_pattern", &mut s.f2f_to_pattern);
        load_kv_field(&map, "t2t_target_field", &mut s.t2t_target_field);
        load_kv_field(&map, "t2t_pattern", &mut s.t2t_pattern);
        load_kv_field(&map, "text_to_tag_pattern", &mut s.text_to_tag_pattern);
        load_kv_field(&map, "pad_track_in_pattern", &mut s.pad_track_in_pattern);
        load_kv_field(&map, "prune_empty_dirs_on_move", &mut s.prune_empty_dirs_on_move);
        load_kv_field(&map, "move_companion_files_on_rename", &mut s.move_companion_files_on_rename);
        load_kv_field(&map, "filename_char_replacements", &mut s.filename_char_replacements);
        load_kv_field(&map, "last_folder", &mut s.last_folder);
        load_kv_field(&map, "reload_last_folder_on_startup", &mut s.reload_last_folder_on_startup);
        load_kv_field(&map, "scan_subdirectories", &mut s.scan_subdirectories);
        load_kv_field(&map, "auto_save_on_batch", &mut s.auto_save_on_batch);
        load_kv_field(&map, "auto_save_on_selection_change", &mut s.auto_save_on_selection_change);
        load_kv_field(&map, "show_tag_panel", &mut s.show_tag_panel);
        load_kv_field(&map, "natural_sorting", &mut s.natural_sorting);
        load_kv_field(&map, "show_grid_lines", &mut s.show_grid_lines);
        load_kv_field(&map, "favorite_directory", &mut s.favorite_directory);
        load_kv_field(&map, "list_chapters_as_files", &mut s.list_chapters_as_files);
        load_kv_field(&map, "library_enabled", &mut s.library_enabled);
        load_kv_field(&map, "library_include_dirs", &mut s.library_include_dirs);
        load_kv_field(&map, "editor_panel_width", &mut s.editor_panel_width);
        load_kv_field(&map, "show_only_dirty", &mut s.show_only_dirty);
        load_kv_field(&map, "tag_config", &mut s.tag_config);
        load_kv_field(&map, "preserve_mtime", &mut s.preserve_mtime);
        load_kv_field(&map, "discogs_token", &mut s.discogs_token);
        load_kv_field(&map, "acoustid_api_key", &mut s.acoustid_api_key);
        load_kv_field(&map, "discogs_fetch_all_covers", &mut s.discogs_fetch_all_covers);
        load_kv_field(&map, "playlist_batch_pattern", &mut s.playlist_batch_pattern);
        load_kv_field(&map, "locale", &mut s.locale);
        load_kv_field(&map, "numbering_options", &mut s.numbering_options);
        load_kv_field(&map, "recent_folders", &mut s.recent_folders);
        load_kv_field(&map, "filter_history", &mut s.filter_history);
        load_kv_field(&map, "pattern_history", &mut s.pattern_history);
        load_kv_field(&map, "favorite_patterns", &mut s.favorite_patterns);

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

