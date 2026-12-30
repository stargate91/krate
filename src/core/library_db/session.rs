use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use rusqlite::{OptionalExtension, params};

use crate::core::model::{CoverArt, TagData, Track};
use crate::core::sort::SortColumnSpec;

use super::covers::{hash_cover, insert_cover_with_thumb};
use super::{LibraryDb, normalize_path_key, unix_now_secs};

#[derive(Debug, Clone, Default)]
pub struct WorkspaceSessionRecord {
    pub paths: Vec<PathBuf>,
    pub filter_query: String,
    pub sort_stack: Vec<SortColumnSpec>,
    pub manual_order_mode: bool,
    pub selected_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct TagDraftRecord {
    pub path: PathBuf,
    pub mtime_ns: i64,
    pub file_size: u64,
    pub tags: TagData,
    pub covers: Option<Vec<CoverArt>>,
}

impl LibraryDb {
    pub fn save_workspace_session(&self, rec: &WorkspaceSessionRecord) -> Result<(), String> {
        let paths_json = serde_json::to_string(&rec.paths)
            .map_err(|e| format!("Serialize session paths failed: {e}"))?;
        let sort_json = serde_json::to_string(&rec.sort_stack)
            .map_err(|e| format!("Serialize session sort_stack failed: {e}"))?;
        let selected_json = serde_json::to_string(&rec.selected_paths)
            .map_err(|e| format!("Serialize session selected_paths failed: {e}"))?;
        let now = unix_now_secs();
        self.conn
            .execute(
                "INSERT INTO workspace_session (id, paths_json, filter_query, sort_stack_json, manual_order_mode, selected_paths_json, updated_at)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                     paths_json = excluded.paths_json,
                     filter_query = excluded.filter_query,
                     sort_stack_json = excluded.sort_stack_json,
                     manual_order_mode = excluded.manual_order_mode,
                     selected_paths_json = excluded.selected_paths_json,
                     updated_at = excluded.updated_at",
                params![
                    paths_json,
                    rec.filter_query,
                    sort_json,
                    i64::from(rec.manual_order_mode),
                    selected_json,
                    now
                ],
            )
            .map_err(|e| format!("Failed saving workspace session: {e}"))?;
        Ok(())
    }

