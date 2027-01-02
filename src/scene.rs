//! What a scene is, and the two files that are kept: the scenes themselves, and which one is on with the way back.

use crate::{
    backdrop::{Backdrop, Colours, Drawing, MOST, Own},
    dim::{Dusk, FADES},
    disk,
    ending::Timed,
    glow::Known,
    places::Place,
    switch::Before,
};
pub use crate::backdrop::Look;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Speaker {
    Headset,
    Speakers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Screens {
    Both,
    Main,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub name: String,
    /// Its file, such as `discord.exe`, in small letters. Empty if Windows doesn't say.
    pub exe: String,
    /// Windows' own name for it, if it was picked from the list. The ones that come along are looked up by their file or name.
    #[serde(default)]
    pub id: Option<String>,
}

impl App {
    pub fn new(name: &str, exe: &str) -> Self {
        Self { name: name.into(), exe: exe.into(), id: None }
    }

    /// Whether this is the same program, also if only one of the two was picked from the list.
    pub fn same(&self, other: &App) -> bool {
        match (&self.id, &other.id) {
            (Some(a), Some(b)) => a == b,
            _ => !self.exe.is_empty() && self.exe == other.exe || self.name == other.name,
        }
    }
}

/// Some apps, such as Discord, are started by their updater or a launcher. This is the file of the app itself, or nothing if that's
/// not known. `file` is in small letters, `id` is Windows' own name for it, and `args` is what the updater is told.
pub fn own_file(file: &str, id: &str, args: Option<&str>) -> String {
    match file {
        "battle.net launcher.exe" => return "battle.net.exe".into(),
        "update.exe" => {}
        _ => return file.into(),
    }
    let told = args.and_then(|args| args.split_once("--processStart")).map(|(_, rest)| rest.trim_start_matches([' ', '=']));
    let told = told.and_then(|rest| if let Some(rest) = rest.strip_prefix('"') { rest.split('"').next() } else { rest.split(' ').next() });
    let told = told.map(str::to_lowercase).filter(|exe| exe.ends_with(".exe"));
    // "com.squirrel.Discord.Discord", with the file last.
    let named = || Some(id.to_lowercase().strip_prefix("com.squirrel.")?.rsplit_once('.')?.1.to_owned() + ".exe");
    told.or_else(named).unwrap_or_default()
}

/// Keys that switch to a scene from anywhere, in Windows' own numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Keys {
    /// One for Alt, two for Ctrl and four for Shift, added up.
    pub with: u8,
    pub key: u8,
}

impl Keys {
    pub const ALT: u8 = 1;
    pub const CTRL: u8 = 2;
    pub const SHIFT: u8 = 4;

    /// Letters and digits need two of the three, as other programs use nearly everything else. F1 to F12 need one.
    pub fn fine(self) -> bool {
        let held = (self.with & 7).count_ones();
        match self.key {
            b'A'..=b'Z' | b'0'..=b'9' => held >= 2,
            0x70..=0x7B => held >= 1,
            _ => false,
        }
    }

    pub fn says(self) -> String {
        let held = [(Self::CTRL, "Ctrl "), (Self::ALT, "Alt "), (Self::SHIFT, "Shift ")];
        let held: String = held.iter().filter(|(bit, _)| self.with & bit != 0).map(|(_, name)| *name).collect();
        match self.key {
            f @ 0x70..=0x7B => format!("{held}F{}", f - 0x6F),
            key => format!("{held}{}", key as char),
        }
    }
}

/// The time on the clock: a day's number, and the minutes since midnight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub day: i64,
    pub minute: u16,
}

impl Clock {
    pub fn new(year: i64, month: i64, day: i64, minute: u16) -> Self {
        // Days since 1 January 1970, with the year starting in March so that a leap day comes last.
        let year = if month <= 2 { year - 1 } else { year };
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        Self { day: year * 365 + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + of_year - 719_468, minute }
    }

    /// Monday is nought.
    pub fn weekday(self) -> u8 {
        (self.day + 3).rem_euclid(7) as u8
    }

    pub fn whole(self) -> i64 {
        self.day * 1440 + i64::from(self.minute)
    }
}

