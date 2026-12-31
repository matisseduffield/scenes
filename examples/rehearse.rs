//! What every scene would do on this PC. Everything is asked of Windows for real, and nothing is ever changed: what would be, is only
//! said. `cargo run --example rehearse -- <folder with a copy of scenes.json>`
use image::RgbaImage;
use scenes::{
    cues::Cue,
    dim::Moment,
    glow::{Glow, Monitor},
    places::{Area, Desk, Open, Windows},
    scene::{App, Clock, Kept},
    switch,
    system::{Ask, Done, Layout, Output, Sound, System, Trouble},
    windows_system::{Pc, meant},
};
use std::{path::PathBuf, time::Duration};

struct Rehearsal {
    pc: Pc,
    closed: Vec<App>,
    waited: Duration,
}

impl Rehearsal {
    fn would(&self, what: String) -> Done {
        println!("    would {what}");
        Ok(())
    }

    fn name(&mut self, id: &str) -> String {
        let all = self.pc.outputs().into_iter().chain(self.pc.mics());
        all.into_iter().find(|o| o.id == id).map_or_else(|| "one that isn't there".into(), |o| format!("{} ({:?})", o.name, o.kind))
    }
}

impl Glow for Rehearsal {
    fn monitors(&mut self) -> Vec<Monitor> {
        self.pc.monitors()
    }
    fn present(&mut self) -> Vec<String> {
        self.pc.present()
    }
    fn moment(&mut self) -> Moment {
        self.pc.moment()
    }
}

impl Windows for Rehearsal {
    fn desks(&mut self) -> Vec<Desk> {
        self.pc.desks()
    }
    fn windows(&mut self) -> Vec<Open> {
        self.pc.windows()
    }
    fn put(&mut self, window: &Open, to: Area, big: bool) {
        let _ = self.would(format!("move a window of {} to {to:?}, maximised {big}", window.exe));
    }
}

impl System for Rehearsal {
    fn outputs(&mut self) -> Vec<Output> {
        self.pc.outputs()
    }
    fn sound(&mut self) -> Option<Sound> {
        self.pc.sound()
    }
    fn set_sound(&mut self, to: &Sound) -> Done {
        let (main, calls) = (self.name(&to.main), self.name(&to.calls));
        self.would(format!("play on {main}, calls on {calls}"))
    }
    fn volume(&mut self, output: &str) -> Option<u8> {
        self.pc.volume(output)
    }
    fn set_volume(&mut self, output: &str, to: u8) -> Done {
        let (name, now) = (self.name(output), self.pc.volume(output));
        self.would(format!("set the volume of {name} from {now:?} to {to}"))
    }
    fn muted(&mut self, output: &str) -> bool {
        self.pc.muted(output)
    }
    fn mics(&mut self) -> Vec<Output> {
        self.pc.mics()
    }
    fn mic(&mut self) -> Option<Sound> {
        self.pc.mic()
    }
    fn set_mic(&mut self, to: &Sound) -> Done {
        let name = self.name(&to.main);
        self.would(format!("listen with {name}"))
    }
    fn brightness(&mut self) -> Vec<(String, u8)> {
        self.pc.brightness()
    }
    fn set_brightness(&mut self, screen: &str, to: u8) -> Done {
        let name = self.pc.monitors().into_iter().find(|m| m.id == screen).map(|m| m.name);
        self.would(format!("set the brightness of {name:?} to {to}"))
    }
    fn layout(&mut self) -> Option<Layout> {
        self.pc.layout()
    }
    fn connected(&mut self) -> usize {
        self.pc.connected()
    }
    fn all_screens(&mut self) -> Done {
        self.would("turn all screens on".into())
    }
    fn main_only(&mut self) -> Done {
        self.would("leave only the main screen on".into())
    }
    fn set_layout(&mut self, to: &Layout) -> Done {
        self.would(format!("go back to {} screens", to.screens))
    }
    fn running(&mut self, app: &App) -> bool {
        !self.closed.contains(app) && self.pc.running(app)
    }
    fn shows(&mut self, app: &App) -> bool {
        !self.closed.contains(app) && self.pc.shows(app)
    }
    fn file(&mut self, app: &App) -> Option<String> {
        self.pc.file(app)
    }
    fn open(&mut self, app: &App) -> Done {
        match meant(self.pc.list(), app).map(|l| l.app.clone()) {
            Some(found) => self.would(format!("open {} (found as {}, {:?})", app.name, found.name, found.exe)),
            None => Err(Trouble::Missing),
        }
    }
    fn ask_to_close(&mut self, app: &App) -> Done {
        self.closed.push(app.clone());
        self.would(format!("ask {} to close, its window's file is {:?}", app.name, self.pc_file(app)))
    }
    fn games(&mut self) -> Vec<App> {
        self.pc.games()
    }
    fn apps(&mut self) -> Vec<App> {
        self.pc.apps()
    }
    fn picture(&mut self, _: &App) -> Option<RgbaImage> {
        None
    }
    fn clock(&mut self) -> Clock {
        self.pc.clock()
    }
    fn play(&mut self, _: Cue, _: u8) {}
    fn ask_file(&mut self, _: Ask) -> Option<PathBuf> {
        None
    }
    fn wait(&mut self, long: Duration) {
        self.waited += long;
    }
}

impl Rehearsal {
    /// Asked anew, as this one is only looked at.
    fn pc_file(&self, app: &App) -> Option<String> {
        Pc::new().file(app)
    }
}

fn main() {
    let folder = std::env::args().nth(1).expect("the folder with a copy of scenes.json");
    let kept = Kept::load(folder.as_ref());
    let mut it = Rehearsal { pc: Pc::new(), closed: Vec::new(), waited: Duration::ZERO };

    println!("Outputs");
    for o in it.outputs() {
        println!("  {} ({:?}){}", o.name, o.kind, if o.off { ", off" } else { "" });
    }
    println!("Screens: {} on, {} connected", it.layout().map_or(0, |l| l.screens), it.connected());
    for m in it.monitors() {
        println!("  {}: {:?}", m.name, m.answer);
    }

    // The front windows someone could move, and which app of the list each is taken for.
    let list: Vec<App> = it.apps();
    let mut files: Vec<String> = it.windows().into_iter().map(|w| w.exe).collect();
    files.sort();
    files.dedup();
    println!("{} apps in the list. Programs with a window:", list.len());
    for exe in files {
        let its: Vec<&str> = list.iter().filter(|app| app.exe == exe).map(|app| app.name.as_str()).collect();
        println!("  {exe}: {}", if its.is_empty() { "no app by that file".into() } else { its.join(", ") });
    }
    println!("Apps of the list that have a window, and the file it belongs to:");
    for app in &list {
        if it.pc.shows(app) {
            println!("  {} (listed as {:?}): {:?}", app.name, app.exe, it.pc.file(app));
        }
    }

    for scene in &kept.scenes {
        println!("{}", scene.name);
        (it.closed, it.waited) = (Vec::new(), Duration::ZERO);
        for app in scene.opens.iter().chain(&scene.closes) {
            let there = meant(it.pc.list(), app).is_some();
            println!("    {}: installed {there}, running {}, has a window {}", app.name, it.pc.running(app), it.pc.shows(app));
        }
        let out = switch::to_scene(&mut it, scene, &kept, true, &mut |_| Ok(()), &mut |step| println!("  {}", step.says()));
        match out {
            Ok(out) => println!("  left out: {:?}, still open: {:?}, would wait {:?}", out.skipped, out.still.iter().map(|a| &a.name).collect::<Vec<_>>(), it.waited),
            Err(why) => println!("  not done: {why}"),
        }
    }
}
