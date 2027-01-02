//! Everything about scenes that can be tested without a window.

/// What scenes look like. Apart from the rest, as that has to be fast and the rest small.
pub use pictures::{backdrop, scenery};

pub mod cues;
pub mod dim;
pub mod disk;
pub mod drawing;
pub mod ending;
pub mod glow;
pub mod icon;
pub mod icons;
pub mod keeper;
pub mod logos;
pub mod places;
/// Stands in for Windows, for tests and `--demo`. It touches nothing.
pub mod pretend;
pub mod scene;
pub mod signed_in;
pub mod steam;
pub mod switch;
pub mod system;
mod vdf;
pub mod watch;
/// The real sound, screens and apps. Nothing else in here changes anything on the PC.
pub mod windows_desk;
pub mod windows_system;

pub const NAME: &str = "Scenes";