/// When a scene comes by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct At {
    /// Minutes since midnight.
    pub minute: u16,
    /// A bit for each day, Monday being the first.
    pub days: u8,
    /// When it's over again, in minutes since midnight. Without one the scene stays.
    #[serde(default)]
    pub until: Option<u16>,
}

impl At {
    /// A PC that was asleep may be a little late. After this many minutes it's not worth doing any more.
    const LATE: i64 = 10;

    /// Whether the moment has come since it was last looked at.
    pub fn due(self, last: Clock, now: Clock) -> bool {
        self.came(last, now, 0).is_some()
    }

    /// When that was. The clock was put forward by so many minutes in between, and those don't make it late.
    pub(crate) fn came(self, last: Clock, now: Clock, forward: i64) -> Option<i64> {
        [now.day - 1, now.day].into_iter().map(|day| Clock { day, minute: self.minute }).find_map(|moment| {
            let come = self.days & 1 << moment.weekday() != 0 && last.whole() < moment.whole() && moment.whole() <= now.whole() && now.whole() - moment.whole() <= Self::LATE + forward;
            come.then(|| moment.whole())
        })
    }

    pub fn says(self) -> String {
        Self::words(self.minute)
    }

    pub fn words(minute: u16) -> String {
        format!("{}:{:02}", minute / 60, minute % 60)
    }

