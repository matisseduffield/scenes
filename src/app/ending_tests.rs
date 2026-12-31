//! Scenes with an end: from the time they come until everything is as it was.

use super::tests::{Screen, soon};
use super::*;
use scenes::scene::{At, Clock};

const DAILY: u8 = 0x7F;

/// Monday the fifth is day nought.
pub fn time(screen: &Screen, day: i64, hour: u16, minute: u16) {
    let first = Clock::new(2026, 1, 5, 0).day;
    screen.pc.change(|w| w.clock = Clock { day: first + day, minute: hour * 60 + minute });
}

pub fn at(from: u16, until: impl Into<Option<u16>>) -> Option<At> {
    Some(At { minute: from * 60, days: DAILY, until: until.into().map(|hour| hour * 60) })
}

/// The watcher looks once more, now.
pub fn look(screen: &mut Screen) {
    for _ in 0..3 {
        screen.app.watch();
        std::thread::sleep(Duration::from_millis(40));
        screen.settle();
    }
}

pub fn on(screen: &Screen) -> Option<&str> {
    screen.app.now.active.as_deref()
}

/// Nothing is opened or closed that would get in the way.
pub fn quiet(screen: &mut Screen) {
    for scene in &mut screen.app.kept.scenes {
        (scene.opens, scene.closes) = (Vec::new(), Vec::new());
    }
    screen.app.kept.ask = false;
}

/// With Night from ten until seven, at nine in the evening.
fn evening() -> Screen {
    let mut screen = Screen::new(1.0);
    quiet(&mut screen);
    screen.app.kept.scenes[2].at = at(22, 7);
    time(&screen, 0, 21, 0);
    screen.app.keep();
    look(&mut screen);
    screen
}

/// What a scene changes, as it is now.
pub fn all(screen: &Screen) -> (String, Vec<(String, u8)>, usize, Vec<(String, u8)>) {
    let world = screen.pc.world();
    (world.sound.main, world.volumes, world.on, world.bright)
}

#[test]
fn a_scene_goes_by_itself_past_midnight_and_all_is_as_it_was() {
    let mut screen = evening();
    screen.app.kept.tell = true;
    screen.app.kept.scenes[2].bright = Some(20);
    screen.app.switch_to("work");
    screen.settle();
    let was = all(&screen);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    assert_ne!(all(&screen), was);
    for (day, hour, minute) in [(0, 23, 59), (1, 0, 0), (1, 6, 59)] {
        time(&screen, day, hour, minute);
        look(&mut screen);
        assert_eq!(on(&screen), Some("night"), "{day} {hour}:{minute}");
    }
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was));
    assert_eq!(screen.log().last().unwrap(), "message Night is over: Back to Work");
    assert_eq!((&screen.app.now.back, &screen.app.now.timed), (&None, &None));
    assert_eq!(Now::load(&screen.folder), screen.app.now);
    // And the same again in the evening.
    time(&screen, 1, 21, 59);
    look(&mut screen);
    time(&screen, 1, 22, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
}

#[test]
fn without_an_end_it_stays() {
    let mut screen = evening();
    screen.app.kept.scenes[2].at = at(22, None);
    screen.app.keep();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    for day in 1..4 {
        time(&screen, day, 7, 0);
        look(&mut screen);
        assert_eq!(on(&screen), Some("night"));
    }
}

#[test]
fn whatever_is_done_by_hand_ends_that() {
    // Another scene, the same one once more, and going back.
    for (press, stays) in [("play", Some("play")), ("night", Some("night")), ("", None)] {
        let mut screen = evening();
        time(&screen, 0, 22, 0);
        look(&mut screen);
        assert_eq!(screen.app.now.ends().unwrap().0, "night");
        if press.is_empty() { screen.app.go_back() } else { screen.app.switch_to(press) }
        screen.settle();
        let was = all(&screen);
        time(&screen, 1, 7, 0);
        look(&mut screen);
        assert_eq!((on(&screen), all(&screen)), (stays, was), "{press}");
    }
    // One that was on before its time was chosen by hand too.
    let mut screen = evening();
    screen.app.switch_to("night");
    screen.settle();
    for (day, hour) in [(0, 22), (1, 7)] {
        time(&screen, day, hour, 0);
        look(&mut screen);
        assert_eq!(on(&screen), Some("night"));
    }
}

