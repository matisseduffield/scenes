//! Scenes that come by themselves: at a time, or when an app starts.

use crate::{
    scene::{Clock, Scene},
    system::System,
};
use std::{collections::HashMap, time::Duration};

#[derive(Default)]
pub struct Watcher {
    last: Option<Clock>,
    /// Whether each app was open when it was last looked at.
    open: HashMap<(String, String), bool>,
}

/// How long to rest between two looks. None if there's nothing to look for.
pub fn rest(scenes: &[Scene]) -> Option<Duration> {
    if scenes.iter().any(|s| s.starts.is_some()) {
        Some(Duration::from_secs(5))
    } else {
        scenes.iter().any(Scene::watches).then_some(Duration::from_secs(30))
    }
}

impl Watcher {
    /// The scene whose moment has come. What was already so at the first look doesn't count.
    pub fn look(&mut self, system: &mut dyn System, scenes: &[Scene]) -> Option<String> {
        let now = system.clock();
        let last = self.last.replace(now);
        let mut due = scenes.iter().find(|s| s.at.zip(last).is_some_and(|(at, last)| at.due(last, now))).map(|s| s.id.clone());
        let mut open = HashMap::new();
        for (scene, app) in scenes.iter().filter_map(|s| Some((s, s.starts.as_ref()?))) {
            let key = (scene.id.clone(), app.name.clone());
            let on = system.running(app);
            if on && self.open.get(&key) == Some(&false) {
                due.get_or_insert_with(|| scene.id.clone());
            }
            open.insert(key, on);
        }
        self.open = open;
        due
    }
}
