//! Brightness for each monitor, and scenes that dim by themselves, on a made-up PC with a made-up clock.

use scenes::{
    dim::{Dusk, Moment, Night, Timer},
    glow::{Answer, Glow, State, rows},
    keeper::{GAP, Heard, Keeper, Say, hold},
    pretend::{Pretend, World},
    scene::{App, Clock, Kept, Now, Screens},
    switch::{self, Before, Outcome},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("scenes-dim-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// 4 January 2027 and on, at this time.
fn at(pc: &Pretend, day: i64, hour: u16, minute: u16, second: u32) {
    pc.change(|w| (w.clock, w.second) = (Clock::new(2027, 1, 4 + day, hour * 60 + minute), second));
}

fn timer(scene: &str, from: u16, until: u16, fade: u8, all: u8) -> Timer {
    Timer { scene: scene.into(), dusk: Dusk { from: from * 60, until: until * 60, except: Vec::new() }, fade, all, levels: Vec::new() }
}

fn bright(pc: &Pretend) -> [u8; 2] {
    let world = pc.world();
    [world.bright[0].1, world.bright[1].1]
}

fn writes(pc: &Pretend) -> usize {
    pc.world().log.iter().filter(|l| l.starts_with("bright")).count()
}

/// Night dims to 30 and 20, from 21 to 7, in 30 minutes. The monitors are at 80 and 70 by day.
fn kept() -> Kept {
    let mut kept = Kept::default();
    let night = &mut kept.scenes[2];
    (night.bright, night.levels) = (Some(30), vec![("two".into(), 20)]);
    (night.dusk, night.fade, night.screens) = (Some(Dusk::default()), 30, Screens::Both);
    kept
}

/// Lives through this stretch the way the program does, resting as long as it says.
fn live(night: &mut Night, pc: &mut Pretend, timers: &[Timer], from: (i64, u16), hours: i64) {
    let start = Clock::new(2027, 1, 4 + from.0, from.1 * 60);
    let mut since = 0_i64;
    while since <= hours * 3600 {
        let whole = i64::from(start.minute) * 60 + since;
        pc.change(|w| (w.clock, w.second) = (Clock { day: start.day + whole / 86400, minute: (whole % 86400 / 60) as u16 }, (whole % 60) as u32));
        night.step(pc, timers).unwrap();
        since += night.rest(timers, pc.moment()).map_or(i64::MAX / 2, |r| r.as_secs() as i64);
    }
}

fn go(night: &mut Night, pc: &mut Pretend, kept: &Kept, id: &str, slowly: bool) -> (Outcome, Before) {
    let mut before = Before::default();
    let out = night.to_scene(pc, kept.scene(id).unwrap(), kept, slowly, true, &mut |b| { before = b.clone(); Ok(()) }, &mut |_| {}).unwrap();
    (out, before)
}

// ------------------------------------------------------------ each monitor

#[test]
fn a_single_value_from_before_still_counts_for_every_monitor() {
    let folder = folder("old");
    let old = br#"{ "scenes": [ { "bright": 60, "closes": [], "display": true, "id": "work", "look": "Work", "name": "Work", "opens": [], "screens": "Both", "sound": true, "speaker": "Speakers", "volume": 35 } ] }"#;
    std::fs::write(Kept::file(&folder), old).unwrap();
    let mut kept = Kept::load(&folder);
    let scene = &mut kept.scenes[0];
    assert_eq!((scene.level("one"), scene.level("one that comes later")), (Some(60), Some(60)));
    assert_eq!((scene.fade, scene.dusk.clone(), scene.puts, scene.places.len()), (0, None, false, 0), "everything new is off");
    scene.set_level("two", 25);
    assert_eq!((scene.level("one"), scene.level("two")), (Some(60), Some(25)));
    kept.save(&folder).unwrap();
    assert_eq!(Kept::load(&folder), kept);
    // Off is off, and what was chosen is there when it's on again.
    kept.scenes[0].bright = None;
    assert_eq!(kept.scenes[0].level("two"), None);
    assert_eq!(kept.scenes[0].levels, [("two".to_owned(), 25)]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_scene_gives_each_monitor_its_own() {
    let mut pc = Pretend::default();
    let mut kept = kept();
    kept.scenes[2].dusk = None;
    let mut night = Night::default();
    let (out, before) = go(&mut night, &mut pc, &kept, "night", false);
    assert_eq!((out, bright(&pc)), (Outcome::default(), [30, 20]));
    assert!(!night.owes());
    assert_eq!(night.back(&mut pc, None, &before, &kept, &mut |_| {}), Outcome::default());
    assert_eq!(bright(&pc), [80, 70]);
}

#[test]
fn a_monitor_that_is_away_or_locked_keeps_its_value() {
    let mut pc = Pretend::new(World { locked: vec!["two".into()], ..Default::default() });
    let mut kept = kept();
    kept.scenes[2].dusk = None;
    let mut night = Night::default();
    assert_eq!(go(&mut night, &mut pc, &kept, "night", false).0.skipped, ["Side Display didn’t change its brightness"]);
    assert_eq!(bright(&pc), [30, 70]);
    pc.change(|w| (w.locked, w.away) = (Vec::new(), vec!["two".into()]));
    // Not a word about one that isn't there, and its value stays.
    assert_eq!(go(&mut night, &mut pc, &kept, "night", false).0.skipped, Vec::<String>::new());
    assert_eq!(kept.scenes[2].level("two"), Some(20));
    pc.change(|w| w.away.clear());
    go(&mut night, &mut pc, &kept, "night", false);
    assert_eq!(bright(&pc), [30, 20]);
}

#[test]
fn a_row_says_why_a_slider_is_grey() {
    let mut pc = Pretend::default();
    let mut kept = Kept::default();
    assert!(kept.meet(&pc.monitors()) && !kept.meet(&pc.monitors()), "only news is saved");
    let state = |kept: &Kept, pc: &mut Pretend| rows(&kept.monitors, &pc.monitors()).into_iter().map(|r| r.state).collect::<Vec<_>>();
    assert_eq!(state(&kept, &mut pc), [State::Ready(80), State::Ready(70)]);
    pc.change(|w| w.locked = vec!["two".into()]);
    assert_eq!(state(&kept, &mut pc), [State::Ready(80), State::Asleep], "it answered before");
    assert_eq!(state(&Kept::default(), &mut pc), [State::Ready(80), State::Locked]);
    pc.change(|w| w.away = vec!["two".into()]);
    let all = rows(&kept.monitors, &pc.monitors());
    assert_eq!((all[1].name.as_str(), all[1].state), ("Side Display", State::Away));
    assert_eq!(pc.monitors()[0].answer, Answer::Ready(80));
}

#[test]
fn dragging_never_waits_and_only_the_end_counts() {
    let pc = Pretend::new(World { slow: Duration::from_millis(60), ..Default::default() });
    let inside = pc.clone();
    let keeper = Keeper::start(move || Box::new(inside), Arc::default(), |_| {});
    let since = Instant::now();
    for to in 0..=100 {
        keeper.say(Say::Turn("one".into(), to));
    }
    assert!(since.elapsed() < Duration::from_millis(50), "the slider doesn't wait for the monitor");
    while pc.world().waited < GAP && since.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    for to in 0..=100 {
        keeper.say(Say::Turn("one".into(), to));
    }
    keeper.end(Duration::from_secs(5));
    assert_eq!(bright(&pc), [100, 70], "the last one counts, also right before the end");
    assert!(writes(&pc) <= 6, "{:?}", pc.world().log);
    assert!(pc.world().waited >= GAP);
}

// ------------------------------------------------------------ the clock

#[test]
fn a_night_goes_down_stays_and_comes_back() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 20, 59, 59);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), pc.world().reads), ([80, 70], 0), "by day nothing is even asked");
    for (minute, wanted) in [(0, [80, 70]), (15, [55, 45]), (30, [30, 20])] {
        at(&pc, 0, 21, minute, 0);
        night.step(&mut pc, &timers).unwrap();
        assert_eq!(bright(&pc), wanted, "21:{minute}");
    }
    for (hour, minute, wanted) in [(6, 59, [30, 20]), (7, 0, [30, 20]), (7, 15, [55, 45]), (7, 30, [80, 70])] {
        at(&pc, 1, hour, minute, 0);
        night.step(&mut pc, &timers).unwrap();
        assert_eq!(bright(&pc), wanted, "{hour}:{minute}");
    }
    assert!(!night.owes());
}