#[test]
fn what_was_changed_by_hand_stays_and_the_rest_goes_back() {
    let start = |change: fn(&mut scenes::pretend::World)| {
        let mut screen = evening();
        screen.app.kept.scenes[2].bright = Some(20);
        screen.app.kept.scenes[2].mic = Some("boom".into());
        screen.app.keep();
        let was = screen.pc.world();
        time(&screen, 0, 22, 0);
        look(&mut screen);
        let night = screen.pc.world();
        assert_eq!((night.sound.main.as_str(), night.on, night.mic.main.as_str()), ("game", 1, "boom"));
        screen.pc.change(change);
        time(&screen, 1, 7, 0);
        look(&mut screen);
        assert_eq!(on(&screen), None);
        (was, screen.pc.world())
    };
    let volume = |world: &scenes::pretend::World, id: &str| world.volumes.iter().find(|(v, _)| v == id).unwrap().1;
    let (was, now) = start(|w| w.volumes[1].1 = 60);
    assert_eq!((volume(&now, "game"), &now.sound, now.on, &now.mic, &now.bright), (60, &was.sound, 2, &was.mic, &was.bright));
    let (was, now) = start(|w| w.sound = scenes::system::Sound { main: "screen".into(), calls: "screen".into() });
    assert_eq!((now.sound.main.as_str(), volume(&now, "game"), now.on, &now.mic), ("screen", volume(&was, "game"), 2, &was.mic));
    let (was, now) = start(|w| w.mic = scenes::system::Sound { main: "yeti2".into(), calls: "yeti2".into() });
    assert_eq!((now.mic.main.as_str(), &now.sound), ("yeti2", &was.sound));
    let (was, now) = start(|w| w.on = 2);
    assert_eq!((now.on, &now.sound), (2, &was.sound));
    let (was, now) = start(|w| w.bright[0].1 = 55);
    assert_eq!((now.bright[0].1, now.bright[1].1), (55, was.bright[1].1));
}

#[test]
fn a_window_that_was_moved_by_hand_stays_there() {
    use scenes::places::{Area, Open};
    let window = |window: isize, exe: &str| Open { window, exe: exe.into(), area: Area::new(100, 100, 800, 600), desk: Some("one".into()), big: false, small: false, sizes: true, fixed: None };
    let mut screen = evening();
    screen.pc.change(|w| w.windows = vec![window(1, "chrome.exe"), window(2, "slack.exe")]);
    let places = scenes::places::save(&mut screen.pc.clone(), &[]).0;
    let night = &mut screen.app.kept.scenes[2];
    (night.puts, night.display) = (true, false);
    night.places = places.into_iter().map(|p| Place { left: 0.5, ..p }).collect();
    screen.app.keep();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    assert!(screen.pc.world().windows.iter().all(|w| w.area.left == 1280));
    screen.pc.change(|w| w.windows[1].area = Area::new(300, 200, 800, 600));
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!(screen.pc.world().windows.iter().map(|w| w.area.left).collect::<Vec<_>>(), [100, 300]);
}

#[test]
fn an_end_that_came_while_the_pc_was_off_is_made_up_for() {
    let mut screen = evening();
    let was = all(&screen);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    // Asleep until long after, or started again. Windows' own numbers for the screens are others then.
    time(&screen, 1, 13, 20);
    screen.pc.change(|w| w.start += 1);
    screen.app.now = Now::load(&screen.folder);
    screen.app.kept = Kept::load(&screen.folder);
    screen.app.watcher = None;
    screen.app.listen();
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (None, was));
}

#[test]
fn a_pc_that_wakes_when_its_time_has_come_again_leaves_the_scene_on() {
    let mut screen = evening();
    let was = all(&screen);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    screen.pc.change(|w| w.log.clear());
    time(&screen, 1, 23, 30);
    look(&mut screen);
    assert_eq!((on(&screen), screen.log().len()), (Some("night"), 0));
    time(&screen, 2, 7, 0);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (None, was));
}

/// Play from `first`, then Night from `second`, and what's on at every hour in between.
fn two(first: (u16, u16), second: (u16, u16), hours: impl Iterator<Item = i64>) -> Vec<(i64, Option<String>)> {
    let mut screen = evening();
    (screen.app.kept.scenes[0].at, screen.app.kept.scenes[2].at) = (at(first.0, first.1), at(second.0, second.1));
    screen.app.kept.scenes[0].bright = Some(90);
    screen.app.kept.scenes[2].bright = Some(20);
    screen.app.switch_to("work");
    screen.settle();
    let was = all(&screen);
    let mut seen: Vec<(i64, Option<String>)> = Vec::new();
    for hour in hours {
        time(&screen, hour / 24, (hour % 24) as u16, 0);
        look(&mut screen);
        if seen.last().is_none_or(|(_, last)| last.as_deref() != on(&screen)) {
            seen.push((hour, on(&screen).map(str::to_owned)));
        }
    }
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was), "in the end all is as it was");
    seen
}

