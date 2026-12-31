use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};

use crate::core::model::{CoverArt, TagData};

use super::covers::{hash_cover, insert_cover_with_thumb};
use super::{LibraryDb, unix_now_secs};

const MAX_UNDO_STEPS: i64 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoStepKind {
    Tags,
    Rename,
}

impl UndoStepKind {
    fn as_str(self) -> &'static str {
        match self {
            UndoStepKind::Tags => "tags",
            UndoStepKind::Rename => "rename",
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s {
            "tags" => Some(UndoStepKind::Tags),
            "rename" => Some(UndoStepKind::Rename),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct UndoTagItemRecord {
    pub path: PathBuf,
    pub before_tags: TagData,
    pub after_tags: TagData,
    pub before_covers: Option<Vec<CoverArt>>,
    pub after_covers: Option<Vec<CoverArt>>,
    pub after_mtime_ns: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct UndoRenameItemRecord {
    pub old_path: PathBuf,
    pub new_path: PathBuf,
}

#[derive(Debug, Clone)]
pub enum UndoRecordPayload {
    Tags(Vec<UndoTagItemRecord>),
    Rename(Vec<UndoRenameItemRecord>),
}

#[derive(Debug, Clone)]
pub struct LoadedUndoStep {
    pub step_id: i64,
    pub prev_cursor_id: i64,
    pub label: String,
    pub kind: UndoStepKind,
    pub tag_items: Vec<UndoTagItemRecord>,
    pub rename_items: Vec<UndoRenameItemRecord>,
}

fn store_cover_list(
    cov_stmt: &mut rusqlite::Statement<'_>,
    covers: Option<&[CoverArt]>,
) -> Result<Option<String>, String> {
    let Some(list) = covers else {
        return Ok(None);
    };
    let mut hashes = Vec::with_capacity(list.len());
    for art in list {
        let h = hash_cover(art);
        insert_cover_with_thumb(cov_stmt, &h, art, None)?;
        hashes.push(h);
    }
    let json = serde_json::to_string(&hashes)
        .map_err(|e| format!("Failed serializing undo cover hashes: {e}"))?;
    Ok(Some(json))
}

impl LibraryDb {
    pub fn push_undo_step(
        &mut self,
        label: &str,
        payload: UndoRecordPayload,
    ) -> Result<i64, String> {
        let is_empty = match &payload {
            UndoRecordPayload::Tags(items) => items.is_empty(),
            UndoRecordPayload::Rename(items) => items.is_empty(),
        };
        if is_empty {
            return Ok(0);
        }

        let now = unix_now_secs();
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Begin undo push transaction failed: {e}"))?;

        let cursor_id: i64 = tx
            .query_row(
                "SELECT cursor_step_id FROM undo_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Read undo cursor failed: {e}"))?
            .unwrap_or(0);

        // Clear any redo branch beyond current cursor.
        tx.execute("DELETE FROM undo_steps WHERE id > ?1", params![cursor_id])
            .map_err(|e| format!("Clear redo branch failed: {e}"))?;

        let kind = match &payload {
            UndoRecordPayload::Tags(_) => UndoStepKind::Tags,
            UndoRecordPayload::Rename(_) => UndoStepKind::Rename,
        };
        tx.execute(
            "INSERT INTO undo_steps (label, kind, created_at) VALUES (?1, ?2, ?3)",
            params![label, kind.as_str(), now],
        )
        .map_err(|e| format!("Insert undo step failed: {e}"))?;
        let step_id = tx.last_insert_rowid();

        {
            let mut cov_stmt = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO covers (hash, pic_type, mime_type, description, data, thumb_w, thumb_h, thumb_rgba)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )
                .map_err(|e| format!("Prepare undo cover insert failed: {e}"))?;
            let mut item_stmt = tx
                .prepare_cached(
                    "INSERT INTO undo_items (
                         step_id, ord, path, new_path,
                         before_tags_json, after_tags_json,
                         before_cover_hashes_json, after_cover_hashes_json,
                         after_mtime_ns
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| format!("Prepare undo item insert failed: {e}"))?;

            match &payload {
                UndoRecordPayload::Tags(items) => {
                    for (ord, item) in items.iter().enumerate() {
                        let before_json = serde_json::to_string(&item.before_tags)
                            .map_err(|e| format!("Serialize before_tags failed: {e}"))?;
                        let after_json = serde_json::to_string(&item.after_tags)
                            .map_err(|e| format!("Serialize after_tags failed: {e}"))?;
                        let before_cov_json =
                            store_cover_list(&mut cov_stmt, item.before_covers.as_deref())?;
                        let after_cov_json =
                            store_cover_list(&mut cov_stmt, item.after_covers.as_deref())?;
                        item_stmt
                            .execute(params![
                                step_id,
                                ord as i64,
                                item.path.to_string_lossy().as_ref(),
                                Option::<String>::None,
                                before_json,
                                after_json,
                                before_cov_json,
                                after_cov_json,
                                item.after_mtime_ns,
                            ])
                            .map_err(|e| format!("Insert undo tag item failed: {e}"))?;
                    }
                }
                UndoRecordPayload::Rename(items) => {
                    for (ord, item) in items.iter().enumerate() {
                        item_stmt
                            .execute(params![
                                step_id,
                                ord as i64,
                                item.old_path.to_string_lossy().as_ref(),
                                Some(item.new_path.to_string_lossy().as_ref()),
                                Option::<String>::None,
                                Option::<String>::None,
                                Option::<String>::None,
                                Option::<String>::None,
                                Option::<i64>::None,
                            ])
                            .map_err(|e| format!("Insert undo rename item failed: {e}"))?;
                    }
                }
            }
        }

        tx.execute(
            "INSERT INTO undo_state (id, cursor_step_id) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET cursor_step_id = excluded.cursor_step_id",
            params![step_id],
        )
        .map_err(|e| format!("Update undo cursor failed: {e}"))?;

        // Prune oldest steps beyond MAX_UNDO_STEPS.
        tx.execute(
            "DELETE FROM undo_steps
             WHERE id NOT IN (SELECT id FROM undo_steps ORDER BY id DESC LIMIT ?1)",
            params![MAX_UNDO_STEPS],
        )
        .map_err(|e| format!("Prune old undo steps failed: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Commit undo push transaction failed: {e}"))?;
        Ok(step_id)
    }

    pub fn undo_redo_labels(&self) -> Result<(Option<String>, Option<String>), String> {
        let cursor_id: i64 = self
            .conn
            .query_row(
                "SELECT cursor_step_id FROM undo_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Read undo cursor failed: {e}"))?
            .unwrap_or(0);

        let undo_label: Option<String> = if cursor_id > 0 {
            self.conn
                .query_row(
                    "SELECT label FROM undo_steps WHERE id <= ?1 ORDER BY id DESC LIMIT 1",
                    params![cursor_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("Read undo label failed: {e}"))?
        } else {
            None
        };

        let redo_label: Option<String> = self
            .conn
            .query_row(
                "SELECT label FROM undo_steps WHERE id > ?1 ORDER BY id ASC LIMIT 1",
                params![cursor_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Read redo label failed: {e}"))?
        ;

        Ok((undo_label, redo_label))
    }

    pub fn peek_undo_step(&self) -> Result<Option<LoadedUndoStep>, String> {
        let cursor_id: i64 = self
            .conn
            .query_row(
                "SELECT cursor_step_id FROM undo_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Read undo cursor failed: {e}"))?
            .unwrap_or(0);
        if cursor_id <= 0 {
            return Ok(None);
        }
        let step_row: Option<(i64, String, String)> = self
            .conn
            .query_row(
                "SELECT id, label, kind FROM undo_steps WHERE id <= ?1 ORDER BY id DESC LIMIT 1",
                params![cursor_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| format!("Query undo step failed: {e}"))?;
        let Some((step_id, label, kind_str)) = step_row else {
            return Ok(None);
        };
        let prev_cursor_id: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(id), 0) FROM undo_steps WHERE id < ?1",
                params![step_id],
                |r| r.get(0),
            )
            .map_err(|e| format!("Query previous undo cursor failed: {e}"))?;
        self.load_step_items(step_id, prev_cursor_id, label, &kind_str)
    }

    pub fn peek_redo_step(&self) -> Result<Option<LoadedUndoStep>, String> {
        let cursor_id: i64 = self
            .conn
            .query_row(
                "SELECT cursor_step_id FROM undo_state WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| format!("Read undo cursor failed: {e}"))?
            .unwrap_or(0);
        let step_row: Option<(i64, String, String)> = self
            .conn
            .query_row(
                "SELECT id, label, kind FROM undo_steps WHERE id > ?1 ORDER BY id ASC LIMIT 1",
                params![cursor_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| format!("Query redo step failed: {e}"))?;
        let Some((step_id, label, kind_str)) = step_row else {
            return Ok(None);
        };
        self.load_step_items(step_id, cursor_id, label, &kind_str)
    }

    fn load_step_items(
        &self,
        step_id: i64,
        prev_cursor_id: i64,
        label: String,
        kind_str: &str,
    ) -> Result<Option<LoadedUndoStep>, String> {
        let Some(kind) = UndoStepKind::from_str(kind_str) else {
            return Err(format!("Unknown undo step kind '{kind_str}'"));
        };
        type ItemRow = (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
        );
        let mut stmt = self
            .conn
            .prepare(
                "SELECT path, new_path, before_tags_json, after_tags_json,
                        before_cover_hashes_json, after_cover_hashes_json, after_mtime_ns
                 FROM undo_items
                 WHERE step_id = ?1
                 ORDER BY ord ASC",
            )
            .map_err(|e| format!("Prepare undo items query failed: {e}"))?;
        let rows: Vec<ItemRow> = stmt
            .query_map(params![step_id], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })
            .map_err(|e| format!("Execute undo items query failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read undo item row failed: {e}"))?;

        let mut tag_items = Vec::new();
        let mut rename_items = Vec::new();
        for (path_str, new_path_str, b_tags, a_tags, b_covs, a_covs, after_mtime_ns) in rows {
            match kind {
                UndoStepKind::Tags => {
                    let before_tags: TagData = match b_tags {
                        Some(ref raw) => serde_json::from_str(raw)
                            .map_err(|e| format!("Deserialize before_tags failed: {e}"))?,
                        None => continue,
                    };
                    let after_tags: TagData = match a_tags {
                        Some(ref raw) => serde_json::from_str(raw)
                            .map_err(|e| format!("Deserialize after_tags failed: {e}"))?,
                        None => continue,
                    };
                    let before_covers = match b_covs {
                        Some(ref raw) => {
                            let hashes: Vec<String> = serde_json::from_str(raw)
                                .map_err(|e| format!("Deserialize before_cover_hashes failed: {e}"))?;
                            self.load_covers_by_hashes(&hashes).map(|(c, _)| c)
                        }
                        None => None,
                    };
                    let after_covers = match a_covs {
                        Some(ref raw) => {
                            let hashes: Vec<String> = serde_json::from_str(raw)
                                .map_err(|e| format!("Deserialize after_cover_hashes failed: {e}"))?;
                            self.load_covers_by_hashes(&hashes).map(|(c, _)| c)
                        }
                        None => None,
                    };
                    tag_items.push(UndoTagItemRecord {
                        path: PathBuf::from(path_str),
                        before_tags,
                        after_tags,
                        before_covers,
                        after_covers,
                        after_mtime_ns,
                    });
                }
                UndoStepKind::Rename => {
                    if let Some(np) = new_path_str {
                        rename_items.push(UndoRenameItemRecord {
                            old_path: PathBuf::from(path_str),
                            new_path: PathBuf::from(np),
                        });
                    }
                }
            }
        }

        Ok(Some(LoadedUndoStep {
            step_id,
            prev_cursor_id,
            label,
            kind,
            tag_items,
            rename_items,
        }))
    }

    pub fn set_undo_cursor(&self, cursor_step_id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO undo_state (id, cursor_step_id) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET cursor_step_id = excluded.cursor_step_id",
                params![cursor_step_id],
            )
            .map_err(|e| format!("Set undo cursor failed: {e}"))?;
        Ok(())
    }

    pub fn update_undo_item_after_mtime(
        &self,
        step_id: i64,
        path: &Path,
        after_mtime_ns: Option<i64>,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE undo_items SET after_mtime_ns = ?3 WHERE step_id = ?1 AND path = ?2",
                params![step_id, path.to_string_lossy().as_ref(), after_mtime_ns],
            )
            .map_err(|e| format!("Update undo item mtime failed: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::CoverKind;

    #[test]
    fn persistent_undo_redo_tags_covers_and_renames_survive_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("undo.db");
        let cover = CoverArt::from_bytes_full(
            CoverKind::Front,
            "image/jpeg".to_string(),
            String::new(),
            vec![1, 2, 3, 4],
        );

        {
            let mut db = LibraryDb::open(&db_path).unwrap();
            let mut before = TagData::default();
            before.title = "Old".to_string();
            let mut after = TagData::default();
            after.title = "New".to_string();

            let s1 = db
                .push_undo_step(
                    "Title edit",
                    UndoRecordPayload::Tags(vec![UndoTagItemRecord {
                        path: PathBuf::from("C:/Music/a.mp3"),
                        before_tags: before,
                        after_tags: after,
                        before_covers: Some(vec![]),
                        after_covers: Some(vec![cover.clone()]),
                        after_mtime_ns: Some(12345),
                    }]),
                )
                .unwrap();
            assert!(s1 > 0);

            let s2 = db
                .push_undo_step(
                    "Rename",
                    UndoRecordPayload::Rename(vec![UndoRenameItemRecord {
                        old_path: PathBuf::from("C:/Music/a.mp3"),
                        new_path: PathBuf::from("C:/Music/b.mp3"),
                    }]),
                )
                .unwrap();
            assert!(s2 > s1);
            assert_eq!(
                db.undo_redo_labels().unwrap(),
                (Some("Rename".to_string()), None)
            );
        }

        // Reopen DB and verify undo -> redo -> branch overwrite.
        let mut db = LibraryDb::open(&db_path).unwrap();
        let step2 = db.peek_undo_step().unwrap().unwrap();
        assert_eq!(step2.kind, UndoStepKind::Rename);
        assert_eq!(step2.rename_items[0].new_path, PathBuf::from("C:/Music/b.mp3"));
        db.set_undo_cursor(step2.prev_cursor_id).unwrap();

        assert_eq!(
            db.undo_redo_labels().unwrap(),
            (Some("Title edit".to_string()), Some("Rename".to_string()))
        );

        let step1 = db.peek_undo_step().unwrap().unwrap();
        assert_eq!(step1.kind, UndoStepKind::Tags);
        assert_eq!(step1.tag_items[0].before_tags.title, "Old");
        assert_eq!(step1.tag_items[0].after_covers.as_ref().unwrap().len(), 1);
        assert_eq!(step1.prev_cursor_id, 0);
        db.set_undo_cursor(step1.prev_cursor_id).unwrap();
        assert!(db.peek_undo_step().unwrap().is_none());

        let redo1 = db.peek_redo_step().unwrap().unwrap();
        assert_eq!(redo1.label, "Title edit");
        db.set_undo_cursor(redo1.step_id).unwrap();

        // New push clears redo step 2.
        let mut b2 = TagData::default();
        b2.artist = "A".to_string();
        let mut a2 = TagData::default();
        a2.artist = "B".to_string();
        db.push_undo_step(
            "Artist edit",
            UndoRecordPayload::Tags(vec![UndoTagItemRecord {
                path: PathBuf::from("C:/Music/a.mp3"),
                before_tags: b2,
                after_tags: a2,
                before_covers: None,
                after_covers: None,
                after_mtime_ns: None,
            }]),
        )
        .unwrap();
        assert_eq!(
            db.undo_redo_labels().unwrap(),
            (Some("Artist edit".to_string()), None)
        );
    }
}