    /// "22:30", "2230", "22" and "10:30 pm" are all fine.
    pub fn read(text: &str) -> Option<u16> {
        let low = text.trim().to_lowercase();
        let (digits, half) = match (low.strip_suffix("pm"), low.strip_suffix("am")) {
            (Some(rest), _) => (rest.trim(), Some(12)),
            (_, Some(rest)) => (rest.trim(), Some(0)),
            _ => (low.as_str(), None),
        };
        let (hour, minute) = match digits.split_once([':', '.', ' ']) {
            Some((hour, minute)) if minute.len() == 2 => (hour, minute),
            Some(_) => return None,
            None if digits.is_ascii() && digits.len() > 2 => digits.split_at(digits.len() - 2),
            None => (digits, "0"),
        };
        let number = |text: &str| Some(text).filter(|t| !t.is_empty() && t.len() <= 2 && t.bytes().all(|b| b.is_ascii_digit())).and_then(|t| t.parse::<u16>().ok());
        let (hour, minute) = (number(hour)?, number(minute)?);
        let hour = match half {
            Some(half) if (1..=12).contains(&hour) => hour % 12 + half,
            Some(_) => return None,
            None => hour,
        };
        (hour < 24 && minute < 60).then_some(hour * 60 + minute)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    pub name: String,
    /// What's seen if there's no `view`, or if that's an own picture that has gone.
    pub look: Look,
    #[serde(default, deserialize_with = "maybe", skip_serializing_if = "Option::is_none")]
    pub view: Option<Backdrop>,
    pub speaker: Speaker,
    pub volume: u8,
    pub screens: Screens,
    pub opens: Vec<App>,
    pub closes: Vec<App>,
    /// Off if the sound or the screens should stay how they are.
    #[serde(default = "yes")]
    pub sound: bool,
    #[serde(default = "yes")]
    pub display: bool,
    // Everything from here on came later, and is left alone or off unless it's chosen.
    #[serde(default)]
    pub keys: Option<Keys>,
    #[serde(default)]
    pub mic: Option<String>,
    /// How bright every monitor is that has no value of its own in `levels`. None leaves them all alone.
    #[serde(default)]
    pub bright: Option<u8>,
    #[serde(default)]
    pub levels: Vec<(String, u8)>,
    /// How many minutes the brightness takes if the scene comes by itself.
    #[serde(default)]
    pub fade: u8,
    /// The brightness comes by itself at these times, and goes again.
    #[serde(default)]
    pub dusk: Option<Dusk>,
    /// Where windows go, and whether they're put there.
    #[serde(default)]
    pub places: Vec<Place>,
    #[serde(default)]
    pub puts: bool,
    /// Apps whose windows are saved, but stay where they are.
    #[serde(default)]
    pub out: Vec<String>,
    #[serde(default)]
    pub at: Option<At>,
    /// It comes by itself when this starts.
    #[serde(default)]
    pub starts: Option<App>,
    /// And goes again once that's closed.
    #[serde(default)]
    pub leaves: bool,
    /// It comes once Windows has started. Only one does, and if more say so it's the first of them.
    #[serde(default)]
    pub begins: bool,
}

impl Scene {
    pub fn new(id: &str, name: &str, look: Look) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            look,
            view: None,
            speaker: Speaker::Speakers,
            volume: 50,
            screens: Screens::Both,
            opens: Vec::new(),
            closes: Vec::new(),
            sound: true,
            display: true,
            keys: None,
            mic: None,
            bright: None,
            levels: Vec::new(),
            fade: 0,
            dusk: None,
            places: Vec::new(),
            puts: false,
            out: Vec::new(),
            at: None,
            starts: None,
            leaves: false,
            begins: false,
        }
    }

    pub fn backdrop(&self) -> Backdrop {
        self.view.clone().unwrap_or(self.look.into())
    }

    pub fn wear(&mut self, view: Backdrop) {
        self.look = view.nearest().unwrap_or(self.look);
        self.view = Some(view).filter(|view| *view != self.look.into());
    }

    /// The own picture it shows, by its id.
    pub fn own(&self) -> Option<&str> {
        if let Some(Backdrop::Own(id, _)) = &self.view { Some(id) } else { None }
    }

    /// Whether going to it would change nothing at all.
    pub fn idle(&self) -> bool {
        !self.sound && !self.display && self.opens.is_empty() && self.closes.is_empty() && self.mic.is_none() && self.bright.is_none() && !(self.puts && !self.windows().is_empty())
    }

    /// Whether it could come by itself.
    pub fn watches(&self) -> bool {
        self.at.is_some() || self.starts.is_some()
    }

    /// The places that count: those of apps that aren't left out.
    pub fn windows(&self) -> Vec<Place> {
        self.places.iter().filter(|p| !self.out.contains(&p.exe)).cloned().collect()
    }

    pub fn forget_windows(&mut self) {
        (self.places, self.out, self.puts) = (Vec::new(), Vec::new(), false);
    }

    /// Everything about screens as that scene has it, but when it dims: two would come at the same time.
    pub fn take_screens(&mut self, of: &Self) {
        let own = (self.bright, self.levels.clone());
        let windows = (self.places.clone(), self.out.clone(), self.puts);
        self.screens_as(of);
        // With none to take over, its own aren't lost.
        if of.places.is_empty() {
            (self.places, self.out, self.puts) = windows;
        }
        // One that dims by itself has to have a brightness.
        if self.bright.is_none() && self.dusk.is_some() {
            (self.bright, self.levels) = own;
        }
    }

    pub fn screens_as(&mut self, of: &Self) {
        (self.bright, self.levels) = (of.bright, of.levels.clone());
        (self.display, self.screens, self.fade) = (of.display, of.screens, of.fade);
        (self.places, self.out, self.puts) = (of.places.clone(), of.out.clone(), of.puts);
    }

    fn within_reason(&mut self) {
        // Versions before this one took an app's updater for the app.
        for app in self.opens.iter_mut().chain(&mut self.closes).chain(&mut self.starts) {
            app.exe = own_file(&app.exe, app.id.as_deref().unwrap_or_default(), None);
        }
        self.view = self.view.take().map(Backdrop::within_reason);
        self.volume = self.volume.min(100);
        self.bright = self.bright.map(|b| b.min(100));
        self.levels.iter_mut().for_each(|(_, to)| *to = (*to).min(100));
        self.fade = Some(self.fade).filter(|f| FADES.contains(f)).unwrap_or(0);
        self.dusk = self.dusk.take().filter(|d| d.from < 1440 && d.until < 1440 && d.from != d.until);
        self.places.retain(Place::fine);
        self.places.truncate(100);
        self.out.truncate(100);
        self.keys = self.keys.filter(|k| k.fine());
        self.leaves &= self.starts.is_some();
        self.at = self.at.filter(|at| at.minute < 1440 && at.days & 0x7F != 0);
        if let Some(at) = &mut self.at {
            at.until = at.until.filter(|until| *until < 1440 && *until != at.minute);
        }
    }
}

/// What a later version wrote may not be known here, and then it's as if it had never been chosen.
fn maybe<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(from: D) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(from)?).ok())
}

fn yes() -> bool {
    true
}

