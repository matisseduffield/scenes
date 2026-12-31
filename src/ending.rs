//! When a scene that came by itself is over: at its time, or once the app it came with is closed. What it changed goes back to how it was, but for what someone changed themselves since.

use crate::{
    places::{self, Place},
    scene::{App, At, Back, Kept, Now, Scene},
    switch::Before,
    system::{Layout, System},
};
use serde::{Deserialize, Serialize};

const DAY: i64 = 24 * 60;
/// Further apart than this, a volume or a brightness was changed by someone, and not only rounded.
const ROUND: u8 = 5;

/// A scene that came by itself and is still on, or will be again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timed {
    /// The minute on the clock that its end is counted from.
    pub since: i64,
    /// The time of its end, as it was chosen when that was counted.
    pub until: Option<u16>,
    /// Where it leads once it's over.
    pub back: Back,
    /// How the scene left things.
    pub left: Before,
    /// The app it came with, if it wasn't its time.
    #[serde(default)]
    pub with: Option<App>,
    /// It's over once that app is closed.
    #[serde(default)]
    pub leaves: bool,
    /// The one it came over, if that isn't over yet. That's the scene in `back`.
    #[serde(default)]
    pub under: Option<Box<Timed>>,
}

impl At {
    /// How many minutes it lasts.
    fn long(self) -> Option<i64> {
        Some((i64::from(self.until?) - i64::from(self.minute)).rem_euclid(DAY)).filter(|long| *long > 0)
    }

    /// When it began, if this minute is between its start and its end.
    pub fn within(self, now: i64) -> Option<i64> {
        let long = self.long()?;
        let today = now.div_euclid(DAY);
        [today, today - 1].into_iter().filter(|day| self.days & 1 << (day + 3).rem_euclid(7) != 0).map(|day| day * DAY + i64::from(self.minute)).find(|start| (*start..start + long).contains(&now))
    }
}

impl Timed {
    pub fn end(&self) -> Option<i64> {
        let until = i64::from(self.until?);
        Some(self.since + 1 + (until - self.since - 1).rem_euclid(DAY))
    }

    /// Also if the clock was wrong back then, and its end would be a long way off.
    pub fn over(&self, now: i64) -> bool {
        self.end().is_some_and(|end| now >= end || now < self.since - DAY)
    }

    /// The app that has to be closed for its end.
    pub fn waits_for(&self) -> Option<&App> {
        self.with.as_ref().filter(|_| self.leaves)
    }

    /// Whether it will ever be over.
    pub fn ends(&self) -> bool {
        self.until.is_some() || self.waits_for().is_some()
    }

    /// The same for all of them, also those underneath.
    pub fn all_wait_for(&self) -> Vec<&App> {
        std::iter::successors(Some(self), |timed| timed.under.as_deref()).filter_map(Timed::waits_for).collect()
    }

    /// Its time has come while its app was open. From now on that counts, and not the app.
    pub fn at_its_time(&mut self, at: At, since: i64) {
        (self.with, self.leaves, self.until, self.since) = (None, false, at.until, since);
    }

    /// Leaves out those underneath that are done, or whose scene is gone. The way back then leads to what was there before them.
    pub fn fold(&mut self, kept: &Kept, done: &dyn Fn(&Timed) -> bool) {
        while let Some(mut under) = self.under.take() {
            if !done(&under) && self.back.scene.as_ref().is_some_and(|id| kept.scene(id).is_some()) {
                under.fold(kept, done);
                self.under = Some(under);
                return;
            }
            let mut before = by_itself(&under.back.before, &under.left, &self.back.before);
            before.fill(&self.back.before);
            self.back = Back { scene: under.back.scene, before };
            self.left.fill(&under.left);
            self.under = under.under;
        }
    }

    /// A time that was changed while its scene is on counts from now. So does whether it goes with its app.
    fn follow(&mut self, scene: Option<&Scene>, kept: &Kept, now: &mut dyn FnMut() -> i64) -> bool {
        let leaves = self.with.as_ref().is_some_and(|with| scene.is_some_and(|s| s.leaves && s.starts.as_ref().is_some_and(|app| app.same(with))));
        let mut news = leaves != self.leaves;
        self.leaves = leaves;
        let until = scene.and_then(|s| s.at).and_then(|at| at.until).filter(|_| self.with.is_none());
        if until != self.until {
            news = true;
            (self.until, self.since) = (until, now());
        }
        if let Some(under) = &mut self.under {
            news |= under.follow(self.back.scene.as_ref().and_then(|id| kept.scene(id)), kept, now);
        }
        news
    }
}

