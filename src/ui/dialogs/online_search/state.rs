use eframe::egui;

use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::itunes::ItunesSearchOptions;
use crate::core::library_db::OnlineDialogPrefs;
use crate::core::model::{CoverArt, Track};
use crate::core::online_match::{align_slots_by_duration, align_slots_by_title};
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineImportFields, OnlineProvider,
};
use crate::core::workspace::WorkspaceState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlineSearchStep {
    #[default]
    SearchBy,
    ResultsList,
    AdjustTags,
}

pub struct OnlineSearchDialogState {
    pub step: OnlineSearchStep,
    pub provider: OnlineProvider,
    pub artist_query: String,
    pub album_query: String,
    pub loading: bool,
    pub results: Vec<MbReleaseSummary>,
    pub selected_result_idx: Option<usize>,
    pub selected_detail: Option<MbReleaseDetail>,
    pub selected_match_pos: usize,
    pub covers: Vec<CoverArt>,
    pub cover_preview_idx: usize,
    pub cover_resolution: CoverResolution,
    pub fetch_all_covers: bool,
    pub cover_texture: Option<(String, egui::TextureHandle)>,
    pub cover_zoom_texture: Option<(String, egui::TextureHandle)>,
    pub fetch_cover: bool,
    pub apply_cover: bool,
    pub cover_only_mode: bool,
    pub cover_zoom_open: bool,
    pub discogs_mode: DiscogsSearchMode,
    pub itunes_opts: ItunesSearchOptions,
    pub bandcamp_opts: BandcampSearchOptions,
    pub last_provider: OnlineProvider,
    pub import_fields: OnlineImportFields,
    pub error: Option<String>,
    pub local_track_ids: Vec<Option<u64>>,
    pub track_offset: usize,
}

impl Default for OnlineSearchDialogState {
    fn default() -> Self {
        Self {
            step: OnlineSearchStep::SearchBy,
            provider: OnlineProvider::MusicBrainz,
            artist_query: String::new(),
            album_query: String::new(),
            loading: false,
            results: Vec::new(),
            selected_result_idx: None,
            selected_detail: None,
            selected_match_pos: 0,
            covers: Vec::new(),
            cover_preview_idx: 0,
            cover_resolution: CoverResolution::Original,
            fetch_all_covers: false,
            cover_texture: None,
            cover_zoom_texture: None,
            fetch_cover: true,
            apply_cover: true,
            cover_only_mode: false,
            cover_zoom_open: false,
            discogs_mode: DiscogsSearchMode::ArtistAlbum,
            itunes_opts: ItunesSearchOptions::default(),
            bandcamp_opts: BandcampSearchOptions::default(),
            last_provider: OnlineProvider::MusicBrainz,
            import_fields: OnlineImportFields::default(),
            error: None,
            local_track_ids: Vec::new(),
            track_offset: 0,
        }
    }
}

impl OnlineSearchDialogState {
    pub fn reset_for_new_search(&mut self) {
        self.last_provider = self.provider.clone();
        self.loading = true;
        self.error = None;
        self.results.clear();
        self.selected_result_idx = None;
        self.selected_detail = None;
        self.covers.clear();
        self.cover_preview_idx = 0;
        self.cover_texture = None;
        self.cover_zoom_texture = None;
        self.step = OnlineSearchStep::ResultsList;
    }

    pub fn reset_for_release_fetch(&mut self) {
        self.loading = true;
        self.error = None;
        self.track_offset = 0;
        self.selected_match_pos = 0;
        self.cover_preview_idx = 0;
        self.cover_texture = None;
        self.cover_zoom_texture = None;
    }

    /// Clamps `track_offset` and pads/trims trailing `None` gaps in `local_track_ids`
    /// to match `detail_tracks_len`. Returns the effective row count for the matcher grid.
    pub fn sync_matcher_slots(&mut self, detail_tracks_len: usize) -> usize {
        let max_offset = detail_tracks_len.saturating_sub(1);
        self.track_offset = self.track_offset.min(max_offset);

        while self.local_track_ids.len() > detail_tracks_len
            && self.local_track_ids.last() == Some(&None)
        {
            self.local_track_ids.pop();
        }
        if self.local_track_ids.len() < detail_tracks_len {
            self.local_track_ids.resize(detail_tracks_len, None);
        }

        let row_count = self
            .local_track_ids
            .len()
            .max(detail_tracks_len.saturating_sub(self.track_offset));
        if self.selected_match_pos >= row_count && row_count > 0 {
            self.selected_match_pos = row_count - 1;
        }
        row_count
    }

