pub mod detect;
pub mod launcher;

pub use detect::merge_detected_ides;
pub use launcher::{open_in_ide, reveal_in_explorer};