#[test]
fn of_two_that_overlap_the_later_one_counts_and_neither_comes_back_from_the_dead() {
    let list = |all: &[(i64, &str)]| all.iter().map(|(hour, id)| (*hour, Some((*id).to_owned()))).collect::<Vec<_>>();
    // Play is over during Night, so Night doesn't lead back to it.
    assert_eq!(two((20, 23), (22, 7), 19..33), list(&[(19, "work"), (20, "play"), (22, "night"), (31, "work")]));
    // Play is still going on after Night.
    assert_eq!(two((20, 9), (22, 7), 19..35), list(&[(19, "work"), (20, "play"), (22, "night"), (31, "play"), (33, "work")]));
    // One after the other.
    assert_eq!(two((20, 22), (22, 7), 19..33), list(&[(19, "work"), (20, "play"), (22, "night"), (31, "work")]));
    // Both over at once.
    assert_eq!(two((20, 7), (22, 7), 19..33), list(&[(19, "work"), (20, "play"), (22, "night"), (31, "work")]));
}

#[test]
fn scenes_that_take_turns_every_day_do_not_pile_up() {
    let mut screen = evening();
    screen.app.kept.scenes[1].at = at(7, None);
    screen.app.keep();
    for day in 0..6 {
        for (hour, id) in [(6, None), (7, Some("work")), (21, None), (22, Some("night"))] {
            time(&screen, day, hour, 0);
            look(&mut screen);
            if id.is_some() {
                assert_eq!(on(&screen), id);
            }
        }
        assert!(screen.app.now.timed.as_ref().unwrap().under.is_none());
    }
}

#[test]
fn an_end_chosen_while_the_scene_is_on_counts_from_then() {
    let mut screen = evening();
    screen.app.kept.scenes[2].at = at(22, None);
    screen.app.keep();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    time(&screen, 0, 23, 30);
    // Already past, so it means tomorrow.
    screen.app.kept.scenes[2].at = Some(At { until: Some(23 * 60), ..at(22, None).unwrap() });
    screen.app.keep();
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    screen.app.kept.scenes[2].at = at(22, 1);
    screen.app.keep();
    time(&screen, 1, 0, 59);
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    // Taken away and chosen again.
    screen.app.kept.scenes[2].at = at(22, None);
    screen.app.keep();
    time(&screen, 1, 1, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    screen.app.kept.scenes[2].at = at(22, 2);
    screen.app.keep();
    time(&screen, 1, 2, 0);
    look(&mut screen);
    assert_eq!(on(&screen), None);
}

#[test]
fn a_scene_that_is_taken_away_takes_its_end_along_and_undo_brings_it_back() {
    let mut screen = evening();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    let was = screen.app.now.clone();
    let left: Vec<Scene> = screen.app.kept.scenes[..2].to_vec();
    screen.app.replace(left, "Night removed");
    assert_eq!((on(&screen), &screen.app.now.timed), (None, &None));
    screen.app.undo();
    assert_eq!(screen.app.now, was);
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!(on(&screen), None);
    // The one it leads to went.
    let mut screen = evening();
    screen.app.switch_to("work");
    screen.settle();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    let left: Vec<Scene> = screen.app.kept.scenes.iter().filter(|s| s.id != "work").cloned().collect();
    screen.app.replace(left, "Work removed");
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!((on(&screen), screen.pc.world().on), (None, 2));
}

#[test]
fn an_end_waits_for_a_switch_that_is_going_on() {
    let mut screen = evening();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    time(&screen, 1, 7, 0);
    screen.hold("night", Step::Sound);
    let now = screen.pc.world().clock.whole();
    screen.app.ended(now);
    assert!(screen.app.run.as_ref().unwrap().over.is_none());
    screen.app.run = None;
    look(&mut screen);
    assert_eq!(on(&screen), None);
}

#[test]
fn a_slow_fade_goes_back_and_a_clock_that_dims_goes_on() {
    // Halfway through its fade.
    let mut screen = evening();
    let was = all(&screen);
    (screen.app.kept.scenes[2].bright, screen.app.kept.scenes[2].fade) = (Some(20), 60);
    screen.app.kept.scenes[2].at = Some(At { until: Some(22 * 60 + 30), ..at(22, None).unwrap() });
    screen.app.keep();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    time(&screen, 0, 22, 30);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (None, was));
    // It dims by itself until eight, an hour longer than it's on.
    let mut screen = evening();
    let was = all(&screen);
    screen.app.kept.scenes[2].bright = Some(20);
    screen.app.kept.scenes[2].dusk = Some(scenes::dim::Dusk { from: 21 * 60 + 30, until: 8 * 60, except: Vec::new() });
    screen.app.keep();
    let bright = |screen: &Screen| screen.pc.world().bright[0].1;
    // The clock was first, as it is every evening. On a busy PC the scene could get ahead of it here.
    time(&screen, 0, 21, 45);
    screen.app.tend();
    soon(&mut screen, "the evening", |s| bright(s) == 20);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!(on(&screen), None);
    soon(&mut screen, "the clock's own dimming", |s| bright(s) == 20);
    time(&screen, 1, 8, 0);
    look(&mut screen);
    screen.app.tend();
    soon(&mut screen, "the day", |s| all(s) == was);
}