#[test]
fn a_whole_day_is_smooth_with_few_changes_and_rests_in_between() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    live(&mut night, &mut pc, &timers, (0, 12), 24);
    assert_eq!(bright(&pc), [80, 70]);
    let world = pc.world();
    // Down and up for two monitors.
    assert!(world.reads <= 4 * 45, "{} reads", world.reads);
    let one: Vec<i32> = world.log.iter().filter_map(|l| l.strip_prefix("bright one ")).map(|n| n.parse().unwrap()).collect();
    assert!(one.len() <= 90, "{}", one.len());
    assert!([80].iter().chain(&one).zip(&one).all(|(a, b)| (a - b).abs() <= 3), "never a jump: {one:?}");
    assert!(one.contains(&30));
}

#[test]
fn nothing_wakes_up_for_nothing() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    assert_eq!(night.rest(&[], pc.moment()), None);
    let timers = kept().timers();
    at(&pc, 0, 12, 0, 0);
    assert_eq!(night.rest(&timers, pc.moment()), Some(Duration::from_secs(60)));
    at(&pc, 0, 20, 59, 50);
    assert_eq!(night.rest(&timers, pc.moment()), Some(Duration::from_secs(10)), "right on time");
    at(&pc, 1, 2, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    let reads = pc.world().reads;
    for minute in 1..50 {
        at(&pc, 1, 2, minute, 0);
        night.step(&mut pc, &timers).unwrap();
    }
    assert_eq!(pc.world().reads, reads, "in the middle of the night no monitor is asked");
}

