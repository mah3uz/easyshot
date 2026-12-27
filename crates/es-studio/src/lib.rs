mod clips;
mod frame_plan;
pub mod motion;
pub mod ops;
mod silence;
mod stretch;
mod time_map;
mod words;

pub use clips::{
    ClipEditError, append_clip, cut, delete_clip, move_clip, set_speed, split, trim_end, trim_start,
};
pub use frame_plan::{Planner, frame_size};
pub use silence::{Part, Silence, SoundLevels, plan_silence, review};
pub use stretch::{Frame, SoundSource, TimelineSound};
pub use time_map::{ClipSound, MappedClip, RangeError, SAMPLE_RATE, TimeMap};
pub use words::{CutPlan, Fillers, Shown, Spoken, fillers, plan_cut, shown, spoken};
