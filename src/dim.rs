//! Scenes that dim by themselves. How bright a monitor should be is worked out from the clock each time, so it's right again after the
//! PC was asleep or switched off.
//!
//! What a monitor had before is written down before it's first changed, and stays there until it has that back.

use crate::{
    disk, ending,
    glow::level,
    scene::{Kept, Scene},
    switch::{self, Before, Outcome, Step},
    system::System,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const DAY: i64 = 24 * 60 * 60;
/// Some monitors write down every change, so fading takes about this many and no more.
const STEPS: i64 = 40;
/// How often the clock is looked at while nothing changes. Windows doesn't count the time it was asleep, so this is also how long it
/// may take to be right after that.
const LOOK: i64 = 60;
/// A monitor may round what it's told.
const ROUND: u8 = 2;
/// After so long without it, a monitor isn't waited for any more. One that's here gets back what it had, however long the PC was off.
const GONE: i64 = 7 * DAY;

/// The time on the clock, to the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub day: i64,
    pub second: u32,
}

impl Moment {
    fn whole(self) -> i64 {
        self.day * DAY + i64::from(self.second)
    }
}

/// When a scene's brightness comes by itself, and only that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dusk {
    /// Minutes since midnight.
    pub from: u16,
    pub until: u16,
    /// Not while one of these scenes is on.
    #[serde(default)]
    pub except: Vec<String>,
}

impl Default for Dusk {
    fn default() -> Self {
        Self { from: 21 * 60, until: 7 * 60, except: Vec::new() }
    }
}

/// How many minutes fading may take. 0 is not at all.
pub const FADES: [u8; 4] = [0, 5, 30, 60];

/// A scene that dims by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub scene: String,
    pub dusk: Dusk,
    pub fade: u8,
    /// How bright: for all of them, and for those with a value of their own.
    pub all: u8,
    pub levels: Vec<(String, u8)>,
}

impl Kept {
    pub fn timers(&self) -> Vec<Timer> {
        let timer = |s: &Scene| Some(Timer { scene: s.id.clone(), dusk: s.dusk.clone()?, fade: s.fade, all: s.bright?, levels: s.levels.clone() });
        self.scenes.iter().filter_map(timer).collect()
    }
}

/// What the clock says: whose time it is, since when, and how many seconds getting there takes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    who: Option<usize>,
    since: i64,
    fade: i64,
}

/// The times of all the scenes, but for those left out while this one is on.
struct Times<'a> {
    timers: &'a [Timer],
    active: Option<&'a str>,
}

impl Times<'_> {
    /// When this one last started, and how long it lasts.
    fn started(&self, timer: &Timer, at: i64) -> (i64, i64) {
        let (from, until) = (i64::from(timer.dusk.from) * 60, i64::from(timer.dusk.until) * 60);
        (at - (at - from).rem_euclid(DAY), (until - from).rem_euclid(DAY))
    }

    /// Of those whose time it is, the one that started last.
    fn whose(&self, at: i64) -> Option<usize> {
        let on = |(i, timer): (usize, &Timer)| {
            let (start, long) = self.started(timer, at);
            let left_out = self.active.is_some_and(|id| timer.dusk.except.iter().any(|e| e == id));
            (!left_out && at - start < long).then_some((start, i))
        };
        self.timers.iter().enumerate().filter_map(on).max().map(|(_, i)| i)
    }

    fn span(&self, now: i64) -> Option<Span> {
        let mut edges: Vec<i64> = self
            .timers
            .iter()
            .flat_map(|timer| {
                let (start, long) = self.started(timer, now);
                [start, if start + long <= now { start + long } else { start + long - DAY }]
            })
            .collect();
        edges.sort_unstable();
        edges.into_iter().rev().find_map(|since| {
            let (before, who) = (self.whose(since - 1), self.whose(since));
            let timer = &self.timers[who.or(before)?];
            (who != before).then(|| Span { who, since, fade: i64::from(timer.fade) * 60 })
        })
    }

    /// When it's nobody's time any more.
    fn over(&self, now: i64) -> i64 {
        let ends = self.timers.iter().flat_map(|timer| {
            let (start, long) = self.started(timer, now);
            [start + long, start + long + DAY]
        });
        ends.filter(|end| *end > now && self.whose(*end).is_none()).min().unwrap_or(now + DAY)
    }

    /// Seconds until the next start or end.
    fn next(&self, now: i64) -> i64 {
        let edges = self.timers.iter().flat_map(|timer| [timer.dusk.from, timer.dusk.until]);
        edges.map(|at| (i64::from(at) * 60 - now).rem_euclid(DAY)).filter(|s| *s > 0).min().unwrap_or(DAY)
    }
}