#[test]
fn it_is_right_again_after_sleeping() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 20, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    // Asleep through the evening.
    at(&pc, 0, 23, 40, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 20]);
    // And through the morning.
    at(&pc, 1, 11, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([80, 70], false));
}

#[test]
fn the_day_survives_a_restart() {
    let folder = folder("restart");
    let mut pc = Pretend::default();
    let timers = kept().timers();
    at(&pc, 0, 23, 0, 0);
    let mut night = Night::load(&folder);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(night.began().as_deref(), None, "it began two hours ago");
    drop(night);
    let mut night = Night::load(&folder);
    assert!(night.owes());
    at(&pc, 1, 1, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 20]);
    drop(night);
    let mut night = Night::load(&folder);
    at(&pc, 1, 9, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), Night::load(&folder).owes()), ([80, 70], false));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn if_the_day_cannot_be_written_down_nothing_changes() {
    let folder = folder("full");
    // A folder where the file should go.
    std::fs::create_dir_all(folder.join("night.json").join("x")).unwrap();
    let mut pc = Pretend::default();
    at(&pc, 0, 23, 0, 0);
    assert!(Night::load(&folder).step(&mut pc, &kept().timers()).is_err());
    assert_eq!((bright(&pc), writes(&pc)), ([80, 70], 0));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_change_by_hand_stays_for_the_night() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 21, 15, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [55, 45], "started in the middle, it's where it should be by now");
    at(&pc, 0, 21, 20, 0);
    night.step(&mut pc, &timers).unwrap();
    let was = bright(&pc);
    assert!(was[0] < 80 && was[1] < 70);
    // With the monitor's own buttons.
    pc.change(|w| w.bright[0].1 = 95);
    at(&pc, 0, 21, 21, 0);
    night.step(&mut pc, &timers).unwrap();
    assert!(night.paused());
    for (day, hour) in [(0, 22), (1, 3), (1, 6)] {
        at(&pc, day, hour, 0, 0);
        night.step(&mut pc, &timers).unwrap();
        assert_eq!(bright(&pc), [95, was[1]], "the other one stays as well");
    }
    at(&pc, 1, 7, 45, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.paused()), ([80, 70], false));
    at(&pc, 1, 22, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 20], "and the next night it's back");
}

#[test]
fn a_change_after_the_night_is_for_good() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    for (day, hour, minute) in [(0, 23, 0), (1, 7, 5)] {
        at(&pc, day, hour, minute, 0);
        night.step(&mut pc, &timers).unwrap();
    }
    pc.change(|w| w.bright[0].1 = 100);
    at(&pc, 1, 7, 6, 0);
    night.step(&mut pc, &timers).unwrap();
    at(&pc, 1, 8, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([100, 70], false));
}

