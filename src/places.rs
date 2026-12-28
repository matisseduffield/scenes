//! Where windows go. A place is a share of its monitor, so it still fits if that's another size or scale. Windows are known by their
//! app only. What's written on them is never looked at.

use crate::{scene::App, system::System};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Duration};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn new(left: i32, top: i32, wide: i32, high: i32) -> Self {
        Self { left, top, right: left + wide, bottom: top + high }
    }

    pub fn wide(self) -> i32 {
        self.right - self.left
    }

    pub fn high(self) -> i32 {
        self.bottom - self.top
    }

    fn near(self, other: Self) -> bool {
        [self.left - other.left, self.top - other.top, self.right - other.right, self.bottom - other.bottom].iter().all(|d| d.abs() <= 2)
    }

    fn far(self, other: Self) -> i64 {
        [self.left - other.left, self.top - other.top, self.right - other.right, self.bottom - other.bottom].iter().map(|d| i64::from(d.abs())).sum()
    }
}

/// A monitor that's on, as part of the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Desk {
    pub id: String,
    pub whole: Area,
    /// Without the taskbar.
    pub work: Area,
    pub main: bool,
}

/// Why a window can't be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixed {
    /// It belongs to an app that runs as administrator.
    Admin,
    /// It fills the whole monitor, as games do.
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub window: isize,
    /// In small letters.
    pub exe: String,
    /// Where it is, or would be if it weren't maximised or minimised.
    pub area: Area,
    pub desk: Option<String>,
    pub big: bool,
    pub small: bool,
    pub sizes: bool,
    pub fixed: Option<Fixed>,
}

pub trait Windows {
    /// The monitors that are on, from left to right.
    fn desks(&mut self) -> Vec<Desk>;
    /// The windows someone could move, the front one first.
    fn windows(&mut self) -> Vec<Open>;
    /// Asks a window to go there, without bringing it to the front. It may take a moment, or not listen.
    fn put(&mut self, window: &Open, area: Area, big: bool);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub exe: String,
    pub desk: String,
    /// Shares of what the taskbar leaves free.
    pub left: f64,
    pub top: f64,
    pub wide: f64,
    pub high: f64,
    #[serde(default)]
    pub big: bool,
    /// Which window it was, for the way back only. It means nothing after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<isize>,
}

impl Place {
    pub fn fine(&self) -> bool {
        let sane = |v: f64, low: f64, high: f64| v.is_finite() && (low..=high).contains(&v);
        !self.exe.is_empty() && sane(self.left, -3.0, 3.0) && sane(self.top, -3.0, 3.0) && sane(self.wide, 0.0, 4.0) && sane(self.high, 0.0, 4.0)
    }

    fn of(open: &Open, desk: &Desk) -> Self {
        let (w, h) = (f64::from(desk.work.wide().max(1)), f64::from(desk.work.high().max(1)));
        Self {
            exe: open.exe.clone(),
            desk: desk.id.clone(),
            left: f64::from(open.area.left - desk.work.left) / w,
            top: f64::from(open.area.top - desk.work.top) / h,
            wide: f64::from(open.area.wide()) / w,
            high: f64::from(open.area.high()) / h,
            big: open.big,
            window: None,
        }
    }

    /// Where that is on this monitor. `own` is a size that the window keeps whatever it's told.
    fn on(&self, desk: &Desk, own: Option<(i32, i32)>) -> Area {
        let work = desk.work;
        let part = |share: f64, of: i32| (share * f64::from(of)).round() as i32;
        let (wide, high) = own.unwrap_or((part(self.wide, work.wide()), part(self.high, work.high())));
        let at = Area::new(work.left + part(self.left, work.wide()), work.top + part(self.top, work.high()), wide, high);
        // It may stick out as it did, as long as there's enough at the top to take hold of.
        const HOLD: i32 = 120;
        // Windows draws an edge around a window that nobody sees.
        const EDGE: i32 = 8;
        let held = at.right.min(work.right) - at.left.max(work.left) >= HOLD.min(wide);
        if desk.id == self.desk && own.is_none() && held && at.top >= work.top - EDGE && at.top <= work.bottom - 40 {
            return at;
        }
        let (wide, high) = if own.is_some() { (wide, high) } else { (wide.min(work.wide() + 2 * EDGE), high.min(work.high() + EDGE)) };
        let left = at.left.min(work.right + EDGE - wide).max(work.left - EDGE);
        let top = at.top.min(work.bottom + EDGE - high).max(work.top);
        Area::new(left, top, wide, high)
    }
}

