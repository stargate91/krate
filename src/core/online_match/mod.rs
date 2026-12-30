mod align;
mod apply;

pub use align::{
    align_slots_by_duration, align_slots_by_title, auto_align_by_duration, auto_align_by_title,
};
pub use apply::{apply_online_release_to_tracks, grouped_release_credits};