pub const LONGEST: usize = 18;

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub scenes: Vec<Scene>,
    /// The outputs that are the headset and the speakers. None is whichever looks like it.
    pub headset: Option<String>,
    pub speakers: Option<String>,
    pub still: bool,
    pub anchor: Option<(i32, i32)>,
    /// Ask before a scene closes anything.
    pub ask: bool,
    pub sounds: bool,
    /// How loud those are, up to 100.
    pub loud: u8,
    /// How many seconds an app may take to close.
    pub patience: u8,
    /// The small drawings on the cards.
    pub details: bool,
    /// Say it when a scene came by itself.
    pub tell: bool,
    /// The monitors that have been here.
    pub monitors: Vec<Known>,
    /// Someone's own, the newest first.
    pub pictures: Vec<Own>,
    /// It began with the scenes of `gentle`, so those are its original ones.
    pub gentle: bool,
}

impl Default for Kept {
    fn default() -> Self {
        let app = |name: &str| match name {
            "Chrome" => App::new(name, "chrome.exe"),
            _ => App::new(name, &format!("{}.exe", name.to_lowercase())),
        };
        let scene = |id: &str, look, speaker, volume, screens, opens: &[&str], closes: &[&str]| Scene {
            speaker,
            volume,
            screens,
            opens: opens.iter().map(|name| app(name)).collect(),
            closes: closes.iter().map(|name| app(name)).collect(),
            ..Scene::new(&id.to_lowercase(), id, look)
        };
        Self {
            scenes: vec![
                scene("Play", Look::Play, Speaker::Headset, 80, Screens::Both, &["Steam", "Discord", "Spotify"], &[]),
                scene("Work", Look::Work, Speaker::Speakers, 40, Screens::Both, &["Chrome", "Claude"], &["Steam"]),
                scene("Night", Look::Night, Speaker::Headset, 25, Screens::Main, &["Spotify"], &["Steam", "Discord"]),
            ],
            headset: None,
            speakers: None,
            still: false,
            anchor: None,
            ask: true,
            sounds: false,
            loud: 50,
            patience: 8,
            details: true,
            tell: false,
            monitors: Vec::new(),
            pictures: Vec::new(),
            gentle: false,
        }
    }
}

fn read<T: serde::de::DeserializeOwned>(all: &Value, name: &str) -> Option<T> {
    all.get(name).and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// Those that can be read. The others are as if they weren't there.
fn pictures(all: &Value) -> Vec<Own> {
    let list = all.get("pictures").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|one| Own::deserialize(one).ok()).collect()
}

/// The file's contents, or None if there's no such file. One that can't be read is put aside under another name first, as it would
/// otherwise be written over. So would one that something else holds on to, which `disk` sees to.
fn open(path: &Path) -> Option<Value> {
    let bytes = disk::read(path)?;
    match serde_json::from_slice(&bytes) {
        Ok(all) => Some(all),
        Err(_) => {
            let _ = disk::put_aside(path);
            None
        }
    }
}

impl Kept {
    pub fn file(folder: &Path) -> PathBuf {
        folder.join("scenes.json")
    }

    /// Whatever can't be read is as if it had never been chosen, and the rest still counts.
    pub fn load(folder: &Path) -> Self {
        let usual = Self::default();
        let path = Self::file(folder);
        let Some(all) = open(&path) else { return usual };
        let scenes = all.get("scenes").and_then(Value::as_array).map(|list| {
            let good: Vec<Scene> = list.iter().filter_map(|one| serde_json::from_value(one.clone()).ok()).collect();
            // A later version may know scenes that this one doesn't.
            if good.len() < list.len() {
                let _ = disk::put_aside(&path);
            }
            good
        });
        let mut scenes = scenes.filter(|scenes| !scenes.is_empty()).unwrap_or(usual.scenes);
        scenes.iter_mut().for_each(Scene::within_reason);
        let on = |name: &str, usual: bool| read(&all, name).unwrap_or(usual);
        Self {
            scenes,
            headset: read(&all, "headset"),
            speakers: read(&all, "speakers"),
            still: on("still", usual.still),
            anchor: read(&all, "anchor"),
            ask: on("ask", usual.ask),
            sounds: on("sounds", usual.sounds),
            loud: read(&all, "loud").unwrap_or(usual.loud).min(100),
            patience: read(&all, "patience").unwrap_or(usual.patience).clamp(3, 60),
            details: on("details", usual.details),
            tell: on("tell", usual.tell),
            monitors: read(&all, "monitors").unwrap_or_default(),
            pictures: pictures(&all),
            gentle: on("gentle", false),
        }
    }

