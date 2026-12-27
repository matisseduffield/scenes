//! The one thread that talks to monitors outside of a switch: for the sliders and for the night. It sleeps until there's something to
//! do, and whoever moves a slider never waits for a monitor.

use crate::{
    dim::{Night, Timer},
    glow::{level, put_level},
    switch::Before,
    system::System,
};
use std::{
    sync::{Arc, Mutex, MutexGuard, mpsc},
    time::Duration,
};

/// A monitor isn't told more often than this, however fast a slider moves.
pub const GAP: Duration = Duration::from_millis(120);

pub enum Say {
    /// These scenes dim by themselves, and this one is on.
    Look(Vec<Timer>, Option<String>),
    /// A slider moved.
    Turn(String, u8),
    NotNow,
    Again,
    /// Brings the day back and stops. It answers once that's done.
    End(mpsc::Sender<()>),
}

pub enum Heard {
    /// This scene has just begun to dim.
    Dims(String),
    /// How a monitor was right before a slider changed it, while this scene is on.
    Was(Option<String>, Before),
}

pub type Shared = Arc<Mutex<Night>>;

/// Even if whoever had it last fell over: the day still has to come back.
pub fn hold(night: &Shared) -> MutexGuard<'_, Night> {
    night.lock().unwrap_or_else(|broken| broken.into_inner())
}

pub struct Keeper(mpsc::Sender<Say>);

impl Keeper {
    pub fn start(system: impl FnOnce() -> Box<dyn System> + Send + 'static, night: Shared, tell: impl Fn(Heard) + Send + 'static) -> Self {
        let (send, news) = mpsc::channel();
        std::thread::spawn(move || run(&mut *system(), &night, &news, &tell));
        Self(send)
    }

    /// Never waits.
    pub fn say(&self, what: Say) {
        let _ = self.0.send(what);
    }

    /// Waits for the day to come back, but not longer than this.
    pub fn end(&self, long: Duration) {
        let (send, done) = mpsc::channel();
        self.say(Say::End(send));
        let _ = done.recv_timeout(long);
    }
}

fn run(system: &mut dyn System, night: &Shared, news: &mpsc::Receiver<Say>, tell: &dyn Fn(Heard)) {
    let mut timers = Vec::new();
    // Those that were asked how they are since the last news of what's on.
    let mut noted: Vec<String> = Vec::new();
    loop {
        let rest = {
            let now = system.moment();
            hold(night).rest(&timers, now)
        };
        let first = match rest {
            Some(long) => news.recv_timeout(long),
            None => news.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        let first = match first {
            Ok(one) => Some(one),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        // Of a slider that moved on in the meantime, only where it is now counts.
        let (mut turns, mut end) = (Vec::new(), None);
        let mut night = hold(night);
        for one in first.into_iter().chain(news.try_iter()) {
            match one {
                Say::Look(now, active) => {
                    timers = now;
                    noted.clear();
                    night.active = active;
                }
                Say::Turn(id, to) => put_level(&mut turns, &id, to),
                Say::NotNow => night.not_now(system, &timers),
                Say::Again => night.again(),
                Say::End(done) => end = Some(done),
            }
        }
        let turned = !turns.is_empty();
        if turns.iter().any(|(id, _)| !noted.contains(id)) {
            let read = system.brightness();
            for (id, _) in &turns {
                if let Some(bright) = level(&read, id).filter(|_| !noted.contains(id)) {
                    tell(Heard::Was(night.active.clone(), night.note(id, bright)));
                    noted.push(id.clone());
                }
            }
        }
        for (id, to) in turns {
            if system.set_brightness(&id, to).is_ok() {
                night.by_hand(system, &timers, &id, to);
            }
        }
        if let Some(done) = end {
            night.end(system);
            let _ = done.send(());
            return;
        }
        // If it can't be written down it isn't done, and the next look tries again.
        let _ = night.step(system, &timers);
        let began = night.began();
        drop(night);
        if let Some(scene) = began {
            tell(Heard::Dims(scene));
        }
        if turned {
            system.wait(GAP);
        }
    }
}