impl Now {
    /// `when` this scene's time came, or its app started if it came `with` that. `next` is what's on now, and `was` what was on before.
    pub fn time(mut self, was: &Now, scene: &Scene, kept: &Kept, when: i64, with: Option<App>, left: Before) -> Now {
        let Some(back) = self.back.clone() else { return self };
        // One without an end stays on, so nothing waits underneath.
        let under = was.timed.clone().filter(|t| t.ends() && was.active == back.scene);
        let until = scene.at.and_then(|at| at.until).filter(|_| with.is_none());
        let mut timed = Timed { since: when, until, back, left, leaves: scene.leaves && with.is_some(), with, under: under.map(Box::new) };
        timed.fold(kept, &|under| under.over(when));
        self.timed = Some(timed);
        self
    }

    /// Once `timed` is over.
    pub fn ended(timed: &Timed, kept: &Kept) -> Now {
        let active = timed.back.scene.clone().filter(|id| kept.scene(id).is_some());
        let under = timed.under.as_deref().cloned().filter(|_| active.is_some());
        Now { active, back: under.as_ref().map(|under| under.back.clone()), timed: under }
    }

    /// The scene that's on and will be over, and when.
    pub fn ends(&self) -> Option<(&str, i64)> {
        Some((self.active.as_deref()?, self.timed.as_ref()?.end()?))
    }

    /// The scene that's on and goes with an app, and that app.
    pub fn goes_with(&self) -> Option<(&str, &App)> {
        Some((self.active.as_deref()?, self.timed.as_ref()?.waits_for()?))
    }

    /// Takes over what was chosen for the end of the scene that's on. True if that's news.
    pub fn follow(&mut self, kept: &Kept, mut now: impl FnMut() -> i64) -> bool {
        let scene = self.active.as_ref().and_then(|id| kept.scene(id));
        match &mut self.timed {
            Some(_) if scene.is_none() => self.timed.take().is_some(),
            Some(timed) => timed.follow(scene, kept, &mut now),
            None => false,
        }
    }
}

fn close(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= ROUND
}

fn find<'a, T>(all: &'a [(String, T)], id: &str) -> Option<&'a T> {
    all.iter().find(|(one, _)| one == id).map(|(_, value)| value)
}

/// Windows says it differently after a restart. How many screens there are still counts, if that's what the scene changed.
fn same_screens(before: &Layout, left: &Layout, now: &Layout) -> bool {
    now == left || now.screens == left.screens && before.screens != left.screens
}

fn same_place(a: &Place, b: &Place) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    a.exe == b.exe && a.desk == b.desk && a.big == b.big && near(a.left, b.left) && near(a.top, b.top) && near(a.wide, b.wide) && near(a.high, b.high)
}

/// What of `before` can go back, as `now` it's still how the scene `left` it. What isn't known now counts as that.
pub fn by_itself(before: &Before, left: &Before, now: &Before) -> Before {
    let mut to = before.clone();
    let moved = |a: &Option<crate::system::Sound>, b: &Option<crate::system::Sound>| matches!((a, b), (Some(a), Some(b)) if a.main != b.main);
    if moved(&left.sound, &now.sound) {
        to.sound = None;
    }
    if moved(&left.mic, &now.mic) {
        to.mic = None;
    }
    if let (Some(was), Some(left), Some(now)) = (&before.layout, &left.layout, &now.layout)
        && !same_screens(was, left, now)
    {
        to.layout = None;
    }
    let stayed = |left: &[(String, u8)], now: &[(String, u8)], id: &str| match (find(left, id), find(now, id)) {
        (Some(left), Some(now)) => close(*left, *now),
        _ => true,
    };
    to.volumes.retain(|(id, _)| stayed(&left.volumes, &now.volumes, id));
    to.bright.retain(|(id, _)| stayed(&left.bright, &now.bright, id));
    let window = |all: &[Place], place: &Place| all.iter().find(|p| p.window == place.window && p.exe == place.exe).cloned();
    to.windows.retain(|place| match (window(&left.windows, place), window(&now.windows, place)) {
        (Some(left), Some(now)) => same_place(&left, &now),
        _ => true,
    });
    to
}

/// How everything in `before` is now.
pub fn look(system: &mut dyn System, before: &Before) -> Before {
    let mut now = Before::default();
    if before.sound.is_some() {
        now.sound = system.sound();
    }
    now.volumes = before.volumes.iter().filter_map(|(id, _)| Some((id.clone(), system.volume(id)?))).collect();
    if before.layout.is_some() {
        now.layout = system.layout();
    }
    if before.mic.is_some() {
        now.mic = system.mic();
    }
    if !before.bright.is_empty() {
        now.bright = system.brightness().into_iter().filter(|(id, _)| find(&before.bright, id).is_some()).collect();
    }
    if !before.windows.is_empty() {
        now.windows = places::before(system, &before.windows);
    }
    now
}
