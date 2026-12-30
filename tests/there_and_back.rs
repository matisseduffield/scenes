//! Any scene, from any state of the PC, and back: everything it changed is as it was. By hand, at its time, and with dimming in between.

use scenes::{
    dim::{Dusk, Night},
    places::Place,
    pretend::{Pretend, World},
    scene::{Clock, Kept, Look, Scene, Screens, Speaker},
    switch::{Before, Outcome},
};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        (self.0 ^= self.0 << 13, self.0 ^= self.0 >> 7, self.0 ^= self.0 << 17);
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % below
    }

    fn yes(&mut self) -> bool {
        self.roll(2) == 0
    }

    fn part(&mut self) -> u8 {
        self.roll(101) as u8
    }

    fn scene(&mut self, id: &str) -> Scene {
        let mut scene = Scene::new(id, id, Look::Play);
        (scene.sound, scene.volume) = (self.yes(), self.part());
        scene.speaker = if self.yes() { Speaker::Headset } else { Speaker::Speakers };
        (scene.display, scene.screens) = (self.yes(), if self.yes() { Screens::Both } else { Screens::Main });
        scene.mic = self.yes().then(|| ["yeti", "boom"][self.roll(2)].into());
        scene.bright = self.yes().then(|| self.part());
        if self.yes() {
            scene.levels.push((["one", "two"][self.roll(2)].into(), self.part()));
        }
        if self.yes() {
            scene.puts = true;
            for (at, exe) in ["chrome.exe", "spotify.exe"].into_iter().enumerate() {
                let desk = ["one", "two"][self.roll(2)].into();
                scene.places.push(Place { exe: exe.into(), desk, left: 0.1 * at as f64, top: 0.1, wide: 0.5, high: 0.4 + 0.1 * self.roll(4) as f64, big: self.roll(4) == 0, window: None });
            }
        }
        scene
    }
}

/// What a scene can change.
fn all(pc: &Pretend) -> impl PartialEq + std::fmt::Debug + use<> {
    let World { sound, volumes, mic, on, bright, windows, .. } = pc.world();
    let windows: Vec<_> = windows.into_iter().map(|w| (w.window, w.area, w.big)).collect();
    (sound, volumes, mic, on, bright, windows)
}

fn pc(dice: &mut Dice) -> Pretend {
    let pc = Pretend::new(World { windows: Pretend::for_show().world().windows, ..Default::default() });
    pc.change(|w| {
        w.on = 1 + dice.roll(2);
        w.bright.iter_mut().chain(&mut w.volumes).for_each(|(_, now)| *now = dice.part());
        w.clock = Clock::new(2027, 1, 4, 12 * 60);
        // No window can be where no screen is on.
        if w.on == 1 {
            w.windows.retain(|window| window.desk.as_deref() == Some("one"));
        }
        if dice.yes() {
            // The second screen has sound of its own, and takes a moment to wake up.
            let side = scenes::system::Output { id: "side".into(), name: "Side Display".into(), kind: scenes::system::Kind::Monitor, off: false };
            w.outputs.push(side);
            w.volumes.push(("side".into(), dice.part()));
            w.far = Some(("side".into(), if w.on == 1 { dice.roll(4) } else { 0 }));
            w.waking = if w.on == 1 { dice.roll(4) } else { 0 };
            if w.on == 2 && dice.yes() {
                w.sound.main = "side".into();
            }
        }
    });
    pc
}

/// Two scenes, whose speakers are those of the second screen if that has any. Where the sound goes once a screen is off that had it is
/// up to Windows, so a scene that turns it off says something about the sound as well.
fn two(dice: &mut Dice, pc: &Pretend) -> Kept {
    let mut kept = Kept { scenes: vec![dice.scene("a"), dice.scene("b")], ..Kept::default() };
    if pc.world().far.is_some() {
        kept.speakers = Some(["side", "screen"][dice.roll(2)].into());
        kept.scenes.iter_mut().filter(|s| s.display && s.screens == Screens::Main).for_each(|s| s.sound = true);
    }
    kept
}