fn mix(from: u8, to: u8, since: i64, fade: i64) -> u8 {
    if since >= fade {
        return to;
    }
    (f32::from(from) + (f32::from(to) - f32::from(from)) * since.max(0) as f32 / fade as f32).round() as u8
}

/// A monitor that isn't as bright as it was.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Lamp {
    id: String,
    /// What it had, and gets back.
    day: u8,
    /// What it was, what it was told, and what it made of that.
    was: u8,
    to: u8,
    got: u8,
    /// Where it was when this part began, and when that was.
    from: u8,
    since: i64,
    /// A scene that came by itself goes slowly to `day`: when that began, and for how many seconds.
    #[serde(default)]
    glide: Option<(i64, i64)>,
}

impl Lamp {
    fn new(id: &str, now: u8, since: i64) -> Self {
        Self { id: id.to_owned(), day: now, was: now, to: now, got: now, from: now, since, glide: None }
    }

    /// Whether this can only be what it was told, or on its way there.
    fn ours(&self, now: u8) -> bool {
        let all = [self.was, self.to, self.got];
        let (low, high) = (all.into_iter().min().unwrap_or(0), all.into_iter().max().unwrap_or(100));
        (low.saturating_sub(ROUND)..=high.saturating_add(ROUND)).contains(&now)
    }

    fn stay(&mut self, now: u8) {
        (self.was, self.to, self.got, self.from, self.glide) = (now, now, now, now, None);
    }
}

/// One that doesn't answer, how often it was asked, and how many looks to leave it alone for.
#[derive(Clone, Debug, PartialEq)]
struct Deaf {
    id: String,
    times: u32,
    rest: u32,
}

/// Until nobody's time is left.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Pause {
    until: i64,
    /// "Not now" was said, so everything is as it was. Otherwise someone chose a brightness by hand, and it stays like that.
    off: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Night {
    lamps: Vec<Lamp>,
    pause: Option<Pause>,
    /// The scene that's on.
    #[serde(skip)]
    pub active: Option<String>,
    /// A time that isn't faded into any more, as its scene was chosen by hand.
    #[serde(skip)]
    hurry: Option<i64>,
    /// The last time that was made known, and the scene to say it of.
    #[serde(skip)]
    told: Option<i64>,
    #[serde(skip)]
    began: Option<String>,
    #[serde(skip)]
    file: Option<PathBuf>,
    #[serde(skip)]
    deaf: Vec<Deaf>,
    #[serde(skip)]
    there: Vec<String>,
}

/// What the monitors had before all this, for the way back from a scene.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Earlier {
    pub days: Vec<(String, u8)>,
    pub held: bool,
}

impl Night {
    pub fn file(folder: &Path) -> PathBuf {
        folder.join("night.json")
    }

    pub fn load(folder: &Path) -> Self {
        let file = Self::file(folder);
        let kept: Self = disk::read(&file).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { file: Some(file), ..kept }
    }

    fn save(&self) -> Result<(), String> {
        let Some(file) = &self.file else { return Ok(()) };
        disk::write(file, &serde_json::to_vec(self).map_err(|e| e.to_string())?)
    }

    /// What was chosen may be how things are already, and then the next step has nothing to do. It has to outlast a restart all the same.
    fn save_news(&self, known: (Vec<Lamp>, Option<Pause>)) -> Result<(), String> {
        if known == (self.lamps.clone(), self.pause) { Ok(()) } else { self.save() }
    }

    /// Whether a monitor still has to get back what it had, or is on its way somewhere.
    pub fn owes(&self) -> bool {
        !self.lamps.is_empty()
    }

    pub fn paused(&self) -> bool {
        self.pause.is_some()
    }

    /// How this one is now, and what it had before any dimming, for the way back.
    pub fn note(&self, id: &str, bright: u8) -> Before {
        let days = self.lamps.iter().filter(|l| l.id == id).map(|l| (l.id.clone(), l.day)).collect();
        Before { bright: vec![(id.to_owned(), bright)], earlier: Earlier { days, held: self.held() }, ..Default::default() }
    }

