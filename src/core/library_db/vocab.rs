use rusqlite::params;

use super::LibraryDb;

impl LibraryDb {
    /// Queries distinct indexed tag values from the library DB ordered by frequency.
    pub fn query_tag_vocab(
        &self,
        field_name: &str,
        prefix: &str,
        limit: usize,
    ) -> Result<Vec<String>, String> {
        let col = match field_name.trim().to_ascii_uppercase().as_str() {
            "ARTIST" => "artist",
            "ALBUM" => "album",
            "ALBUMARTIST" | "ALBUM_ARTIST" | "ALBUM ARTIST" => "album_artist",
            "GENRE" => "genre",
            "TITLE" => "title",
            "YEAR" | "DATE" => "year",
            _ => return Ok(Vec::new()),
        };
        let trimmed = prefix.trim();
        let sql = if trimmed.is_empty() {
            format!(
                "SELECT {col} FROM files WHERE {col} != ''
                 GROUP BY {col} COLLATE NOCASE
                 ORDER BY COUNT(*) DESC, {col} COLLATE NOCASE ASC
                 LIMIT ?1"
            )
        } else {
            format!(
                "SELECT {col} FROM files WHERE {col} != '' AND {col} LIKE ?1 ESCAPE '\\'
                 GROUP BY {col} COLLATE NOCASE
                 ORDER BY COUNT(*) DESC, {col} COLLATE NOCASE ASC
                 LIMIT ?2"
            )
        };
        let mut stmt = self
            .conn
            .prepare_cached(&sql)
            .map_err(|e| format!("Prepare tag vocab query failed: {e}"))?;
        let lim = limit.clamp(1, 200) as i64;
        let rows = if trimmed.is_empty() {
            stmt.query_map(params![lim], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Execute tag vocab query failed: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Read tag vocab row failed: {e}"))?
        } else {
            let escaped = trimmed
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let pat = format!("{escaped}%");
            stmt.query_map(params![pat, lim], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Execute filtered tag vocab query failed: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Read filtered tag vocab row failed: {e}"))?
        };
        Ok(rows)
    }
}

