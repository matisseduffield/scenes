//! Scenes that come by themselves: at a time, or when an app starts.

use crate::{
    ending::Timed,
    scene::{At, Clock, Scene},
    system::System,
};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Watcher {
    last: Option<Clock>,
    /// When that was, whatever the clock says.
    seen: Option<Instant>,
    /// The times there were at that look.
    times: HashMap<String, At>,
    /// Whether each app was open when it was last looked at.
    open: HashMap<(String, String), bool>,
}

/// How many minutes the clock may go back without starting over: an hour in autumn, and a little to be right again.
const BACK: i64 = 90;

/// What to look out for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Watched {
    pub scenes: Vec<Scene>,
    /// The one that's on, if it will be over.
    pub end: Option<Timed>,
    /// Nothing counts just now, and it goes on after that as if this had never been said.
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    /// This scene's moment has come, and when that was if it's one with a time.
    Came(String, Option<i64>),
    /// The one that's on is over, at this minute.
    Over(i64),
}

impl Watched {
    /// How long to rest between two looks. None if there's nothing to look for.
    pub fn rest(&self) -> Option<Duration> {
        if self.scenes.iter().any(|s| s.starts.is_some()) {
            Some(Duration::from_secs(5))
        } else {
            (self.end.is_some() || self.scenes.iter().any(Scene::watches)).then_some(Duration::from_secs(30))
        }
    }
}

impl Watcher {
    /// The scene whose moment has come. What was already so at the first look doesn't count, but for an end: that's never missed. If
    /// another scene comes just then, that one goes first.
    pub fn look(&mut self, system: &mut dyn System, watched: &Watched) -> Option<Word> {
        if watched.held {
            return None;
        }
        let scenes = &watched.scenes;
        let now = system.clock();
        let last = self.last;
        // What came in that hour doesn't come again.
        if last.is_none_or(|last| !(1..=BACK).contains(&(last.whole() - now.whole()))) {
            self.last = Some(now);
        }
        // Of two that came while the PC was asleep, the later one would be on by now. The first in the list if it's the same time.
        // One that was only chosen since then hasn't come, also if its moment was just now.
        let was = std::mem::replace(&mut self.times, scenes.iter().filter_map(|s| Some((s.id.clone(), s.at?))).collect());
        // Real time goes on while the PC is asleep, so that isn't taken for a clock that was put forward an hour, as in spring.
        let passed = self.seen.replace(Instant::now()).map_or(0, |seen| seen.elapsed().as_secs() as i64 / 60);
        let forward = last.map(|last| now.whole() - last.whole() - passed).filter(|more| (55..=65).contains(more)).unwrap_or(0);
        let came = |at: At| at.came(last?, now, forward);
        let came = scenes.iter().rev().filter_map(|s| Some((came(s.at?).filter(|when| was.get(&s.id).and_then(|at| came(*at)) == Some(*when))?, s)));
        let mut due = came.max_by_key(|(when, _)| *when).map(|(when, s)| Word::Came(s.id.clone(), Some(when)));
        let mut open = HashMap::new();
        for (scene, app) in scenes.iter().filter_map(|s| Some((s, s.starts.as_ref()?))) {
            let key = (scene.id.clone(), app.name.clone());
            let on = system.running(app);
            if on && self.open.get(&key) == Some(&false) {
                due.get_or_insert_with(|| Word::Came(scene.id.clone(), None));
            }
            open.insert(key, on);
        }
        self.open = open;
        due.or_else(|| watched.end.as_ref().filter(|end| end.over(now.whole())).map(|_| Word::Over(now.whole())))
    }
}