fn go(night: &mut Night, pc: &mut Pretend, kept: &Kept, id: &str, slowly: bool) -> (Outcome, Before) {
    let mut before = Before::default();
    let out = night.to_scene(pc, kept.scene(id).unwrap(), kept, slowly, true, &mut |b| { before = b.clone(); Ok(()) }, &mut |_| {}).unwrap();
    (out, before)
}

/// So many minutes go by, and the brightness is looked at all along.
fn later(night: &mut Night, pc: &mut Pretend, kept: &Kept, minutes: usize) {
    for _ in 0..minutes {
        pc.change(|w| {
            let whole = w.clock.whole() + 1;
            w.clock = Clock { day: whole.div_euclid(1440), minute: whole.rem_euclid(1440) as u16 };
        });
        night.step(pc, &kept.timers()).unwrap();
    }
}

#[test]
fn any_scene_and_back_by_hand() {
    for start in 1..4000u64 {
        let dice = &mut Dice(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut pc = pc(dice);
        let kept = two(dice, &pc);
        let mut night = Night::default();
        go(&mut night, &mut pc, &kept, "a", false);
        let was = all(&pc);
        let (went, before) = go(&mut night, &mut pc, &kept, "b", false);
        let back = night.back(&mut pc, Some("a"), &before, &kept, &mut |_| {});
        assert_eq!(all(&pc), was, "start {start}: went {went:?}, came back {back:?}, log {:?}, scenes {:#?}", pc.world().log, kept.scenes);
    }
}

#[test]
fn any_scene_at_its_time_until_it_is_over() {
    for start in 1..3000u64 {
        let dice = &mut Dice(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut pc = pc(dice);
        let mut kept = two(dice, &pc);
        // Slowly, and it's there before it's over.
        kept.scenes[1].fade = [0, 5, 30][dice.roll(3)];
        let mut night = Night::default();
        go(&mut night, &mut pc, &kept, "a", false);
        let was = all(&pc);
        let (went, before) = go(&mut night, &mut pc, &kept, "b", true);
        let left = night.left(&mut pc, kept.scene("b").unwrap(), &before);
        later(&mut night, &mut pc, &kept, [2, 10, 40][dice.roll(3)]);
        let back = night.over(&mut pc, Some("a"), &before, &left, &kept, &mut |_| {});
        later(&mut night, &mut pc, &kept, 40);
        assert_eq!(all(&pc), was, "start {start}: went {went:?}, came back {back:?}, log {:?}, scenes {:#?}", pc.world().log, kept.scenes);
    }
}

/// A scene that dims by itself in the evening, others chosen in between, and in the morning the day is back.
#[test]
fn after_any_night_the_day_is_back() {
    for start in 1..1500u64 {
        let dice = &mut Dice(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut pc = pc(dice);
        let mut kept = Kept { scenes: vec![dice.scene("a"), dice.scene("b"), dice.scene("c")], ..Kept::default() };
        // Only the dimming changes the brightness here, and both screens stay on.
        for scene in &mut kept.scenes {
            (scene.bright, scene.display) = (None, false);
        }
        let night = &mut kept.scenes[2];
        (night.bright, night.dusk, night.fade) = (Some(dice.part()), Some(Dusk { from: 13 * 60, until: 15 * 60, except: Vec::new() }), [0, 5, 30][dice.roll(3)]);
        if dice.yes() {
            night.dusk.as_mut().unwrap().except.push("a".into());
        }
        let was = pc.world().bright;
        let mut night = Night::default();
        for _ in 0..5 {
            later(&mut night, &mut pc, &kept, dice.roll(50));
            if dice.yes() {
                let id = ["a", "b"][dice.roll(2)];
                go(&mut night, &mut pc, &kept, id, false);
            }
        }
        later(&mut night, &mut pc, &kept, 260);
        let one = |all: &[(String, u8)]| if pc.world().on == 1 { all[..1].to_vec() } else { all.to_vec() };
        assert_eq!(one(&pc.world().bright), one(&was), "start {start}: log {:?}, scenes {:#?}", pc.world().log, kept.scenes);
    }
}