#[test]
fn the_end_is_added_typed_and_taken_away_on_its_line() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    screen.scroll_down();
    screen.press("At a set time");
    screen.wait(0.6);
    let kept = |screen: &Screen| Kept::load(&screen.folder).scene("night").unwrap().at.unwrap();
    assert_eq!(kept(&screen).until, None);
    screen.press("End");
    assert_eq!(kept(&screen).until, Some(7 * 60));
    assert!(screen.has("7:00") && !screen.has("End"));
    let write = |screen: &mut Screen, old: &str, new: &str| {
        screen.press(old);
        screen.select_all();
        screen.write(new);
        screen.key(Key::Enter);
    };
    write(&mut screen, "7:00", "6:30 am");
    assert_eq!((kept(&screen).minute, kept(&screen).until), (1320, Some(390)));
    // Not a time, and the same as the start.
    write(&mut screen, "6:30", "late");
    assert_eq!(kept(&screen).until, Some(390));
    write(&mut screen, "6:30", "22");
    assert!(screen.has("Those are the same"));
    write(&mut screen, "22:00", "6:30");
    assert_eq!((kept(&screen).minute, kept(&screen).until), (1320, Some(390)));
    // From one straight to the other, both count.
    screen.press("22:00");
    screen.select_all();
    screen.write("21");
    screen.press("6:30");
    screen.select_all();
    screen.write("8");
    screen.press("M");
    assert_eq!(kept(&screen), At { minute: 1260, days: 0x7E, until: Some(480) });
    // Thrown away with Escape, and the cross takes the end away.
    screen.press("8:00");
    screen.select_all();
    screen.write("9");
    screen.key(Key::Escape);
    assert_eq!(kept(&screen).until, Some(480));
    let cross = screen.place("8:00") + vec2(47.0, 0.0);
    screen.click(cross);
    assert_eq!(kept(&screen).until, None);
    assert!(screen.has("End") && !screen.has("8:00"));
    screen.press("End");
    assert_eq!(kept(&screen).until, Some(360));
    // Still being typed when its page goes.
    screen.press("6:00");
    screen.select_all();
    screen.write("5:45");
    screen.press("General");
    assert_eq!(kept(&screen).until, Some(345));
}

#[test]
fn the_card_says_until_when() {
    let mut screen = evening();
    time(&screen, 0, 22, 0);
    look(&mut screen);
    screen.open(false);
    assert!(screen.has("until 7:00"), "{:?}", screen.words());
    screen.press("Play");
    screen.settle();
    assert!(!screen.has("until 7:00"));
}

#[test]
fn files_from_before_there_were_ends_are_read_and_bad_ends_are_left_out() {
    let old = r#"{"app":"Scenes","version":1,"scenes":[]}"#;
    assert!(Kept::import(old.as_bytes()).is_err());
    let mut kept = Kept::default();
    kept.scenes[2].at = at(22, 7);
    let text = String::from_utf8(kept.export()).unwrap();
    for (now, until) in [("\"until\": 420", Some(420)), ("\"until\": null", None), ("\"until\": 1320", None), ("\"until\": 5000", None)] {
        let read = Kept::import(text.replace("\"until\": 420", now).as_bytes()).unwrap();
        assert_eq!(read[2].at, Some(At { until, ..at(22, 7).unwrap() }), "{now}");
    }
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["scenes"][2]["at"].as_object_mut().unwrap().remove("until");
    assert_eq!(Kept::import(value.to_string().as_bytes()).unwrap()[2].at, at(22, None));
    let folder = Screen::new(1.0).folder.clone();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(Now::file(&folder), r#"{"active":"night","back":null}"#).unwrap();
    assert_eq!(Now::load(&folder), Now { active: Some("night".into()), back: None, timed: None });
    let _ = std::fs::remove_dir_all(folder);
}