    /// The scene that has just begun to dim, once.
    pub fn began(&mut self) -> Option<String> {
        self.began.take()
    }

    fn span(&self, timers: &[Timer], now: i64) -> Option<Span> {
        Times { timers, active: self.active.as_deref() }.span(now)
    }

    fn whose(&self, timers: &[Timer], now: i64) -> Option<usize> {
        Times { timers, active: self.active.as_deref() }.whose(now)
    }

    fn off(&self) -> bool {
        self.pause.is_some_and(|p| p.off)
    }

    fn held(&self) -> bool {
        self.pause.is_some_and(|p| !p.off)
    }

    /// Everything stays as it is until nobody's time is left.
    fn hold(&mut self, timers: &[Timer], now: i64) {
        let until = Times { timers, active: self.active.as_deref() }.over(now);
        self.pause = Some(Pause { until, off: false });
        self.lamps.iter_mut().filter(|l| l.glide.is_none()).for_each(|l| l.from = l.to);
    }

    /// One that was dimmed and doesn't answer just now gets this as soon as it does.
    fn owe(&mut self, id: &str, day: u8) {
        self.lamps.iter_mut().filter(|l| l.id == id).for_each(|l| (l.day, l.glide) = (day, None));
    }

    /// Where one should be now, and whether it's done with then.
    fn goal(&self, timers: &[Timer], span: Option<Span>, now: i64, lamp: &Lamp) -> (u8, bool) {
        if let Some((start, long)) = lamp.glide {
            return (mix(lamp.from, lamp.day, now - start, long), now - start >= long);
        }
        match span {
            Some(Span { who: Some(who), since, fade }) if !self.off() => {
                if self.held() {
                    return (lamp.from, false);
                }
                let timer = &timers[who];
                let to = level(&timer.levels, &lamp.id).unwrap_or(timer.all);
                (if self.hurry == Some(since) { to } else { mix(lamp.from, to, now - since, fade) }, false)
            }
            Some(Span { who: None, since, fade }) if now - since < fade => (mix(lamp.from, lamp.day, now - since, fade), false),
            _ => (lamp.day, true),
        }
    }

    /// Someone changed this one themselves. True if it's theirs from now on.
    fn chosen(&mut self, timers: &[Timer], span: Option<Span>, now: i64, at: usize, bright: u8) -> bool {
        let off = self.off();
        let running = span.is_some_and(|s| s.who.is_some()) && !off;
        let lamp = &mut self.lamps[at];
        // It was changed while nobody was looking, before this part began.
        let earlier = lamp.glide.is_none() && span.is_some_and(|s| s.since != lamp.since);
        if running {
            lamp.stay(bright);
            self.hold(timers, now);
            false
        } else if earlier && !off {
            lamp.stay(bright);
            false
        } else {
            self.lamps.remove(at);
            true
        }
    }

    /// The brightness was changed in here, by hand.
    pub fn by_hand(&mut self, system: &mut dyn System, timers: &[Timer], id: &str, bright: u8) {
        let now = system.moment().whole();
        let span = self.span(timers, now);
        if let Some(at) = self.lamps.iter().position(|l| l.id == id) {
            // It's been noticed right away, so it isn't from earlier.
            if self.lamps[at].glide.is_none()
                && let Some(span) = span
            {
                self.lamps[at].since = span.since;
            }
            self.chosen(timers, span, now, at, bright);
            let _ = self.save();
        }
    }

    /// "Not now": back to how it was, until the next time.
    pub fn not_now(&mut self, system: &mut dyn System, timers: &[Timer]) {
        let now = system.moment().whole();
        if self.whose(timers, now).is_some() {
            let until = Times { timers, active: self.active.as_deref() }.over(now);
            self.pause = Some(Pause { until, off: true });
            let _ = self.save();
        }
    }

    /// After all.
    pub fn again(&mut self) {
        self.pause = None;
        let _ = self.save();
    }

