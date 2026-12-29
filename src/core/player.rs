use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct PlayerStatus {
    pub is_active: bool,
    pub is_paused: bool,
    pub position_secs: u64,
    pub position_secs_f64: f64,
    pub duration_secs: u64,
    pub label: String,
    pub supported_internal: bool,
}

#[cfg(feature = "internal-player")]
mod inner {
    use super::*;
    use std::fs::File;
    use std::io::BufReader;
    use std::time::Duration;

    use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

    pub struct AudioPreviewPlayer {
        sink_handle: Option<MixerDeviceSink>,
        player: Option<Player>,
        label: String,
        duration_secs: u64,
        volume: f32,
    }

    impl Default for AudioPreviewPlayer {
        fn default() -> Self {
            Self {
                sink_handle: None,
                player: None,
                label: String::new(),
                duration_secs: 0,
                volume: 0.8,
            }
        }
    }

    impl AudioPreviewPlayer {
        pub fn play(&mut self, path: &Path, label: String, duration_secs: u64) -> Result<(), String> {
            if self.sink_handle.is_none() {
                let handle = DeviceSinkBuilder::open_default_sink()
                    .map_err(|e| format!("Failed to open audio device: {e}"))?;
                self.sink_handle = Some(handle);
            }

            if let Some(prev) = self.player.take() {
                prev.stop();
            }

            let file = File::open(path).map_err(|e| format!("Failed to open audio file: {e}"))?;
            let decoder = Decoder::try_from(BufReader::with_capacity(256 * 1024, file))
                .map_err(|e| format!("Audio decode error: {e}"))?;

            let handle = self
                .sink_handle
                .as_ref()
                .ok_or_else(|| "Audio device unavailable.".to_string())?;
            let player = Player::connect_new(handle.mixer());
            player.set_volume(self.volume);
            player.append(decoder);
            player.play();

            self.player = Some(player);
            self.label = label;
            self.duration_secs = duration_secs;
            Ok(())
        }

        pub fn toggle_pause(&mut self) {
            if let Some(p) = &self.player {
                if p.is_paused() {
                    p.play();
                } else {
                    p.pause();
                }
            }
        }

        pub fn stop(&mut self) {
            if let Some(p) = self.player.take() {
                p.stop();
            }
            self.label.clear();
            self.duration_secs = 0;
        }

        pub fn set_volume(&mut self, volume: f32) {
            self.volume = volume.clamp(0.0, 1.0);
            if let Some(p) = &self.player {
                p.set_volume(self.volume);
            }
        }

        pub fn volume(&self) -> f32 {
            self.volume
        }

        pub fn seek_secs(&mut self, secs: u64) {
            self.seek_secs_f64(secs as f64);
        }

        pub fn seek_secs_f64(&mut self, secs: f64) {
            if let Some(p) = &self.player
                && let Err(e) = p.try_seek(Duration::from_secs_f64(secs.max(0.0)))
            {
                tracing::warn!(secs, error = ?e, "Audio preview seek failed");
            }
        }

        pub fn status(&mut self) -> PlayerStatus {
            if let Some(p) = &self.player {
                if p.empty() {
                    self.player = None;
                    self.label.clear();
                    self.duration_secs = 0;
                } else {
                    let pos = p.get_pos();
                    return PlayerStatus {
                        is_active: true,
                        is_paused: p.is_paused(),
                        position_secs: pos.as_secs(),
                        position_secs_f64: pos.as_secs_f64(),
                        duration_secs: self.duration_secs,
                        label: self.label.clone(),
                        supported_internal: true,
                    };
                }
            }
            PlayerStatus {
                is_active: false,
                is_paused: false,
                position_secs: 0,
                position_secs_f64: 0.0,
                duration_secs: 0,
                label: String::new(),
                supported_internal: true,
            }
        }
    }
}

#[cfg(not(feature = "internal-player"))]
mod inner {
    use super::*;

    #[derive(Default)]
    pub struct AudioPreviewPlayer {
        volume: f32,
    }

    impl AudioPreviewPlayer {
        pub fn play(&mut self, path: &Path, _label: String, _duration_secs: u64) -> Result<(), String> {
            open::that(path).map_err(|e| format!("Failed to launch system player: {e}"))
        }

        pub fn toggle_pause(&mut self) {}
        pub fn stop(&mut self) {}

        pub fn set_volume(&mut self, volume: f32) {
            self.volume = volume.clamp(0.0, 1.0);
        }

        pub fn volume(&self) -> f32 {
            self.volume
        }

        pub fn seek_secs(&mut self, _secs: u64) {}

        pub fn seek_secs_f64(&mut self, _secs: f64) {}

        pub fn status(&mut self) -> PlayerStatus {
            PlayerStatus::default()
        }
    }
}

pub use inner::AudioPreviewPlayer;