    pub fn save(&self, folder: &Path) -> Result<(), String> {
        let all = serde_json::json!({ "scenes": self.scenes, "headset": self.headset, "speakers": self.speakers, "still": self.still, "anchor": self.anchor, "ask": self.ask, "sounds": self.sounds, "loud": self.loud, "patience": self.patience, "details": self.details, "tell": self.tell, "monitors": self.monitors, "pictures": self.pictures, "gentle": self.gentle });
        disk::write(&Self::file(folder), &serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?)
    }

    /// The scenes for someone new, whose first click may only be to see what happens: they open what's on this PC, and close nothing.
    /// Sound and screens stay how they are, with what `default` has for them ready for when they're switched on.
    pub fn gentle(apps: &[App]) -> Vec<Scene> {
        let there = |names: &[(&str, &str)]| {
            names.iter().find_map(|(name, exe)| apps.iter().find(|app| app.name.eq_ignore_ascii_case(name)).or_else(|| apps.iter().find(|app| app.exe == *exe))).cloned()
        };
        // Of each row the first one that's here.
        const GAMES: &[(&str, &str)] = &[("Steam", "steam.exe"), ("Epic Games Launcher", "epicgameslauncher.exe"), ("Xbox", "xboxpcapp.exe")];
        const TALK: &[(&str, &str)] = &[("Discord", "discord.exe")];
        const MUSIC: &[(&str, &str)] = &[("Spotify", "spotify.exe")];
        const WEB: &[(&str, &str)] = &[("Chrome", "chrome.exe"), ("Firefox", "firefox.exe"), ("Microsoft Edge", "msedge.exe")];
        const HELP: &[(&str, &str)] = &[("Claude", "claude.exe")];
        let mut scenes = Self::default().scenes;
        for scene in &mut scenes {
            let rows: &[_] = match scene.look {
                Look::Play => &[GAMES, TALK, MUSIC],
                Look::Work => &[WEB, HELP],
                _ => &[MUSIC],
            };
            scene.opens = rows.iter().filter_map(|row| there(row)).collect();
            scene.closes.clear();
            (scene.sound, scene.display) = (false, false);
        }
        scenes
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scenes.iter().find(|scene| scene.id == id)
    }

    /// The one that comes once Windows has started.
    pub fn first(&self) -> Option<&Scene> {
        self.scenes.iter().find(|scene| scene.begins)
    }

    /// This one and no other, or none at all.
    pub fn begin_with(&mut self, id: Option<&str>) {
        self.scenes.iter_mut().for_each(|scene| scene.begins = id == Some(&scene.id));
    }

    fn free_id(&self) -> String {
        (1..).map(|n| format!("scene-{n}")).find(|id| self.scene(id).is_none()).expect("there's always a next number")
    }

    /// The same once more, right below it. What makes it come by itself isn't copied, or both would come at once.
    pub fn copy(&mut self, id: &str) -> Option<String> {
        let at = self.scenes.iter().position(|scene| scene.id == id)?;
        let mut copy = self.scenes[at].clone();
        let start: String = copy.name.chars().take(LONGEST - 3).collect();
        copy.name = (2..).map(|n| format!("{} {n}", start.trim_end())).find(|name| self.scenes.iter().all(|s| s.name != *name)).expect("as above");
        copy.id = self.free_id();
        (copy.keys, copy.at, copy.starts, copy.leaves, copy.begins, copy.dusk) = (None, None, None, false, false, None);
        let id = copy.id.clone();
        self.scenes.insert(at + 1, copy);
        Some(id)
    }

    /// The scenes as a file of their own, to keep somewhere or take along.
    pub fn export(&self) -> Vec<u8> {
        let shown: Vec<&Own> = self.pictures.iter().filter(|own| self.scenes.iter().any(|s| s.own() == Some(&own.id))).collect();
        let mut all = serde_json::json!({ "app": "Scenes", "version": 1, "scenes": self.scenes });
        if !shown.is_empty() {
            all["pictures"] = serde_json::json!(shown);
        }
        serde_json::to_vec_pretty(&all).unwrap_or_default()
    }