/// "Chrome" for "chrome.exe", or what the app is called if that's known.
pub fn app_name(exe: &str, apps: &[App]) -> String {
    if let Some(app) = apps.iter().find(|app| app.exe == exe) {
        return app.name.clone();
    }
    match exe {
        "msedge.exe" => "Edge".into(),
        "explorer.exe" => "File Explorer".into(),
        "code.exe" => "VS Code".into(),
        _ => {
            let stem = exe.strip_suffix(".exe").unwrap_or(exe);
            stem.chars().next().map(|first| first.to_uppercase().chain(stem.chars().skip(1)).collect()).unwrap_or_default()
        }
    }
}

fn why(open: &Open, apps: &[App], fixed: Fixed) -> String {
    let name = app_name(&open.exe, apps);
    match fixed {
        Fixed::Admin => format!("{name} runs as administrator, so its window stays"),
        Fixed::Full => format!("{name} is full screen, so it stays"),
    }
}

fn once(all: &mut Vec<String>, one: String) {
    if !all.contains(&one) {
        all.push(one);
    }
}

/// How the windows are now, and in plain words what was left out. A minimised one has no place to speak of.
pub fn save(system: &mut dyn System, apps: &[App]) -> (Vec<Place>, Vec<String>) {
    let desks = system.desks();
    let (mut all, mut left_out) = (Vec::new(), Vec::new());
    for open in system.windows().iter().filter(|w| !w.small) {
        match (open.fixed, desks.iter().find(|d| Some(&d.id) == open.desk.as_ref())) {
            (Some(fixed), _) => once(&mut left_out, why(open, apps, fixed)),
            (None, Some(desk)) => all.push(Place::of(open, desk)),
            (None, None) => {}
        }
    }
    (all, left_out)
}

/// The same for the way back: only the apps that are about to move, and which window each is.
pub fn before(system: &mut dyn System, places: &[Place]) -> Vec<Place> {
    let desks = system.desks();
    let moves = |open: &Open| open.fixed.is_none() && places.iter().any(|p| p.exe == open.exe);
    let place = |open: Open| {
        let desk = desks.iter().find(|d| Some(&d.id) == open.desk.as_ref())?;
        Some(Place { window: Some(open.window), ..Place::of(&open, desk) })
    };
    system.windows().into_iter().filter(moves).filter_map(place).collect()
}

const LOOK: Duration = Duration::from_millis(500);
/// For windows that are there already.
pub const SOON: Duration = Duration::from_secs(3);
/// For apps that have only just been opened.
pub const LATE: Duration = Duration::from_secs(30);

/// After the screens changed, Windows takes a moment to say where they are.
pub fn steady(system: &mut dyn System) {
    let mut was = system.desks();
    for _ in 0..10 {
        system.wait(Duration::from_millis(300));
        let now = system.desks();
        if now == was {
            return;
        }
        was = now;
    }
}

#[derive(Default)]
struct Seen {
    at: Area,
    still: u32,
    tries: u32,
    right: u32,
    new: bool,
}