    /// How long to rest until the next step. None if there's nothing to do until something is said.
    pub fn rest(&self, timers: &[Timer], now: Moment) -> Option<Duration> {
        if timers.is_empty() && self.lamps.is_empty() {
            return None;
        }
        let now = now.whole();
        let glides = self.lamps.iter().filter_map(|l| l.glide).map(|(_, long)| long);
        let fades = self.span(timers, now).filter(|s| now - s.since < s.fade && self.pause.is_none() && (s.who.is_some() || !self.lamps.is_empty()) && self.hurry != Some(s.since)).map(|s| s.fade);
        let long = glides.chain(fades).map(|fade| (fade / STEPS).clamp(5, LOOK)).min().unwrap_or(LOOK);
        Some(Duration::from_secs(long.min(Times { timers, active: None }.next(now)).max(1) as u64))
    }

    /// Puts every monitor where it should be now. While nothing has to change, no monitor is asked anything.
    pub fn step(&mut self, system: &mut dyn System, timers: &[Timer]) -> Result<(), String> {
        if timers.is_empty() && self.lamps.is_empty() {
            return Ok(());
        }
        let now = system.moment().whole();
        let there = system.present();
        let was = (self.pause, self.lamps.len());
        self.pause = self.pause.filter(|p| now < p.until && !timers.is_empty());
        self.lamps.retain(|l| now - l.since <= GONE || there.contains(&l.id));
        let forgot = was != (self.pause, self.lamps.len());
        let span = self.span(timers, now);
        let enters = |lamp: &Lamp, paused: bool| lamp.glide.is_none() && !paused && span.is_some_and(|s| s.since != lamp.since);

        if there != self.there {
            self.there = there.clone();
            self.deaf.clear();
        }
        let mut due: Vec<String> = Vec::new();
        for id in &there {
            let wanted = match self.lamps.iter().find(|l| l.id == *id) {
                Some(lamp) => {
                    let (to, done) = self.goal(timers, span, now, lamp);
                    done || to != lamp.to || enters(lamp, self.paused())
                }
                None => span.is_some_and(|s| s.who.is_some()) && !self.paused(),
            };
            let resting = self.deaf.iter_mut().find(|d| d.id == *id).is_some_and(|d| {
                d.rest = d.rest.saturating_sub(1);
                d.rest > 0
            });
            if wanted && !resting {
                due.push(id.clone());
            }
        }
        if due.is_empty() {
            return if forgot { self.save() } else { Ok(()) };
        }

        let read = system.brightness();
        for id in &due {
            let Some(bright) = level(&read, id) else {
                match self.deaf.iter_mut().find(|d| d.id == *id) {
                    Some(deaf) => (deaf.times, deaf.rest) = (deaf.times + 1, (1 << deaf.times.min(5)).min(30)),
                    None => self.deaf.push(Deaf { id: id.clone(), times: 1, rest: 1 }),
                }
                continue;
            };
            self.deaf.retain(|d| d.id != *id);
            match self.lamps.iter().position(|l| l.id == *id) {
                Some(at) if !self.lamps[at].ours(bright) => drop(self.chosen(timers, span, now, at, bright)),
                Some(_) => {}
                None if self.paused() => {}
                None => {
                    let since = span.map_or(now, |s| s.since);
                    self.lamps.push(Lamp::new(id, bright, since));
                    if let Some(who) = span.and_then(|s| s.who)
                        && self.told != Some(since)
                    {
                        // Not in the middle of the night, only because the program was started again.
                        self.began = (now - since < 600).then(|| timers[who].scene.clone());
                        self.told = Some(since);
                    }
                }
            }
        }
        // Someone may have chosen one of them just now, and then the others stay as well.
        let mut told: Vec<(String, u8, bool)> = Vec::new();
        for id in due {
            let (Some(at), Some(bright)) = (self.lamps.iter().position(|l| l.id == id), level(&read, &id)) else { continue };
            if enters(&self.lamps[at], self.paused())
                && let Some(span) = span
            {
                (self.lamps[at].from, self.lamps[at].since) = (bright, span.since);
            }
            let (to, done) = self.goal(timers, span, now, &self.lamps[at]);
            let lamp = &mut self.lamps[at];
            (lamp.was, lamp.to, lamp.got) = (bright, to, bright);
            told.push((id, to, done));
        }
        // First written down, then changed.
        self.save()?;
        let mut changed = false;
        for (id, to, done) in told {
            let Some(at) = self.lamps.iter().position(|l| l.id == id) else { continue };
            if to != self.lamps[at].was && system.set_brightness(&id, to).is_err() {
                // Again next time.
                self.lamps[at].to = self.lamps[at].was;
                continue;
            }
            changed |= to != self.lamps[at].was;
            if done && self.lamps[at].glide.is_some() && self.held() {
                self.lamps[at].stay(to);
            } else if done {
                self.lamps.remove(at);
            }
        }
        if changed && !self.lamps.is_empty() {
            let read = system.brightness();
            for lamp in &mut self.lamps {
                lamp.got = level(&read, &lamp.id).unwrap_or(lamp.got);
            }
        }
        self.save()
    }

