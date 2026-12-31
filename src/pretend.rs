//! A made-up PC. It changes only its own memory.

use crate::{
    cues::Cue,
    dim::Moment,
    glow::{Answer, Glow, Monitor},
    places::{Area, Desk, Open, Windows},
    scene::{App, Clock, Keys},
    system::{Ask, Done, Kind, Layout, Output, Sound, System, Trouble},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

/// A window that's on its way.
#[derive(Clone, Debug)]
pub struct Coming {
    pub app: String,
    pub after: Duration,
    pub stays: Option<Duration>,
    pub window: Open,
    /// Its app has been opened.
    pub going: bool,
}

#[derive(Clone, Debug)]
pub struct World {
    /// Lets the demo be heard. In tests nothing is.
    pub aloud: Option<fn(Cue, u8)>,
    pub outputs: Vec<Output>,
    /// The sound of the second screen, which is only there while that's on, and how often it's looked for until it is.
    pub far: Option<(String, usize)>,
    pub sound: Sound,
    pub volumes: Vec<(String, u8)>,
    pub muted: Vec<String>,
    pub on: usize,
    pub connected: usize,
    /// Changes whenever Windows restarts, and an old layout doesn't fit any more.
    pub start: u32,
    pub open: Vec<String>,
    /// Those of them that have no window, and those whose cross only does that.
    pub tray: Vec<String>,
    pub hides: Vec<String>,
    pub installed: Vec<String>,
    /// What Steam has.
    pub games: Vec<String>,
    /// The files of apps that only say so once they're running.
    pub files: Vec<(String, String)>,
    /// These don't close when they're asked to.
    pub stubborn: Vec<String>,
    /// Asked to close, and still busy with it for this long.
    pub closing: Vec<(String, Duration)>,
    pub refuse_sound: bool,
    pub mics: Vec<Output>,
    pub mic: Sound,
    pub bright: Vec<(String, u8)>,
    /// So many times a screen doesn't listen yet.
    pub deaf: usize,
    /// So many times the second screen doesn't say how bright it is, as it has only just come on.
    pub waking: usize,
    /// Those that are on and don't let their brightness be read, and those that aren't there at all.
    pub locked: Vec<String>,
    pub away: Vec<String>,
    /// How often a monitor was asked how bright it is.
    pub reads: usize,
    /// A monitor that knows only so many steps rounds what it's told.
    pub coarse: Option<u8>,
    /// How long a monitor takes to do as it's told. This is waited for in tests too.
    pub slow: Duration,
    pub desks: Vec<Desk>,
    pub windows: Vec<Open>,
    /// Windows that come so long after their app was opened, and go again after a while if they're only there while it starts.
    pub coming: Vec<Coming>,
    /// Windows that go back to where they were so many times, and those that are never smaller than this.
    pub restless: Vec<(isize, usize)>,
    pub least: Vec<(isize, i32, i32)>,
    pub second: u32,
    pub clock: Clock,
    /// Keys that another program has.
    pub taken: Vec<Keys>,
    /// What's picked when a file is asked for.
    pub file: Option<PathBuf>,
    /// For the demo, where a picture can really be picked.
    pub picks: Option<fn(Ask) -> Option<PathBuf>>,
    /// Everything that was changed, in order.
    pub log: Vec<String>,
    pub waited: Duration,
    /// How slowly things go for someone who's watching. Tests don't wait.
    pub pace: Duration,
}

impl Default for World {
    fn default() -> Self {
        let output = |id: &str, name: &str, kind| Output { id: id.into(), name: name.into(), kind, off: false };
        let names = [
            "Audacity", "Blender", "Chrome", "Claude", "Discord", "Epic Games", "Firefox", "GOG", "iTunes", "Minecraft", "Netflix", "OBS Studio", "Signal", "Slack", "Spotify", "Steam", "Telegram", "Twitch", "WhatsApp", "Xbox",
            "Zoom",
        ];
        Self {
            aloud: None,
            outputs: vec![
                output("ear", "Studio Headset", Kind::Headset),
                output("game", "Sonar - Gaming", Kind::Gaming),
                output("screen", "Studio Display", Kind::Monitor),
                output("chat", "Sonar - Chat", Kind::Chat),
                output("mic", "Desk Mic", Kind::Other),
            ],
            far: None,
            sound: Sound { main: "ear".into(), calls: "ear".into() },
            volumes: vec![("ear".into(), 66), ("game".into(), 55), ("screen".into(), 30)],
            muted: Vec::new(),
            on: 2,
            connected: 2,
            start: 1,
            open: vec!["Chrome".into()],
            tray: Vec::new(),
            hides: Vec::new(),
            files: Vec::new(),
            installed: names.map(str::to_owned).to_vec(),
            games: ["Moss and Stone", "Paper Rally", "Star Drift"].map(str::to_owned).to_vec(),
            stubborn: Vec::new(),
            closing: Vec::new(),
            refuse_sound: false,
            mics: vec![output("yeti", "Desk Mic", Kind::Mic), output("boom", "Studio Headset", Kind::Mic), Output { off: true, ..output("cam", "Webcam", Kind::Mic) }],
            mic: Sound { main: "yeti".into(), calls: "yeti".into() },
            bright: vec![("one".into(), 80), ("two".into(), 70)],
            deaf: 0,
            waking: 0,
            locked: Vec::new(),
            away: Vec::new(),
            reads: 0,
            coarse: None,
            slow: Duration::ZERO,
            desks: vec![
                Desk { id: "one".into(), whole: Area::new(0, 0, 2560, 1440), work: Area::new(0, 0, 2560, 1380), main: true },
                Desk { id: "two".into(), whole: Area::new(2560, 180, 1920, 1080), work: Area::new(2560, 180, 1920, 1080), main: false },
            ],
            windows: Vec::new(),
            coming: Vec::new(),
            restless: Vec::new(),
            least: Vec::new(),
            second: 0,
            clock: Clock::new(2026, 1, 5, 12 * 60),
            taken: vec![Keys { with: Keys::CTRL | Keys::ALT, key: b'T' }],
            file: None,
            picks: None,
            log: Vec::new(),
            waited: Duration::ZERO,
            pace: Duration::ZERO,
        }
    }
}

impl World {
    /// Whether this monitor is here and on.
    fn lit(&self, id: &str) -> bool {
        self.away.iter().all(|a| a != id) && (self.on > 1 || self.desks.iter().all(|d| d.main || d.id != id))
    }
}

#[derive(Clone, Default)]
pub struct Pretend(pub Arc<Mutex<World>>);

impl Pretend {
    pub fn new(world: World) -> Self {
        Self(Arc::new(Mutex::new(world)))
    }

    /// For `--demo`: slow enough to see.
    pub fn for_show() -> Self {
        // With --stubborn, Discord doesn't close, to see what's said then.
        let stubborn = if std::env::args().any(|arg| arg == "--stubborn") { vec!["Discord".into()] } else { Vec::new() };
        let window = |window, exe: &str, area, desk: &str| Open { window, exe: exe.into(), area, desk: Some(desk.into()), big: false, small: false, sizes: true, fixed: None };
        let windows = vec![
            window(1, "chrome.exe", Area::new(0, 0, 1500, 1380), "one"),
            window(2, "spotify.exe", Area::new(1520, 60, 980, 640), "one"),
            window(3, "steam.exe", Area::new(1520, 740, 980, 600), "one"),
            window(4, "discord.exe", Area::new(2640, 260, 1200, 860), "two"),
        ];
        let mut world = World { pace: Duration::from_millis(550), stubborn, windows, ..Default::default() };
        // With --one there's a single monitor, and with --missing the second one was here before.
        let said = |word: &str| std::env::args().any(|arg| arg == word);
        if said("--one") || said("--missing") {
            (world.on, world.connected, world.away) = (1, 1, vec!["two".into()]);
            world.windows.retain(|w| w.desk.as_deref() == Some("one"));
        }
        Self::new(world)
    }

    pub fn world(&self) -> World {
        self.0.lock().unwrap().clone()
    }

    pub fn change(&self, how: impl FnOnce(&mut World)) {
        how(&mut self.0.lock().unwrap());
    }

    /// The outputs without the one of a screen that's off.
    fn heard(&self) -> Vec<Output> {
        let World { outputs, far, on, .. } = self.world();
        outputs.into_iter().filter(|o| far.as_ref().is_none_or(|(id, looks)| o.id != *id || on > 1 && *looks == 0)).collect()
    }

    fn slowly(&self) {
        let pace = self.0.lock().unwrap().pace;
        if !pace.is_zero() {
            std::thread::sleep(pace);
        }
    }

    fn exe(name: &str) -> String {
        match name {
            "OBS Studio" => "obs64.exe".into(),
            "Epic Games" => "epicgameslauncher.exe".into(),
            _ => format!("{}.exe", name.to_lowercase()),
        }
    }
}

impl Glow for Pretend {
    fn monitors(&mut self) -> Vec<Monitor> {
        let world = self.world();
        self.change(|w| (w.reads, w.waking) = (w.reads + 1, w.waking.saturating_sub(1)));
        let name = |id: &str| if id == "one" { "Studio Display" } else { "Side Display" }.to_owned();
        let answer = |id: &String, now: u8| if world.locked.contains(id) || world.waking > 0 && id == "two" { Answer::Silent } else { Answer::Ready(now) };
        world.bright.iter().filter(|(id, _)| world.lit(id)).map(|(id, now)| Monitor { id: id.clone(), name: name(id), answer: answer(id, *now) }).collect()
    }

    fn present(&mut self) -> Vec<String> {
        let world = self.world();
        world.bright.iter().map(|(id, _)| id.clone()).filter(|id| world.lit(id)).collect()
    }

    fn moment(&mut self) -> Moment {
        let world = self.world();
        Moment { day: world.clock.day, second: u32::from(world.clock.minute) * 60 + world.second }
    }
}

impl Windows for Pretend {
    fn desks(&mut self) -> Vec<Desk> {
        let world = self.world();
        world.desks.iter().filter(|d| world.lit(&d.id)).cloned().collect()
    }

    fn windows(&mut self) -> Vec<Open> {
        self.world().windows
    }

    fn put(&mut self, open: &Open, to: Area, big: bool) {
        let desks = self.desks();
        let mut world = self.0.lock().unwrap();
        world.log.push(format!("put {} {},{} {}x{}{}", open.exe, to.left, to.top, to.wide(), to.high(), if big { " big" } else { "" }));
        if let Some((_, left)) = world.restless.iter_mut().find(|(window, left)| *window == open.window && *left > 0) {
            *left -= 1;
            return;
        }
        let (wide, high) = world.least.iter().find(|(window, ..)| *window == open.window).map_or((0, 0), |(_, w, h)| (*w, *h));
        if let Some(window) = world.windows.iter_mut().find(|w| w.window == open.window && w.fixed.is_none()) {
            window.area = Area::new(to.left, to.top, to.wide().max(wide), to.high().max(high));
            window.big = big;
            let middle = ((to.left + to.right) / 2, (to.top + to.bottom) / 2);
            window.desk = desks.iter().find(|d| (d.whole.left..d.whole.right).contains(&middle.0) && (d.whole.top..d.whole.bottom).contains(&middle.1)).map(|d| d.id.clone());
        }
    }
}

impl System for Pretend {
    fn outputs(&mut self) -> Vec<Output> {
        let there = self.heard();
        self.change(|w| if let Some((_, looks)) = w.far.as_mut().filter(|_| w.on > 1) { *looks = looks.saturating_sub(1) });
        there
    }

    fn sound(&mut self) -> Option<Sound> {
        Some(self.world().sound)
    }

    fn set_sound(&mut self, to: &Sound) -> Done {
        self.slowly();
        let there = self.heard();
        let mut world = self.0.lock().unwrap();
        if world.refuse_sound {
            return Err(Trouble::Failed("refused".into()));
        }
        if !there.iter().any(|o| o.id == to.main && !o.off) {
            return Err(Trouble::Missing);
        }
        world.sound = to.clone();
        world.log.push(format!("sound {}", to.main));
        Ok(())
    }

    fn volume(&mut self, output: &str) -> Option<u8> {
        self.heard().iter().find(|o| o.id == output)?;
        self.world().volumes.iter().find(|(id, _)| id == output).map(|(_, v)| *v)
    }

    fn set_volume(&mut self, output: &str, to: u8) -> Done {
        self.heard().iter().find(|o| o.id == output).ok_or(Trouble::Missing)?;
        let mut world = self.0.lock().unwrap();
        let Some((_, volume)) = world.volumes.iter_mut().find(|(id, _)| id == output) else { return Err(Trouble::Missing) };
        *volume = to;
        world.log.push(format!("volume {output} {to}"));
        Ok(())
    }

    fn muted(&mut self, output: &str) -> bool {
        self.world().muted.iter().any(|id| id == output)
    }

    fn mics(&mut self) -> Vec<Output> {
        self.world().mics
    }

    fn mic(&mut self) -> Option<Sound> {
        Some(self.world().mic)
    }

    fn set_mic(&mut self, to: &Sound) -> Done {
        let mut world = self.0.lock().unwrap();
        if !world.mics.iter().any(|m| m.id == to.main && !m.off) {
            return Err(Trouble::Missing);
        }
        world.mic = to.clone();
        world.log.push(format!("mic {}", to.main));
        Ok(())
    }

    fn brightness(&mut self) -> Vec<(String, u8)> {
        let mut world = self.0.lock().unwrap();
        world.reads += 1;
        world.bright.iter().filter(|(id, _)| world.lit(id) && !world.locked.contains(id)).cloned().collect()
    }

    fn set_brightness(&mut self, screen: &str, to: u8) -> Done {
        let slow = self.world().slow;
        std::thread::sleep(slow);
        let mut world = self.0.lock().unwrap();
        if !world.lit(screen) || world.locked.iter().any(|id| id == screen) {
            return Err(Trouble::Missing);
        }
        let to = world.coarse.map_or(to, |steps| (u16::from(to) * u16::from(steps) / 100 * 100 / u16::from(steps)) as u8);
        if world.deaf > 0 {
            world.deaf -= 1;
            return Err(Trouble::Failed("not yet".into()));
        }
        let Some((_, bright)) = world.bright.iter_mut().find(|(id, _)| id == screen) else { return Err(Trouble::Missing) };
        *bright = to;
        world.log.push(format!("bright {screen} {to}"));
        Ok(())
    }

    fn clock(&mut self) -> Clock {
        self.world().clock
    }

    fn play(&mut self, cue: Cue, volume: u8) {
        let aloud = {
            let mut world = self.0.lock().unwrap();
            world.log.push(format!("play {cue:?} {volume}"));
            world.aloud
        };
        if let Some(aloud) = aloud {
            aloud(cue, volume);
        }
    }

    fn ask_file(&mut self, what: Ask) -> Option<PathBuf> {
        let world = self.world();
        world.picks.filter(|_| what == Ask::Picture).map_or(world.file, |pick| pick(what))
    }

    fn layout(&mut self) -> Option<Layout> {
        let world = self.world();
        Some(Layout { screens: world.on, details: format!("{} since {}", world.on, world.start) })
    }

    fn connected(&mut self) -> usize {
        self.world().connected
    }

    fn all_screens(&mut self) -> Done {
        self.slowly();
        let mut world = self.0.lock().unwrap();
        world.on = world.connected;
        let on = world.on;
        world.log.push(format!("screens {on}"));
        Ok(())
    }

    fn main_only(&mut self) -> Done {
        self.slowly();
        let mut world = self.0.lock().unwrap();
        world.on = 1;
        world.log.push("screens 1".into());
        // Windows takes another one if that goes.
        if world.far.as_ref().is_some_and(|(id, _)| *id == world.sound.main) {
            world.sound = Sound { main: "ear".into(), calls: "ear".into() };
        }
        Ok(())
    }

    fn set_layout(&mut self, to: &Layout) -> Done {
        let fits = to.details.ends_with(&format!("since {}", self.world().start));
        if !fits {
            return Err(Trouble::Failed("other numbers".into()));
        }
        self.slowly();
        let mut world = self.0.lock().unwrap();
        world.on = to.screens;
        world.log.push(format!("layout {}", to.screens));
        Ok(())
    }

    fn running(&mut self, app: &App) -> bool {
        self.world().open.contains(&app.name)
    }

    fn shows(&mut self, app: &App) -> bool {
        self.running(app) && !self.world().tray.contains(&app.name)
    }

    fn file(&mut self, app: &App) -> Option<String> {
        let world = self.world();
        let its = world.files.into_iter().find(|(name, _)| *name == app.name)?.1;
        world.windows.iter().any(|w| w.exe == its).then_some(its)
    }

    fn open(&mut self, app: &App) -> Done {
        self.slowly();
        let mut world = self.0.lock().unwrap();
        if !world.installed.contains(&app.name) {
            return Err(Trouble::Missing);
        }
        world.tray.retain(|name| *name != app.name);
        if !world.open.contains(&app.name) {
            world.open.push(app.name.clone());
        }
        world.coming.iter_mut().filter(|c| c.app == app.name).for_each(|c| c.going = true);
        world.log.push(format!("open {}", app.name));
        Ok(())
    }

    fn ask_to_close(&mut self, app: &App) -> Done {
        let mut world = self.0.lock().unwrap();
        world.log.push(format!("ask {}", app.name));
        if !world.stubborn.contains(&app.name) {
            let long = Duration::from_millis(600);
            world.closing.push((app.name.clone(), long));
        }
        Ok(())
    }

    fn apps(&mut self) -> Vec<App> {
        self.world().installed.iter().map(|name| App { name: name.clone(), exe: Self::exe(name), id: Some(format!("pretend-{name}")) }).collect()
    }

    fn games(&mut self) -> Vec<App> {
        (1..).zip(&self.world().games).map(|(number, name)| crate::steam::app(number, name)).collect()
    }

    fn picture(&mut self, _: &App) -> Option<image::RgbaImage> {
        None
    }

    fn wait(&mut self, long: Duration) {
        let watched = {
            let mut world = self.0.lock().unwrap();
            world.waited += long;
            let mut coming = std::mem::take(&mut world.coming);
            coming.retain_mut(|one| {
                if one.going && !one.after.is_zero() {
                    one.after = one.after.saturating_sub(long);
                    if one.after.is_zero() {
                        world.windows.push(one.window.clone());
                    }
                } else if let Some(stays) = one.stays.as_mut().filter(|_| one.going) {
                    *stays = stays.saturating_sub(long);
                    if stays.is_zero() {
                        world.windows.retain(|w| w.window != one.window.window);
                        return false;
                    }
                }
                !(one.after.is_zero() && one.stays.is_none())
            });
            world.coming = coming;
            let mut gone = Vec::new();
            world.closing.retain_mut(|(name, left)| {
                *left = left.saturating_sub(long);
                if left.is_zero() {
                    gone.push(name.clone());
                }
                !left.is_zero()
            });
            let (hidden, gone): (Vec<_>, Vec<_>) = gone.into_iter().partition(|name| world.hides.contains(name));
            world.tray.extend(hidden);
            world.open.retain(|name| !gone.contains(name));
            !world.pace.is_zero()
        };
        if watched {
            std::thread::sleep(long);
        }
    }
}
