use rusqlite::params;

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

impl LibraryDb {
    pub(crate) fn record_history_item_on(
        conn: &rusqlite::Connection,
        kind: HistoryKind,
        value: &str,
        pinned: bool,
    ) -> Result<(), String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let now = unix_now_secs();
        let mut stmt = conn
            .prepare_cached(
                "INSERT INTO history_entries (kind, value, use_count, last_used_at, pinned)
                 VALUES (?1, ?2, 1, ?3, ?4)
                 ON CONFLICT(kind, value) DO UPDATE SET
                     use_count = history_entries.use_count + 1,
                     last_used_at = excluded.last_used_at,
                     pinned = MAX(history_entries.pinned, excluded.pinned)",
            )
            .map_err(|e| format!("Failed preparing history entry insert: {e}"))?;
        stmt.execute(params![kind.as_str(), trimmed, now, i64::from(pinned)])
            .map_err(|e| format!("Failed recording history entry: {e}"))?;
        Ok(())
    }

    pub fn record_history_item(
        &self,
        kind: HistoryKind,
        value: &str,
        pinned: bool,
    ) -> Result<(), String> {
        Self::record_history_item_on(&self.conn, kind, value, pinned)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_records_use_count_and_recency() {
        let dir = tempfile::tempdir().unwrap();
        let db = LibraryDb::open(&dir.path().join("hist.db")).unwrap();

        db.record_history_item(HistoryKind::RecentFolder, "C:/Music/A", false)
            .unwrap();
        db.record_history_item(HistoryKind::RecentFolder, "C:/Music/A", false)
            .unwrap();
        db.record_history_item(HistoryKind::RecentFolder, "C:/Music/B", true)
            .unwrap();

        let items = db.list_history_items(HistoryKind::RecentFolder, 10).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].value, "C:/Music/B");
        assert!(items[0].pinned);
        assert_eq!(items[1].value, "C:/Music/A");
        assert_eq!(items[1].use_count, 2);
    }
}

