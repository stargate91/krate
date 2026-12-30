mod actions;
mod batch;
mod config;
mod context;
mod cover_io;
mod covers;
mod file_ops;
mod online;
mod open_dialogs;
mod playback;
mod tags;
mod workspace;

pub(in crate::ui) use cover_io::{pick_cover_image_dialog, save_cover_to_dialog};
