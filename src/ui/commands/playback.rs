use crate::core::model::Track;
use crate::ui::{KrateApp, split_command_args};

impl KrateApp {
    pub fn launch_external_tool(&mut self, idx: usize) {
        let Some(tool) = self.settings.presets.external_tools.get(idx).cloned() else {
            return;
        };
        let targets: Vec<&Track> = if tool.for_all_selected {
            self.ws.selected_tracks_in_display_order()
        } else {
            self.ws
                .selected_tracks_in_display_order()
                .into_iter()
                .take(1)
                .collect()
        };
        if targets.is_empty() {
            self.status_message = "Select at least one track to run an external tool.".to_string();
            return;
        }
        let mut launched = 0usize;
        let mut last_err: Option<String> = None;
        for (i, tr) in targets.iter().enumerate() {
            let expanded = crate::core::pattern::format_track_template(
                tr,
                i + 1,
                targets.len(),
                &tool.args_template,
                false,
            );
            let args = split_command_args(&expanded);
            let mut cmd = std::process::Command::new(&tool.executable);
            if args.is_empty() {
                cmd.arg(&tr.path);
            } else {
                cmd.args(&args);
            }
            match cmd.spawn() {
                Ok(_) => launched += 1,
                Err(e) => {
                    tracing::warn!(tool = %tool.executable, track = %tr.path.display(), error = %e, "Failed launching external tool");
                    last_err = Some(e.to_string());
                }
            }
        }
        self.status_message = if launched > 0 {
            format!("Launched '{}' for {launched} track(s).", tool.name)
        } else if let Some(err) = last_err {
            format!("Failed to launch '{}': {err}", tool.executable)
        } else {
            format!("Failed to launch '{}'.", tool.executable)
        };
    }

    pub fn preview_selected_internally(&mut self) {
        let s = self.strings();
        let target = self
            .ws
            .visible_indices
            .iter()
            .map(|&i| &self.ws.tracks[i])
            .find(|t| self.ws.selected_ids.contains(&t.id))
            .cloned();

        if let Some(track) = target {
            let label = if track.current_tags.title.is_empty() {
                track.file_name.clone()
            } else if track.current_tags.artist.is_empty() {
                track.current_tags.title.clone()
            } else {
                format!("{} - {}", track.current_tags.artist, track.current_tags.title)
            };
            match self
                .player
                .play(&track.path, label.clone(), track.properties.duration_secs)
            {
                Ok(()) => {
                    self.player_scrub_secs = None;
                    self.status_message = format!("{} {label}", s.previewing_prefix);
                }
                Err(err) => {
                    tracing::warn!(path = %track.path.display(), error = %err, "Internal audio playback failed");
                    self.status_message = err;
                }
            }
        }
    }

    pub fn open_selected_in_player(&mut self) {
        let s = self.strings();
        let target = self
            .ws
            .visible_indices
            .iter()
            .map(|&i| &self.ws.tracks[i])
            .find(|t| self.ws.selected_ids.contains(&t.id));

        if let Some(track) = target {
            if let Err(e) = open::that(&track.path) {
                tracing::warn!(path = %track.path.display(), error = %e, "Failed to open track in external player");
                self.status_message = format!("{} {e}", s.open_player_err_prefix);
            } else {
                self.status_message = format!("{} {}", s.opened_player_prefix, track.file_name);
            }
        }
    }
}