#[test]
fn not_now_is_for_this_night_only() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 21, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((night.began().as_deref(), night.began()), (Some("night"), None), "said once");
    at(&pc, 0, 22, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    night.not_now(&mut pc, &timers);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [80, 70]);
    at(&pc, 1, 5, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [80, 70]);
    night.again();
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 20], "after all");
    night.not_now(&mut pc, &timers);
    for (day, hour) in [(1, 6), (1, 12), (1, 23)] {
        at(&pc, day, hour, 0, 0);
        night.step(&mut pc, &timers).unwrap();
    }
    assert_eq!(bright(&pc), [30, 20]);
}

#[test]
fn of_two_the_one_that_started_last_wins() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    // Evening from 18 to 23, and Night from 21 to 7.
    let timers = [timer("evening", 18, 23, 0, 60), timer("night", 21, 7, 0, 30)];
    for (day, hour, wanted) in [(0, 17, 80), (0, 18, 60), (0, 21, 30), (0, 23, 30), (1, 6, 30), (1, 7, 80)] {
        at(&pc, day, hour, 0, 0);
        night.step(&mut pc, &timers).unwrap();
        assert_eq!(bright(&pc)[0], wanted, "{hour}");
    }
    // One inside the other: the longer one goes on after it.
    let timers = [timer("night", 21, 7, 5, 30), timer("film", 22, 23, 5, 10)];
    for (hour, minute, wanted) in [(21, 10, 30), (22, 0, 30), (22, 5, 10), (23, 0, 10), (23, 5, 30)] {
        at(&pc, 1, hour, minute, 0);
        night.step(&mut pc, &timers).unwrap();
        assert_eq!(bright(&pc)[0], wanted, "{hour}:{minute}");
    }
    at(&pc, 2, 8, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [80, 70]);
}

#[test]
fn turning_it_off_brings_the_day_back() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &kept().timers()).unwrap();
    night.step(&mut pc, &[]).unwrap();
    assert_eq!((bright(&pc), night.owes(), night.rest(&[], pc.moment())), ([80, 70], false, None));
}

#[test]
fn a_monitor_that_comes_and_goes_gets_everything_too() {
    let (mut pc, mut night) = (Pretend::new(World { away: vec!["two".into()], ..Default::default() }), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 70]);
    pc.change(|w| w.away.clear());
    at(&pc, 0, 23, 1, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 20]);
    // Switched off in the morning, and on again in the afternoon.
    pc.change(|w| w.away = vec!["two".into()]);
    at(&pc, 1, 8, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([80, 20], true));
    pc.change(|w| w.away.clear());
    at(&pc, 1, 15, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([80, 70], false));
}

#[test]
fn a_monitor_that_does_not_answer_is_asked_less_and_less() {
    let (mut pc, mut night) = (Pretend::new(World { locked: vec!["two".into()], ..Default::default() }), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    let reads = pc.world().reads;
    for minute in 0..240 {
        at(&pc, 1, minute / 60, minute % 60, 0);
        night.step(&mut pc, &timers).unwrap();
    }
    assert!(pc.world().reads - reads < 16, "{}", pc.world().reads - reads);
    assert_eq!(bright(&pc), [30, 70]);
}

#[test]
fn a_monitor_that_rounds_is_not_taken_for_a_hand() {
    let (mut pc, mut night) = (Pretend::new(World { coarse: Some(10), ..Default::default() }), Night::default());
    let timers = kept().timers();
    live(&mut night, &mut pc, &timers, (0, 20), 4);
    assert_eq!((bright(&pc), night.paused()), ([30, 20], false));
}

#[test]
fn a_monitor_that_fails_once_is_told_again() {
    let (mut pc, mut night) = (Pretend::default(), Night::default());
    let timers = kept().timers();
    at(&pc, 0, 23, 0, 0);
    pc.change(|w| w.deaf = 2);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [80, 70]);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.paused()), ([30, 20], false));
}

// ------------------------------------------------------------ together with scenes