    /// For when the program ends: nothing would bring anything back until it starts again.
    pub fn end(&mut self, system: &mut dyn System) {
        self.lamps.iter_mut().for_each(|l| l.glide = None);
        let _ = self.step(system, &[]);
    }

    // ------------------------------------------------------------ together with scenes

    /// The same as `switch::to_scene`. A scene that's chosen has its brightness, also if it's another one's time. `slowly` is for one
    /// that came by itself.
    #[allow(clippy::too_many_arguments)]
    pub fn to_scene(&mut self, system: &mut dyn System, scene: &Scene, kept: &Kept, slowly: bool, closing: bool, keep: &mut dyn FnMut(&Before) -> Result<(), String>, say: &mut dyn FnMut(Step)) -> Result<Outcome, String> {
        let was = self.active.replace(scene.id.clone());
        let timers = kept.timers();
        let now = system.moment().whole();
        let whose = self.whose(&timers, now);
        // Its own time: then it's the clock that changes the brightness, and brings back what was there before.
        let own = scene.bright.is_some() && whose.is_some_and(|who| timers[who].scene == scene.id);
        let slow = scene.bright.is_some() && !own && slowly && scene.fade > 0;
        let mut inside = scene.clone();
        let mut raw = Vec::new();
        let mut first = Before::default();
        if own || slow {
            inside.bright = None;
            raw = system.brightness();
        }
        let earlier = Earlier { days: self.lamps.iter().map(|l| (l.id.clone(), l.day)).collect(), held: self.held() };
        let mut told = |before: &Before| {
            let bright = if own || slow { raw.clone() } else { before.bright.clone() };
            first = Before { bright, earlier: earlier.clone(), ..before.clone() };
            keep(&first)
        };
        let out = switch::to_scene(system, &inside, kept, closing, &mut told, say);
        if out.is_err() {
            self.active = was;
            return out;
        }
        if own || slow {
            // One that has only come on with this scene.
            let later: Vec<_> = system.brightness().into_iter().filter(|(id, _)| level(&first.bright, id).is_none()).collect();
            if !later.is_empty() {
                first.bright.extend(later);
                if let Err(why) = keep(&first) {
                    return out.map(|mut out| {
                        out.skipped.push(why);
                        out
                    });
                }
            }
        }
        let now = system.moment().whole();
        let known = (self.lamps.clone(), self.pause);
        if own {
            self.pause = None;
            // Another scene may still have been on its way.
            self.lamps.iter_mut().for_each(|l| l.glide = None);
            if !slowly {
                self.hurry = self.span(&timers, now).map(|s| s.since);
            }
        } else if scene.bright.is_some() {
            let read = system.brightness();
            for id in system.present() {
                let Some(day) = scene.level(&id) else { continue };
                let Some(bright) = level(&read, &id) else {
                    self.owe(&id, day);
                    continue;
                };
                self.lamps.retain(|l| l.id != id);
                if slow || whose.is_some() {
                    let glide = slow.then(|| (now, i64::from(scene.fade) * 60));
                    self.lamps.push(Lamp { day, glide, ..Lamp::new(&id, bright, now) });
                }
            }
            if whose.is_some() {
                self.hold(&timers, now);
            }
        }
        if let Err(why) = self.save_news(known).and_then(|()| self.step(system, &timers)) {
            return out.map(|mut out| {
                out.skipped.push(why);
                out
            });
        }
        out
    }

    /// How this scene has just left what was `before`. What's still on its way counts as there.
    pub fn left(&self, system: &mut dyn System, scene: &Scene, before: &Before) -> Before {
        let mut left = ending::look(system, before);
        for (id, bright) in &mut left.bright {
            if self.moving(id) {
                *bright = scene.level(id).unwrap_or(*bright);
            }
        }
        left
    }