    /// The own pictures that came along in such a file. Any that isn't a picture is left out, and a drawing is there instead.
    pub fn import_pictures(bytes: &[u8]) -> Vec<Own> {
        let all: Value = serde_json::from_slice(bytes).unwrap_or_default();
        pictures(&all).into_iter().take(50).filter(|own| !own.id.is_empty() && own.pixels().is_some()).collect()
    }

    /// Adds some that aren't there yet, the first one first. If there are too many, those go that no scene shows.
    pub fn take_pictures(&mut self, new: Vec<Own>) {
        for own in new.into_iter().rev() {
            self.pictures.retain(|known| known.id != own.id);
            self.pictures.insert(0, own);
        }
        self.make_room();
    }

    /// Room for one more, if there's one that no scene shows.
    pub fn make_room(&mut self) {
        let shown: Vec<String> = self.scenes.iter().filter_map(|s| s.own().map(str::to_owned)).collect();
        while self.pictures.len() > MOST && let Some(at) = self.pictures.iter().rposition(|own| !shown.contains(&own.id)) {
            self.pictures.remove(at);
        }
    }

    /// The scenes from such a file. All of it has to be right, or nothing is taken.
    pub fn import(bytes: &[u8]) -> Result<Vec<Scene>, &'static str> {
        const NOT: &str = "That isn’t a Scenes file";
        let all: Value = serde_json::from_slice(bytes).map_err(|_| NOT)?;
        if all.get("app").and_then(Value::as_str) != Some("Scenes") {
            return Err(NOT);
        }
        if all.get("version").and_then(Value::as_u64) != Some(1) {
            return Err("That file is from a newer Scenes");
        }
        let mut scenes: Vec<Scene> = all.get("scenes").and_then(|list| serde_json::from_value(list.clone()).ok()).ok_or("Part of that file is broken")?;
        let named = scenes.iter().all(|s| !s.id.is_empty() && !s.name.trim().is_empty() && s.name.chars().count() <= LONGEST);
        let once = scenes.iter().enumerate().all(|(at, s)| scenes[..at].iter().all(|other| other.id != s.id));
        if scenes.is_empty() || scenes.len() > 50 || !named || !once {
            return Err("Part of that file is broken");
        }
        scenes.iter_mut().for_each(Scene::within_reason);
        Ok(scenes)
    }

    /// A new scene with a picture that isn't used yet. Gives back its id.
    pub fn add(&mut self) -> String {
        let id = self.free_id();
        let name = (self.scenes.len() + 1..).map(|n| format!("Scene {n}")).find(|name| self.scenes.iter().all(|s| s.name != *name)).expect("as above");
        let looks = [Look::Dawn, Look::Forest].into_iter().chain(Look::ALL).map(Backdrop::from);
        let more = [(Drawing::Sea, Colours::Ember), (Drawing::Peaks, Colours::Ice), (Drawing::City, Colours::Violet), (Drawing::Planet, Colours::Forest), (Drawing::Sea, Colours::Rose)];
        let mut all = looks.chain(more.map(|(drawing, colours)| Backdrop::Drawn(drawing, colours)));
        let view = all.find(|view| self.scenes.iter().all(|s| s.backdrop() != *view)).unwrap_or(Look::Dawn.into());
        let mut scene = Scene::new(&id, &name, Look::Dawn);
        scene.wear(view);
        self.scenes.push(scene);
        id
    }
}

/// The way back from the last switch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Back {
    /// The scene that was on, if any.
    pub scene: Option<String>,
    pub before: Before,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Now {
    pub active: Option<String>,
    #[serde(default)]
    pub back: Option<Back>,
    /// If it came by itself. Whatever someone does by hand ends that.
    #[serde(default)]
    pub timed: Option<Timed>,
}

impl Now {
    pub fn file(folder: &Path) -> PathBuf {
        folder.join("now.json")
    }

    pub fn load(folder: &Path) -> Self {
        let Some(all) = open(&Self::file(folder)) else { return Self::default() };
        Self { active: read(&all, "active"), back: read(&all, "back"), timed: read(&all, "timed") }
    }

    pub fn save(&self, folder: &Path) -> Result<(), String> {
        disk::write(&Self::file(folder), &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
    }
}