    pub fn move_selected_slot(&mut self, delta: isize) {
        let len = self.local_track_ids.len();
        let pos = self.selected_match_pos;
        if pos >= len {
            return;
        }
        let target = pos as isize + delta;
        if target >= 0 && (target as usize) < len {
            let target = target as usize;
            self.local_track_ids.swap(pos, target);
            self.selected_match_pos = target;
        }
    }

    pub fn insert_gap_at(&mut self, pos: usize, detail_tracks_len: usize) {
        if pos > self.local_track_ids.len() {
            return;
        }
        self.local_track_ids.insert(pos, None);
        if self.local_track_ids.len() > detail_tracks_len
            && self.local_track_ids.last() == Some(&None)
        {
            self.local_track_ids.pop();
        }
    }

    pub fn remove_gap_at(&mut self, pos: usize) {
        if pos < self.local_track_ids.len() && self.local_track_ids[pos].is_none() {
            self.local_track_ids.remove(pos);
        }
    }

    pub fn align_slots_by_duration(&mut self, ws: &WorkspaceState, detail: &MbReleaseDetail) {
        let local_refs: Vec<&Track> = self
            .local_track_ids
            .iter()
            .flatten()
            .filter_map(|id| ws.track_by_id(*id))
            .collect();
        let slice = detail
            .tracks
            .get(self.track_offset..)
            .unwrap_or(&detail.tracks);
        self.local_track_ids = align_slots_by_duration(&local_refs, slice);
    }

    pub fn align_slots_by_title(&mut self, ws: &WorkspaceState, detail: &MbReleaseDetail) {
        let local_refs: Vec<&Track> = self
            .local_track_ids
            .iter()
            .flatten()
            .filter_map(|id| ws.track_by_id(*id))
            .collect();
        let slice = detail
            .tracks
            .get(self.track_offset..)
            .unwrap_or(&detail.tracks);
        self.local_track_ids = align_slots_by_title(&local_refs, slice);
    }

    pub fn apply_prefs(&mut self, p: OnlineDialogPrefs) {
        let provider = if matches!(
            p.provider,
            OnlineProvider::Bandcamp | OnlineProvider::GnuDb
        ) {
            OnlineProvider::MusicBrainz
        } else {
            p.provider
        };
        self.provider = provider.clone();
        self.last_provider = provider;
        self.cover_resolution = if p.cover_max_v1 {
            p.cover_resolution
        } else {
            CoverResolution::Original
        };
        self.fetch_all_covers = p.fetch_all_covers;
        self.fetch_cover = p.fetch_cover;
        self.apply_cover = p.apply_cover;
        self.discogs_mode = p.discogs_mode;
        self.itunes_opts = p.itunes_opts;
        if !p.cover_max_v1 {
            self.itunes_opts.cover_size = 3000;
        }
        self.bandcamp_opts = p.bandcamp_opts;
        if !p.cover_max_v1 {
            self.bandcamp_opts.highest_quality_cover = true;
        }
        self.import_fields = p.import_fields;
    }

    pub fn to_prefs(&self) -> OnlineDialogPrefs {
        OnlineDialogPrefs {
            provider: self.last_provider.clone(),
            cover_resolution: self.cover_resolution,
            fetch_all_covers: self.fetch_all_covers,
            fetch_cover: self.fetch_cover,
            apply_cover: self.apply_cover,
            discogs_mode: self.discogs_mode,
            itunes_opts: self.itunes_opts.clone(),
            bandcamp_opts: self.bandcamp_opts.clone(),
            import_fields: self.import_fields.clone(),
            cover_max_v1: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_sync_move_and_gap_operations_preserve_track_ids() {
        let mut st = OnlineSearchDialogState {
            local_track_ids: vec![Some(10), Some(20)],
            ..Default::default()
        };

        assert_eq!(st.sync_matcher_slots(4), 4);
        assert_eq!(st.local_track_ids, vec![Some(10), Some(20), None, None]);

        st.selected_match_pos = 1;
        st.move_selected_slot(-1);
        assert_eq!(st.selected_match_pos, 0);
        assert_eq!(st.local_track_ids, vec![Some(20), Some(10), None, None]);

        st.insert_gap_at(1, 4);
        assert_eq!(st.local_track_ids, vec![Some(20), None, Some(10), None]);

        st.remove_gap_at(1);
        assert_eq!(st.local_track_ids, vec![Some(20), Some(10), None]);

        // Removing a non-gap slot is a no-op
        st.remove_gap_at(0);
        assert_eq!(st.local_track_ids, vec![Some(20), Some(10), None]);
    }
}