#[test]
fn a_scene_that_is_left_out_keeps_the_day() {
    let (mut pc, mut night, mut kept) = (Pretend::default(), Night::default(), kept());
    kept.scenes[2].dusk.as_mut().unwrap().except = vec!["play".into()];
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    let (_, before) = go(&mut night, &mut pc, &kept, "play", false);
    assert_eq!(bright(&pc), [80, 70], "bright while playing");
    at(&pc, 1, 1, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    assert_eq!(bright(&pc), [80, 70]);
    night.back(&mut pc, None, &before, &kept, &mut |_| {});
    assert_eq!(bright(&pc), [30, 20], "and dark again after");
    // Work isn't left out, and has no brightness of its own.
    go(&mut night, &mut pc, &kept, "work", false);
    assert_eq!(bright(&pc), [30, 20]);
}

#[test]
fn a_scene_chosen_at_night_has_its_own_brightness() {
    let (mut pc, mut night, mut kept) = (Pretend::default(), Night::default(), kept());
    kept.scenes[0].bright = Some(90);
    let timers = kept.timers();
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    let (_, before) = go(&mut night, &mut pc, &kept, "play", false);
    assert_eq!(bright(&pc), [90, 90]);
    at(&pc, 1, 1, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [90, 90], "it isn't taken away again");
    night.back(&mut pc, None, &before, &kept, &mut |_| {});
    assert_eq!((bright(&pc), night.paused()), ([30, 20], false));
    at(&pc, 1, 9, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [80, 70], "the morning still knows the day before");

    // Without going back, the scene's own is what stays.
    at(&pc, 1, 23, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    go(&mut night, &mut pc, &kept, "play", false);
    at(&pc, 2, 9, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([90, 90], false));
}

#[test]
fn going_back_after_the_night_does_not_bring_it_back() {
    let (mut pc, mut night, mut kept) = (Pretend::default(), Night::default(), kept());
    kept.scenes[0].bright = Some(90);
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    let (_, before) = go(&mut night, &mut pc, &kept, "play", false);
    at(&pc, 1, 12, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    night.back(&mut pc, None, &before, &kept, &mut |_| {});
    assert_eq!(bright(&pc), [80, 70]);
}

#[test]
fn choosing_the_scene_whose_time_it_is_goes_there_at_once() {
    let (mut pc, mut night, kept) = (Pretend::default(), Night::default(), kept());
    at(&pc, 0, 21, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    at(&pc, 0, 21, 3, 0);
    let (_, before) = go(&mut night, &mut pc, &kept, "night", false);
    assert_eq!(bright(&pc), [30, 20]);
    assert_eq!(before.bright, [("one".to_owned(), 80), ("two".to_owned(), 70)]);
    at(&pc, 1, 9, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    assert_eq!(bright(&pc), [80, 70], "and the morning still comes");
}

#[test]
fn a_scene_that_comes_by_itself_goes_there_slowly() {
    let (mut pc, mut night, mut kept) = (Pretend::default(), Night::default(), kept());
    kept.scenes[2].dusk = None;
    at(&pc, 0, 22, 0, 0);
    let (_, before) = go(&mut night, &mut pc, &kept, "night", true);
    assert_eq!(bright(&pc), [80, 70]);
    assert_eq!(night.rest(&[], pc.moment()), Some(Duration::from_secs(45)));
    at(&pc, 0, 22, 15, 0);
    night.step(&mut pc, &[]).unwrap();
    assert_eq!(bright(&pc), [55, 45]);
    let mut other = night.clone();
    let mut there = Pretend::new(pc.world());
    at(&there, 0, 22, 30, 0);
    other.step(&mut there, &[]).unwrap();
    assert_eq!((bright(&there), other.owes(), other.rest(&[], there.moment())), ([30, 20], false, None));
    // Halfway back again.
    night.back(&mut pc, None, &before, &kept, &mut |_| {});
    assert_eq!((bright(&pc), night.owes()), ([80, 70], false));
    // A hand on the way ends it.
    go(&mut night, &mut pc, &kept, "night", true);
    at(&pc, 0, 22, 25, 0);
    night.step(&mut pc, &[]).unwrap();
    pc.change(|w| w.bright[0].1 = 100);
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &[]).unwrap();
    assert_eq!(bright(&pc), [100, 20]);
}

#[test]
fn a_switch_that_cannot_be_kept_changes_nothing() {
    let (mut pc, mut night, kept) = (Pretend::default(), Night::default(), kept());
    night.active = Some("work".into());
    let failed = night.to_scene(&mut pc, &kept.scenes[2], &kept, false, true, &mut |_| Err("Disk full".into()), &mut |_| {});
    assert_eq!((failed, night.active.as_deref(), pc.world().log.len()), (Err("Disk full".into()), Some("work"), 0));
}

#[test]
fn the_thread_dims_listens_and_brings_the_day_back() {
    let pc = Pretend::default();
    at(&pc, 0, 21, 0, 0);
    let (inside, (send, heard)) = (pc.clone(), mpsc::channel());
    let night = Arc::new(Mutex::new(Night::default()));
    let keeper = Keeper::start(move || Box::new(inside), night.clone(), move |heard| if let Heard::Dims(scene) = heard { send.send(scene).unwrap() });
    keeper.say(Say::Look(kept().timers(), None));
    assert_eq!(heard.recv_timeout(Duration::from_secs(5)).unwrap(), "night");
    at(&pc, 0, 23, 0, 0);
    keeper.say(Say::Look(kept().timers(), None));
    keeper.say(Say::Turn("one".into(), 50));
    let since = Instant::now();
    while !hold(&night).paused() && since.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(bright(&pc)[0], 50, "the slider wins");
    keeper.end(Duration::from_secs(5));
    assert_eq!((bright(&pc), hold(&night).owes()), ([80, 70], false));
}

#[test]
fn files_keep_the_new_options_and_refuse_nonsense() {
    let folder = folder("new");
    let kept = kept();
    kept.save(&folder).unwrap();
    assert_eq!(Kept::load(&folder), kept);
    let text = String::from_utf8(kept.export()).unwrap();
    assert_eq!(Kept::import(text.as_bytes()).unwrap(), kept.scenes);
    let odd = text.replace("\"fade\": 30", "\"fade\": 77").replace("\"until\": 420", "\"until\": 1260");
    let odd = &Kept::import(odd.as_bytes()).unwrap()[2];
    assert_eq!((odd.fade, odd.dusk.clone()), (0, None));
    // The way back from a version before this one.
    std::fs::write(Now::file(&folder), br#"{ "active": "work", "back": { "scene": null, "before": { "sound": null, "volumes": [], "layout": null, "mic": null, "bright": [["\\\\.\\DISPLAY1 0", 55]] } } }"#).unwrap();
    let before = Now::load(&folder).back.unwrap().before;
    assert_eq!((before.bright[0].1, before.windows.len(), before.earlier.days.len()), (55, 0, 0));
    let _ = switch::back(&mut Pretend::default(), &before, &mut |_| {});
    let _ = App::new("Steam", "steam.exe");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_slider_moved_at_night_goes_back_to_the_day_in_the_morning() {
    let (mut pc, mut night, kept) = (Pretend::default(), Night::default(), kept());
    at(&pc, 0, 20, 0, 0);
    // Play has no brightness of its own, and is on when it gets dark.
    let (_, mut before) = go(&mut night, &mut pc, &kept, "play", false);
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    before.fill(&night.note("one", bright(&pc)[0]));
    pc.change(|w| w.bright[0].1 = 60);
    night.by_hand(&mut pc, &kept.timers(), "one", 60);
    let (mut later, mut there) = (night.clone(), Pretend::new(pc.world()));
    night.back(&mut pc, None, &before, &kept, &mut |_| {});
    assert_eq!(bright(&pc), [30, 20], "still night");
    at(&there, 1, 12, 0, 0);
    later.back(&mut there, None, &before, &kept, &mut |_| {});
    assert_eq!(bright(&there), [80, 70]);
}

#[test]
fn the_clock_has_seconds() {
    let mut pc = Pretend::default();
    at(&pc, 0, 1, 2, 3);
    assert_eq!(pc.moment(), Moment { day: pc.world().clock.day, second: 3723 });
}

#[test]
fn the_day_comes_back_after_more_than_a_week_switched_off() {
    let folder = folder("holiday");
    let mut pc = Pretend::default();
    let timers = kept().timers();
    at(&pc, 0, 23, 0, 0);
    Night::load(&folder).step(&mut pc, &timers).unwrap();
    assert_eq!(bright(&pc), [30, 20]);
    // One is gone for good, and isn't waited for.
    pc.change(|w| w.away = vec!["two".into()]);
    at(&pc, 10, 12, 0, 0);
    let mut night = Night::load(&folder);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([80, 20], false));
    std::fs::remove_dir_all(folder).unwrap();
}

#[cfg(windows)]
#[test]
fn the_night_is_known_even_if_its_file_is_busy_for_a_moment() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = folder("busy");
    let mut pc = Pretend::default();
    at(&pc, 0, 23, 0, 0);
    Night::load(&folder).step(&mut pc, &kept().timers()).unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(folder.join("night.json")).unwrap();
    let held = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        drop(held);
    });
    assert!(Night::load(&folder).owes());
    held.join().unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_monitor_that_sleeps_through_a_switch_still_gets_its_brightness() {
    let (mut pc, mut night, mut kept) = (Pretend::default(), Night::default(), kept());
    kept.scenes[0].bright = Some(90);
    let timers = kept.timers();
    at(&pc, 0, 23, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    pc.change(|w| w.locked = vec!["two".into()]);
    let (_, before) = go(&mut night, &mut pc, &kept, "play", false);
    assert_eq!(bright(&pc), [90, 20]);
    let (later, there) = (night.clone(), Pretend::new(pc.world()));
    // Awake again, it has in the morning what the scene wanted, as the other one does.
    pc.change(|w| w.locked.clear());
    at(&pc, 1, 9, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([90, 90], false));
    // Or, if that was undone, what it had by day. Whether it still slept then or not.
    for awake in [false, true] {
        let (mut later, mut there) = (later.clone(), Pretend::new(there.world()));
        there.change(|w| w.locked.retain(|_| !awake));
        later.back(&mut there, None, &before, &kept, &mut |_| {});
        there.change(|w| w.locked.clear());
        for hour in [9, 10] {
            at(&there, 1, hour, 0, 0);
            later.step(&mut there, &timers).unwrap();
        }
        assert_eq!((bright(&there), later.owes()), ([80, 70], false), "{awake}");
    }
}

#[test]
fn a_scene_chosen_in_its_own_time_does_not_wait_for_a_slow_one() {
    let (mut pc, mut night, mut kept) = (Pretend::default(), Night::default(), kept());
    (kept.scenes[1].bright, kept.scenes[1].fade) = (Some(60), 60);
    at(&pc, 0, 20, 50, 0);
    go(&mut night, &mut pc, &kept, "work", true);
    at(&pc, 0, 21, 10, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    assert!(bright(&pc)[0] > 60, "still on its way");
    go(&mut night, &mut pc, &kept, "night", false);
    assert_eq!(bright(&pc), [30, 20]);
    at(&pc, 1, 9, 0, 0);
    night.step(&mut pc, &kept.timers()).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([60, 60], false), "what it was on its way to");
}

/// Shutting down the PC doesn't quit first, so what was chosen has to be in the file by then.
#[test]
fn a_choice_at_night_survives_a_restart() {
    let folder = folder("choice");
    let (mut pc, mut kept) = (Pretend::default(), kept());
    kept.scenes[0].bright = Some(50);
    let timers = kept.timers();
    at(&pc, 0, 22, 0, 0);
    let mut night = Night::load(&folder);
    night.step(&mut pc, &timers).unwrap();
    let (_, before) = go(&mut night, &mut pc, &kept, "play", false);
    // On again that same night it stays, and in the morning it's still what Play has.
    let mut night = Night::load(&folder);
    night.active = Some("play".into());
    for (day, hour) in [(0, 23), (1, 10)] {
        at(&pc, day, hour, 0, 0);
        night.step(&mut pc, &timers).unwrap();
        assert_eq!((bright(&pc), night.paused()), ([50, 50], day == 0));
    }
    // The same after going back at night.
    at(&pc, 0, 23, 0, 0);
    let mut night = Night::load(&folder);
    night.back(&mut pc, None, &before, &kept, &mut |_| {});
    let mut night = Night::load(&folder);
    at(&pc, 1, 10, 0, 0);
    night.step(&mut pc, &timers).unwrap();
    assert_eq!((bright(&pc), night.owes()), ([80, 70], false));
    std::fs::remove_dir_all(folder).unwrap();
}