    /// Whether this one changes by itself, and not only stays as someone wants it.
    fn moving(&self, id: &str) -> bool {
        self.lamps.iter().any(|l| l.id == id && (l.glide.is_some() || !self.held()))
    }

    /// The same as `back`, once a scene is over by itself. What someone has changed since the scene `left` it stays like that.
    pub fn over(&mut self, system: &mut dyn System, scene: Option<&str>, before: &Before, left: &Before, kept: &Kept, say: &mut dyn FnMut(Step)) -> Outcome {
        // It may not have looked since someone chose a brightness.
        let _ = self.step(system, &kept.timers());
        let mut now = ending::look(system, before);
        for (id, bright) in &mut now.bright {
            if self.moving(id) && self.lamps.iter().any(|l| l.id == *id && l.ours(*bright)) {
                *bright = level(&left.bright, id).unwrap_or(*bright);
            }
        }
        let mut to = ending::by_itself(before, left, &now);
        // Closed, or opened again somewhere since.
        to.windows.retain(|place| now.windows.iter().any(|p| p.window == place.window));
        let chosen: Vec<String> = before.bright.iter().map(|(id, _)| id).filter(|id| level(&to.bright, id).is_none()).cloned().collect();
        to.earlier.days.retain(|(id, _)| !chosen.contains(id));
        for lamp in self.lamps.iter_mut().filter(|l| chosen.contains(&l.id)) {
            lamp.stay(level(&now.bright, &lamp.id).unwrap_or(lamp.to));
            lamp.day = level(&before.earlier.days, &lamp.id).or(level(&before.bright, &lamp.id)).unwrap_or(lamp.day);
        }
        self.back_but(system, scene, &to, &chosen, kept, say)
    }

    /// The same as `switch::back`. `scene` is the one that was on.
    pub fn back(&mut self, system: &mut dyn System, scene: Option<&str>, before: &Before, kept: &Kept, say: &mut dyn FnMut(Step)) -> Outcome {
        self.back_but(system, scene, before, &[], kept, say)
    }

    /// Someone chose how bright the monitors in `chosen` are, so they stay like that until nobody's time is left.
    fn back_but(&mut self, system: &mut dyn System, scene: Option<&str>, before: &Before, chosen: &[String], kept: &Kept, say: &mut dyn FnMut(Step)) -> Outcome {
        let known = (self.lamps.clone(), self.pause);
        let left = std::mem::replace(&mut self.active, scene.map(str::to_owned));
        let lit = !before.bright.is_empty() || left.and_then(|id| kept.scene(&id)).is_some_and(|s| s.bright.is_some());
        let timers = kept.timers();
        let now = system.moment().whole();
        let whose = self.whose(&timers, now);
        let mut to = before.clone();
        if whose.is_none() {
            self.lamps.retain(|l| !chosen.contains(&l.id));
            // It was somebody's time then, and isn't any more.
            for (id, bright) in &mut to.bright {
                *bright = level(&before.earlier.days, id).unwrap_or(*bright);
            }
        }
        let mut out = switch::back(system, &to, say);
        if lit {
            let read = system.brightness();
            self.lamps.retain(|l| level(&before.bright, &l.id).is_none() || level(&read, &l.id).is_none());
            // Those left didn't answer now or back then.
            let owed: Vec<_> = self.lamps.iter().filter_map(|l| Some((l.id.clone(), level(&before.earlier.days, &l.id).or(level(&before.bright, &l.id))?))).collect();
            owed.iter().for_each(|(id, day)| self.owe(id, *day));
            self.pause = None;
            if whose.is_some() {
                for (id, bright) in &before.bright {
                    let Some(now_bright) = level(&read, id) else { continue };
                    let day = level(&before.earlier.days, id).unwrap_or(*bright);
                    self.lamps.push(Lamp { day, ..Lamp::new(id, now_bright, now) });
                }
                // If it was getting darker by itself, it goes on doing that.
                if !chosen.is_empty() || before.earlier.held || before.earlier.days.is_empty() {
                    self.hold(&timers, now);
                }
            }
        }
        if let Err(why) = self.save_news(known).and_then(|()| self.step(system, &timers)) {
            out.skipped.push(why);
        }
        out
    }
}