/// Puts windows in their places. `fresh` are apps that were just opened, whose windows may still have to come, and with any of those
/// it's only about them. It ends when all is done, after `long`, or as soon as `go` says no. Gives back what didn't work.
pub fn put(system: &mut dyn System, places: &[Place], fresh: &[App], apps: &[App], long: Duration, go: &dyn Fn() -> bool) -> Vec<String> {
    let mut fresh = fresh.to_vec();
    let mut given: Vec<Option<isize>> = vec![None; places.len()];
    let mut seen: HashMap<isize, Seen> = HashMap::new();
    let mut done: Vec<bool> = vec![false; places.len()];
    let mut notes = Vec::new();
    let mut waited = Duration::ZERO;
    let mut first = true;
    loop {
        if !go() {
            return notes;
        }
        let (desks, windows) = (system.desks(), system.windows());
        let Some(main) = desks.iter().find(|d| d.main).or(desks.first()) else { return notes };
        for app in fresh.iter_mut().filter(|app| app.exe.is_empty()) {
            let Some(exe) = system.file(app) else { continue };
            places.iter().zip(&mut done).filter(|(place, _)| place.exe == exe).for_each(|(_, done)| *done = false);
            app.exe = exe;
        }
        let is_fresh = |place: &Place| fresh.iter().any(|app| app.exe == place.exe);
        for open in &windows {
            let one = seen.entry(open.window).or_insert_with(|| Seen { new: !first || fresh.iter().any(|app| app.exe == open.exe), ..Default::default() });
            one.still = if one.at == open.area { one.still + 1 } else { 0 };
            one.at = open.area;
        }
        for (at, place) in places.iter().enumerate() {
            // A picture that shows while an app starts goes again, and then the window itself comes.
            if given[at].is_some_and(|window| windows.iter().all(|w| w.window != window)) {
                (given[at], done[at]) = (None, false);
            }
            if place.window.is_some_and(|window| windows.iter().any(|w| w.window == window && w.exe == place.exe)) {
                given[at] = place.window;
            }
        }
        // The pairs with the shortest way first, so that windows that are right already stay.
        let mut pairs: Vec<(i64, usize, isize)> = Vec::new();
        for (at, place) in places.iter().enumerate().filter(|(at, _)| given[*at].is_none()) {
            let desk = desks.iter().find(|d| d.id == place.desk).unwrap_or(main);
            for open in windows.iter().filter(|w| w.exe == place.exe && !given.contains(&Some(w.window))) {
                pairs.push((place.on(desk, None).far(open.area) + if open.desk.as_ref() == Some(&desk.id) { 0 } else { 100_000 }, at, open.window));
            }
        }
        pairs.sort_unstable();
        for (_, at, window) in pairs {
            if given[at].is_none() && !given.contains(&Some(window)) {
                given[at] = Some(window);
            }
        }

        for (at, place) in places.iter().enumerate() {
            if !fresh.is_empty() && !is_fresh(place) {
                done[at] = true;
                continue;
            }
            let Some(open) = given[at].and_then(|window| windows.iter().find(|w| w.window == window)) else {
                // An app that isn't open has nothing to put anywhere.
                done[at] = !is_fresh(place);
                continue;
            };
            if done[at] {
                continue;
            }
            if let Some(fixed) = open.fixed {
                once(&mut notes, why(open, apps, fixed));
                done[at] = true;
                continue;
            }
            let desk = desks.iter().find(|d| d.id == place.desk).unwrap_or(main);
            let one = seen.entry(open.window).or_default();
            // It didn't take the size twice, so it has a size of its own.
            let own = (!open.sizes || one.tries >= 2).then(|| (open.area.wide(), open.area.high()));
            let to = place.on(desk, own);
            let there = open.desk.as_ref() == Some(&desk.id);
            let right = match (open.small, place.big) {
                (false, true) => open.big && there,
                (false, false) => !open.big && open.area.near(to),
                // It's told once how it comes back. Whether it listened isn't always said.
                (true, big) => open.area.near(to) && (open.big == big || one.tries > 0),
            };
            if right {
                one.right += 1;
                // A new one may still go where it was the last time by itself, or be a picture that only shows while the app starts.
                done[at] = !one.new || one.right > 16;
            } else if one.new && one.still < 1 {
                one.right = 0;
            } else if one.tries >= 4 {
                once(&mut notes, format!("{} didn’t take its place", app_name(&open.exe, apps)));
                done[at] = true;
            } else {
                (one.tries, one.right) = (one.tries + 1, 0);
                system.put(open, to, place.big);
            }
        }
        if done.iter().all(|d| *d) && fresh.iter().all(|app| !app.exe.is_empty()) {
            return notes;
        }
        if waited >= long {
            break;
        }
        system.wait(LOOK);
        waited += LOOK;
        first = false;
    }
    for (at, place) in places.iter().enumerate().filter(|(at, _)| !done[*at]) {
        let name = app_name(&place.exe, apps);
        // It may open fewer windows than it had.
        let another = || places.iter().zip(&given).any(|(other, window)| other.exe == place.exe && window.is_some());
        match given[at] {
            None if another() => {}
            None => once(&mut notes, format!("{name} opened no window to put back")),
            Some(window) if seen.get(&window).is_none_or(|one| one.right == 0) => once(&mut notes, format!("{name} didn’t take its place")),
            Some(_) => {}
        }
    }
    notes
}

/// Whether some of these have their place on a monitor that isn't on.
pub fn astray(system: &mut dyn System, places: &[Place]) -> bool {
    let (desks, windows) = (system.desks(), system.windows());
    places.iter().any(|p| desks.iter().all(|d| d.id != p.desk) && windows.iter().any(|w| w.exe == p.exe))
}