    pub fn load_workspace_session(&self) -> Result<Option<WorkspaceSessionRecord>, String> {
        type Row = (String, String, String, i64, String);
        let row: Option<Row> = self
            .conn
            .query_row(
                "SELECT paths_json, filter_query, sort_stack_json, manual_order_mode, selected_paths_json
                 FROM workspace_session WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()
            .map_err(|e| format!("Failed reading workspace session: {e}"))?;

        let Some((paths_json, filter_query, sort_json, manual_int, selected_json)) = row else {
            return Ok(None);
        };
        let paths: Vec<PathBuf> = serde_json::from_str(&paths_json).unwrap_or_default();
        let mut sort_stack: Vec<SortColumnSpec> = serde_json::from_str(&sort_json).unwrap_or_default();
        if sort_stack.is_empty() {
            sort_stack.push(SortColumnSpec::default());
        }
        let selected_paths: Vec<PathBuf> = serde_json::from_str(&selected_json).unwrap_or_default();

        Ok(Some(WorkspaceSessionRecord {
            paths,
            filter_query,
            sort_stack,
            manual_order_mode: manual_int != 0,
            selected_paths,
        }))
    }

    pub fn upsert_tag_drafts_batch(
        &mut self,
        drafts: &[(&Track, Option<&[CoverArt]>)],
    ) -> Result<(), String> {
        let refs: Vec<(&PathBuf, &TagData, Option<&[CoverArt]>)> = drafts
            .iter()
            .map(|(tr, covs)| (&tr.path, &*tr.current_tags, *covs))
            .collect();
        self.upsert_tag_draft_entries_batch(&refs)
    }

    pub fn upsert_owned_tag_drafts_batch(
        &mut self,
        drafts: &[(PathBuf, TagData, Option<Vec<CoverArt>>)],
    ) -> Result<(), String> {
        let refs: Vec<(&PathBuf, &TagData, Option<&[CoverArt]>)> = drafts
            .iter()
            .map(|(p, t, covs)| (p, t, covs.as_deref()))
            .collect();
        self.upsert_tag_draft_entries_batch(&refs)
    }

    fn upsert_tag_draft_entries_batch(
        &mut self,
        drafts: &[(&PathBuf, &TagData, Option<&[CoverArt]>)],
    ) -> Result<(), String> {
        if drafts.is_empty() {
            return Ok(());
        }
        let now = unix_now_secs();
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Begin tag drafts tx failed: {e}"))?;
        {
            let mut cov_exists = tx
                .prepare_cached("SELECT 1 FROM covers WHERE hash = ?1")
                .map_err(|e| format!("Prepare draft cover check failed: {e}"))?;
            let mut cov_insert = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO covers (hash, pic_type, mime_type, description, data, thumb_w, thumb_h, thumb_rgba)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )
                .map_err(|e| format!("Prepare draft cover insert failed: {e}"))?;
            let mut draft_stmt = tx
                .prepare_cached(
                    "INSERT INTO tag_drafts (path, mtime_ns, file_size, draft_tags_json, draft_cover_hashes_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(path) DO UPDATE SET
                         mtime_ns = excluded.mtime_ns,
                         file_size = excluded.file_size,
                         draft_tags_json = excluded.draft_tags_json,
                         draft_cover_hashes_json = excluded.draft_cover_hashes_json,
                         updated_at = excluded.updated_at",
                )
                .map_err(|e| format!("Prepare tag draft upsert failed: {e}"))?;

            let mut seen_hashes = HashSet::new();
            for (path, tags, covers_opt) in drafts {
                let Ok((mtime_ns, file_size)) = Self::file_mtime_and_size(path) else {
                    continue;
                };
                let key = normalize_path_key(path);
                let tags_json = serde_json::to_string(tags)
                    .map_err(|e| format!("Serialize draft TagData failed: {e}"))?;
                let cover_hashes_json: Option<String> = if let Some(list) = covers_opt {
                    let mut hashes = Vec::with_capacity(list.len());
                    for art in *list {
                        let h = hash_cover(art);
                        if seen_hashes.insert(h.clone()) {
                            let exists: Option<i64> = cov_exists
                                .query_row(params![h], |r| r.get(0))
                                .optional()
                                .map_err(|e| format!("Check draft cover exists failed: {e}"))?;
                            if exists.is_none() {
                                insert_cover_with_thumb(&mut cov_insert, &h, art, None)?;
                            }
                        }
                        hashes.push(h);
                    }
                    Some(
                        serde_json::to_string(&hashes)
                            .map_err(|e| format!("Serialize draft cover hashes failed: {e}"))?,
                    )
                } else {
                    None
                };

                draft_stmt
                    .execute(params![
                        key,
                        mtime_ns,
                        file_size as i64,
                        tags_json,
                        cover_hashes_json,
                        now
                    ])
                    .map_err(|e| format!("Execute tag draft upsert failed: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Commit tag drafts tx failed: {e}"))
    }

    pub fn load_tag_draft_keys(&self) -> Result<HashSet<String>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM tag_drafts")
            .map_err(|e| format!("Prepare tag draft keys load failed: {e}"))?;
        let keys = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| format!("Iterate tag draft keys failed: {e}"))?
            .collect::<Result<HashSet<_>, _>>()
            .map_err(|e| format!("Read tag draft key failed: {e}"))?;
        Ok(keys)
    }

    pub fn load_tag_drafts_map(&self) -> Result<HashMap<String, TagDraftRecord>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT path, mtime_ns, file_size, draft_tags_json, draft_cover_hashes_json
                 FROM tag_drafts",
            )
            .map_err(|e| format!("Prepare tag drafts load failed: {e}"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(|e| format!("Iterate tag drafts failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read tag draft row failed: {e}"))?;
        drop(stmt);

        let mut out = HashMap::new();
        for (path_key, mtime_ns, file_size, tags_json, cover_hashes_opt) in rows {
            let Ok(tags) = serde_json::from_str::<TagData>(&tags_json) else {
                tracing::warn!(path = %path_key, "Skipping corrupt tag draft JSON");
                continue;
            };
            let covers = match cover_hashes_opt {
                Some(h_json) => {
                    let Ok(hashes) = serde_json::from_str::<Vec<String>>(&h_json) else {
                        continue;
                    };
                    let Some((list, _)) = self.load_covers_by_hashes(&hashes) else {
                        continue;
                    };
                    Some(list)
                }
                None => None,
            };
            out.insert(
                path_key.clone(),
                TagDraftRecord {
                    path: PathBuf::from(&path_key),
                    mtime_ns,
                    file_size: file_size.max(0) as u64,
                    tags,
                    covers,
                },
            );
        }
        Ok(out)
    }

    pub fn delete_tag_drafts_for_paths(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Begin tag drafts delete tx failed: {e}"))?;
        {
            let mut stmt = tx
                .prepare_cached("DELETE FROM tag_drafts WHERE path = ?1")
                .map_err(|e| format!("Prepare tag draft delete failed: {e}"))?;
            for p in paths {
                let key = normalize_path_key(p);
                stmt.execute(params![key])
                    .map_err(|e| format!("Delete tag draft failed: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Commit tag drafts delete tx failed: {e}"))
    }
}

