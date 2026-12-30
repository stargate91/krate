use crate::core::discogs::DiscogsSearchMode;
use crate::core::online_match::apply_online_release_to_tracks;
use crate::core::online_types::OnlineProvider;
use crate::ui::dialogs::OnlineSearchStep;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

impl KrateApp {
    pub(in crate::ui) fn apply_selected_online_release(&mut self) {
        let s = self.strings();
        if let Some(detail) = self.dialogs.online.selected_detail.clone() {
            let slot_ids = self.dialogs.online.local_track_ids.clone();
            let target_ids: Vec<u64> = slot_ids.iter().flatten().copied().collect();
            let before = self.ws.capture_snapshots(&target_ids);
            let offset = self.dialogs.online.track_offset;
            let apply_cover =
                self.dialogs.online.apply_cover && self.dialogs.online.import_fields.cover;
            let fields = self.dialogs.online.import_fields.clone();
            let covers_opt = self.dialogs.online.covers.clone();
            let cover_only_mode = self.dialogs.online.cover_only_mode;
            let updated = apply_online_release_to_tracks(
                &mut self.ws.tracks,
                &self.ws.track_index_by_id,
                &slot_ids,
                &detail,
                &covers_opt,
                offset,
                &fields,
                apply_cover,
                cover_only_mode,
            );
            self.ws.push_tag_history(s.hist_online_tag, before, None);
            self.covers.invalidate_selection();
            self.editor.sync_needed = true;
            self.ws.view_dirty = true;
            self.ws.sort_needed = true;
            self.status_message =
                format!("Applied online metadata to {updated} track(s) (Ctrl+S to save).");
            self.maybe_auto_save();
        }
    }

    pub fn open_musicbrainz_dialog(&mut self) {
        self.dialogs.online.provider = self.dialogs.online.last_provider.clone();
        self.open_musicbrainz_dialog_mode(false);
    }

    pub fn open_online_cover_search(&mut self) {
        self.open_musicbrainz_dialog_mode(true);
    }

    pub fn open_tag_source(
        &mut self,
        provider: OnlineProvider,
        discogs_mode: Option<DiscogsSearchMode>,
    ) {
        self.dialogs.online.provider = provider.clone();
        self.dialogs.online.last_provider = provider;
        if let Some(m) = discogs_mode {
            self.dialogs.online.discogs_mode = m;
        }
        self.open_musicbrainz_dialog_mode(false);
    }

    fn open_musicbrainz_dialog_mode(&mut self, cover_only: bool) {
        let targets = self.ws.target_tracks_for_tool();
        let ids: Vec<Option<u64>> = targets.iter().map(|t| Some(t.id)).collect();
        let initial = targets.first().map(|first| {
            let artist_fallback = if first.current_tags.artist.trim().is_empty() {
                first.current_tags.album_artist.clone()
            } else {
                first.current_tags.artist.clone()
            };
            match &self.dialogs.online.provider {
                OnlineProvider::Discogs => match self.dialogs.online.discogs_mode {
                    DiscogsSearchMode::ArtistAlbum => {
                        (artist_fallback, first.current_tags.album.clone())
                    }
                    DiscogsSearchMode::ArtistTitle => (
                        first.current_tags.artist.clone(),
                        first.current_tags.title.clone(),
                    ),
                    DiscogsSearchMode::ArtistYear => {
                        (artist_fallback, first.current_tags.year.clone())
                    }
                    DiscogsSearchMode::ReleaseId => {
                        let existing_id = {
                            let id = first.current_tags.get_any("DISCOGS_RELEASE_ID");
                            if !id.trim().is_empty() {
                                id
                            } else {
                                first.current_tags.get_any("DISCOGS_URL")
                            }
                        };
                        (String::new(), existing_id)
                    }
                },
                OnlineProvider::MusicBrainz => {
                    let secondary = if !first.current_tags.album.trim().is_empty() {
                        first.current_tags.album.clone()
                    } else {
                        first.current_tags.get_any("BARCODE")
                    };
                    (artist_fallback, secondary)
                }
                OnlineProvider::Bandcamp => {
                    let secondary = if !first.current_tags.album.trim().is_empty() {
                        first.current_tags.album.clone()
                    } else {
                        first.current_tags.title.clone()
                    };
                    (artist_fallback, secondary)
                }
                _ => (artist_fallback, first.current_tags.album.clone()),
            }
        });
        if let Some((artist, album)) = initial {
            self.dialogs.online.artist_query = artist;
            self.dialogs.online.album_query = album;
        }
        self.dialogs.online.step = OnlineSearchStep::SearchBy;
        self.dialogs.online.selected_result_idx = None;
        self.dialogs.online.selected_match_pos = 0;
        self.dialogs.online.local_track_ids = ids;
        self.dialogs.online.track_offset = 0;
        self.dialogs.online.cover_preview_idx = 0;
        self.dialogs.online.cover_only_mode = cover_only;
        self.dialogs.online.cover_zoom_open = false;
        if cover_only {
            self.dialogs.online.fetch_cover = true;
            self.dialogs.online.apply_cover = true;
            self.dialogs.online.import_fields.cover = true;
        }
        self.dialogs.online.error = None;
        self.reload_web_sources_and_scripts();
        self.dialogs.active = ActiveDialog::MusicBrainz;
    }

    pub fn open_online_preview_url(&mut self, url: &str) {
        if let Err(e) = open::that(url) {
            tracing::warn!(url = %url, error = %e, "Failed opening preview URL");
            self.dialogs.online.error = Some(format!("Failed opening preview URL: {e}"));
        }
    }

    pub(in crate::ui) fn fetch_online_release(&mut self, rel_id: String, force_all_covers: bool) {
        self.dialogs.online.reset_for_release_fetch();
        self.worker.send(WorkerCommand::FetchOnlineRelease {
            provider: self.dialogs.online.provider.clone(),
            id: rel_id,
            fetch_cover: true,
            mb_cover_resolution: self.dialogs.online.cover_resolution,
            mb_fetch_all_covers: force_all_covers || self.dialogs.online.fetch_all_covers,
            discogs_multi_cover: force_all_covers,
            itunes_opts: self.dialogs.online.itunes_opts.clone(),
            bandcamp_opts: self.dialogs.online.bandcamp_opts.clone(),
            web_sources: self.definitions.web_sources.clone(),
            cache_db_path: self
                .settings
                .io
                .library_enabled
                .then(crate::core::platform::default_library_db_path),
        });
    }
}

