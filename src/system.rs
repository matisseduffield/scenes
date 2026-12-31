//! What a scene needs from the PC. There's a real one and a pretend one.

use crate::{
    cues::Cue,
    glow::Glow,
    places::Windows,
    scene::{App, Clock},
};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// SteelSeries Sonar's own output for games and everything else. It ends up in the headset.
    Gaming,
    /// The one next to it, for calls.
    Chat,
    /// A headset itself, without Sonar in between.
    Headset,
    /// The sound of a monitor.
    Monitor,
    Mic,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Switched off in Windows. It's there to be seen, and never switched on from here.
    pub off: bool,
}

/// Where sound goes, and where calls go.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub main: String,
    pub calls: String,
}

/// How the screens are set up, in Windows' own words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub screens: usize,
    pub details: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// It isn't on this PC, or isn't plugged in.
    Missing,
    Failed(String),
}

pub type Done = Result<(), Trouble>;

/// What a file is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Save,
    Load,
    Picture,
}

pub trait System: Glow + Windows {
    /// The outputs that are plugged in, also those that are switched off in Windows.
    fn outputs(&mut self) -> Vec<Output>;
    fn sound(&mut self) -> Option<Sound>;
    /// All of it or nothing.
    fn set_sound(&mut self, to: &Sound) -> Done;
    fn volume(&mut self, output: &str) -> Option<u8>;
    fn set_volume(&mut self, output: &str, to: u8) -> Done;
    /// Whether nothing is heard from it, however loud it is.
    fn muted(&mut self, output: &str) -> bool;

    /// The microphones, the same way.
    fn mics(&mut self) -> Vec<Output>;
    fn mic(&mut self) -> Option<Sound>;
    fn set_mic(&mut self, to: &Sound) -> Done;

    /// How bright each screen is, for those that say so.
    fn brightness(&mut self) -> Vec<(String, u8)>;
    fn set_brightness(&mut self, screen: &str, to: u8) -> Done;

    fn layout(&mut self) -> Option<Layout>;
    /// How many screens are connected, whether they're on or not.
    fn connected(&mut self) -> usize;
    fn all_screens(&mut self) -> Done;
    fn main_only(&mut self) -> Done;
    fn set_layout(&mut self, to: &Layout) -> Done;

    fn running(&mut self, app: &App) -> bool;
    /// Whether it has a window someone can see. Many apps go on without one, in the tray or unseen.
    fn shows(&mut self, app: &App) -> bool;
    /// The file of the program that its window belongs to, once it has one. Of an app from the store that's not known before.
    fn file(&mut self, app: &App) -> Option<String>;
    fn open(&mut self, app: &App) -> Done;
    /// Asks it to close, the way its own cross does. It may take its time, or not do it at all.
    fn ask_to_close(&mut self, app: &App) -> Done;

    /// Every app that could be opened.
    fn apps(&mut self) -> Vec<App>;
    /// The games Steam has here. A scene can come and go with one.
    fn games(&mut self) -> Vec<App>;
    fn picture(&mut self, app: &App) -> Option<image::RgbaImage>;

    fn clock(&mut self) -> Clock;
    /// One of the app's own sounds, on whatever plays now. It never changes what that is.
    fn play(&mut self, cue: Cue, volume: u8);
    /// Lets someone say where to save a file, or which one to open.
    fn ask_file(&mut self, what: Ask) -> Option<PathBuf>;

    fn wait(&mut self, long: Duration);
}
