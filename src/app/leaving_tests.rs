//! Scenes that go once the app they came with is closed.

use super::ending_tests::{all, at, look, on, quiet, time};
use super::tests::Screen;
use super::*;

const GAME: &str = "Star Drift";

fn game() -> scene::App {
    scenes::steam::app(3, GAME)
}

fn opens(screen: &mut Screen, name: &str) {
    screen.pc.change(|w| w.open.push(name.into()));
    look(screen);
}

fn closes(screen: &mut Screen, name: &str) {
    screen.pc.change(|w| w.open.retain(|open| open != name));
    look(screen);
}

/// Work is on, at nine in the evening, and Play comes and goes with a game.
fn evening() -> Screen {
    let mut screen = Screen::new(1.0);
    quiet(&mut screen);
    screen.pc.change(|w| w.open.clear());
    let play = &mut screen.app.kept.scenes[0];
    (play.starts, play.leaves, play.bright) = (Some(game()), true, Some(90));
    time(&screen, 0, 21, 0);
    screen.app.keep();
    screen.app.switch_to("work");
    screen.settle();
    look(&mut screen);
    screen
}

#[test]
fn a_scene_goes_with_its_game_and_all_is_as_it_was() {
    let mut screen = evening();
    screen.app.kept.tell = true;
    let was = all(&screen);
    for _ in 0..3 {
        opens(&mut screen, GAME);
        assert_eq!(on(&screen), Some("play"));
        assert_ne!(all(&screen), was);
        // The clock has nothing to do with it.
        time(&screen, 4, 3, 0);
        look(&mut screen);
        assert_eq!(on(&screen), Some("play"));
        closes(&mut screen, GAME);
        assert_eq!((on(&screen), all(&screen)), (Some("work"), was.clone()));
        assert_eq!(screen.log().last().unwrap(), "message Play is over: Back to Work");
        assert_eq!((&screen.app.now.back, &screen.app.now.timed), (&None, &None));
        assert_eq!(Now::load(&screen.folder), screen.app.now);
    }
}

#[test]
fn without_that_switch_it_stays_and_the_switch_counts_at_once() {
    let mut screen = evening();
    screen.app.kept.scenes[0].leaves = false;
    screen.app.keep();
    opens(&mut screen, GAME);
    closes(&mut screen, GAME);
    assert_eq!(on(&screen), Some("play"));
    // Chosen while the game is on, and taken back again.
    for leaves in [true, false] {
        screen.app.switch_to("work");
        screen.settle();
        screen.app.kept.scenes[0].leaves = !leaves;
        screen.app.keep();
        opens(&mut screen, GAME);
        screen.app.kept.scenes[0].leaves = leaves;
        screen.app.keep();
        closes(&mut screen, GAME);
        assert_eq!(on(&screen), Some(if leaves { "work" } else { "play" }));
    }
}

#[test]
fn whatever_is_done_by_hand_ends_that() {
    for (press, stays) in [("night", "night"), ("play", "play"), ("", "work")] {
        let mut screen = evening();
        opens(&mut screen, GAME);
        assert_eq!(screen.app.now.goes_with().unwrap(), ("play", &game()));
        if press.is_empty() { screen.app.go_back() } else { screen.app.switch_to(press) }
        screen.settle();
        let was = all(&screen);
        closes(&mut screen, GAME);
        assert_eq!((on(&screen), all(&screen)), (Some(stays), was), "{press}");
    }
    // It was on already, by hand.
    let mut screen = evening();
    screen.app.switch_to("play");
    screen.settle();
    opens(&mut screen, GAME);
    closes(&mut screen, GAME);
    assert_eq!(on(&screen), Some("play"));
}

#[test]
fn what_was_changed_by_hand_stays() {
    let mut screen = evening();
    let was = screen.pc.world();
    opens(&mut screen, GAME);
    screen.pc.change(|w| w.bright[0].1 = 55);
    closes(&mut screen, GAME);
    let now = screen.pc.world();
    assert_eq!((on(&screen), now.bright[0].1, &now.sound, &now.volumes), (Some("work"), 55, &was.sound, &was.volumes));
}

#[test]
fn a_game_that_closed_while_the_pc_was_off_is_made_up_for() {
    let mut screen = evening();
    let was = all(&screen);
    opens(&mut screen, GAME);
    screen.pc.change(|w| (w.open, w.start) = (Vec::new(), w.start + 1));
    screen.app.now = Now::load(&screen.folder);
    screen.app.kept = Kept::load(&screen.folder);
    screen.app.watcher = None;
    screen.app.listen();
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was));
}

#[test]
fn a_scene_that_came_over_it_stays_and_leads_past_it() {
    // Night comes at ten, until seven.
    let late = || {
        let mut screen = evening();
        screen.app.kept.scenes[2].at = at(22, 7);
        screen.app.kept.scenes[2].bright = Some(20);
        screen.app.keep();
        let was = all(&screen);
        opens(&mut screen, GAME);
        let play = all(&screen);
        look(&mut screen);
        time(&screen, 0, 22, 0);
        look(&mut screen);
        assert_eq!(on(&screen), Some("night"));
        (screen, was, play)
    };
    // Closed during the night.
    let (mut screen, was, _) = late();
    closes(&mut screen, GAME);
    assert_eq!((on(&screen), &screen.app.now.timed.as_ref().unwrap().under), (Some("night"), &None));
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was));
    // Still going in the morning.
    let (mut screen, was, play) = late();
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (Some("play"), play));
    closes(&mut screen, GAME);
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was));
    // Closed, and opened again before the night is over: Play once more, then Night, then Work.
    let (mut screen, was, _) = late();
    for _ in 0..3 {
        closes(&mut screen, GAME);
        assert_eq!(on(&screen), Some("night"));
        opens(&mut screen, GAME);
        assert_eq!(on(&screen), Some("play"));
        let timed = screen.app.now.timed.as_ref().unwrap();
        assert!(timed.under.as_ref().unwrap().under.is_none(), "they don't pile up");
    }
    // The night ends unseen.
    time(&screen, 1, 8, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("play"));
    closes(&mut screen, GAME);
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was));
}

#[test]
fn two_games_and_two_scenes_find_their_way_home() {
    let mut screen = evening();
    let night = &mut screen.app.kept.scenes[2];
    (night.starts, night.leaves, night.bright) = (Some(scenes::steam::app(2, "Paper Rally")), true, Some(20));
    screen.app.keep();
    look(&mut screen);
    let was = all(&screen);
    for first in [GAME, "Paper Rally"] {
        opens(&mut screen, GAME);
        opens(&mut screen, "Paper Rally");
        assert_eq!(on(&screen), Some("night"));
        closes(&mut screen, first);
        assert_eq!(on(&screen), Some(if first == GAME { "night" } else { "play" }));
        closes(&mut screen, if first == GAME { "Paper Rally" } else { GAME });
        assert_eq!((on(&screen), all(&screen)), (Some("work"), was.clone()), "{first} first");
    }
}

#[test]
fn if_it_is_its_time_as_well_it_stays_until_that_is_over() {
    // Its time comes during the game.
    let mut screen = evening();
    screen.app.kept.scenes[0].at = at(22, 23);
    screen.app.keep();
    let was = all(&screen);
    opens(&mut screen, GAME);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    closes(&mut screen, GAME);
    assert_eq!((on(&screen), screen.app.now.ends().map(|(id, _)| id)), (Some("play"), Some("play")));
    time(&screen, 0, 23, 0);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (Some("work"), was));
    // The game began in the middle of its time.
    let mut screen = evening();
    screen.app.kept.scenes[0].at = at(20, 23);
    screen.app.keep();
    opens(&mut screen, GAME);
    closes(&mut screen, GAME);
    assert_eq!(on(&screen), Some("play"));
    time(&screen, 0, 23, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("work"));
    // A time without an end means that it stays.
    let mut screen = evening();
    screen.app.kept.scenes[0].at = at(22, None);
    screen.app.keep();
    opens(&mut screen, GAME);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    closes(&mut screen, GAME);
    assert_eq!(on(&screen), Some("play"));
}

#[test]
fn the_end_waits_for_a_switch_that_is_going_on() {
    let mut screen = evening();
    opens(&mut screen, GAME);
    screen.hold("night", Step::Sound);
    let now = screen.pc.world().clock.whole();
    screen.app.closed(&[game()], now);
    assert!(screen.app.run.as_ref().unwrap().over.is_none());
    screen.app.run = None;
    // Said about another app, or once too often, it does nothing.
    let was = screen.app.now.clone();
    screen.app.closed(&[scene::App::new("Steam", "steam.exe")], now);
    assert!(screen.app.run.is_none() && screen.app.now == was);
    closes(&mut screen, GAME);
    assert_eq!(on(&screen), Some("work"));
    screen.app.closed(&[game()], now);
    assert!(screen.app.run.is_none());
}

#[test]
fn a_game_is_picked_and_the_switch_comes_with_it() {
    let mut screen = Screen::new(1.0);
    let kept = |screen: &Screen| {
        let scene = Kept::load(&screen.folder).scene("night").unwrap().clone();
        (scene.starts.map(|app| app.name), scene.leaves)
    };
    screen.settings(Screen::scene("night"));
    screen.scroll_down();
    assert!(!screen.has("Go back when it closes"));
    let pick = |screen: &mut Screen, name: &str| {
        screen.press("When an app starts");
        screen.settle();
        screen.write(&name[..4].to_lowercase());
        screen.press(name);
        screen.key(Key::Escape);
        screen.settle();
    };
    pick(&mut screen, GAME);
    // Right there, without looking for it.
    assert!(screen.has(GAME) && screen.has("Go back when it closes"), "{:?}", screen.words());
    assert!(screen.place("Go back when it closes").y < SETTINGS.y - 14.0);
    assert_eq!(kept(&screen), (Some(GAME.into()), true));
    screen.press("Go back when it closes");
    assert_eq!(kept(&screen), (Some(GAME.into()), false));
    // Another one stays how that was left.
    pick(&mut screen, "Netflix");
    assert_eq!(kept(&screen), (Some("Netflix".into()), false));
    screen.press("Go back when it closes");
    pick(&mut screen, "Paper Rally");
    assert_eq!(kept(&screen), (Some("Paper Rally".into()), true));
    // Pressed once more it's none.
    pick(&mut screen, "Paper Rally");
    assert_eq!(kept(&screen), (None, false));
    assert!(!screen.has("Go back when it closes"));
    // Games are only there for this.
    screen.scroll_up();
    screen.app.pick_to_open();
    screen.settle();
    screen.write("star");
    assert!(screen.has("Nothing found"));
}

/// Two that begin the same are only told apart by their ends.
#[test]
fn a_long_name_goes_by_while_it_is_pointed_at() {
    const LONG: &str = "The Lantern Keeper 4: Old Harbour";
    let mut screen = Screen::new(1.0);
    screen.pc.change(|w| w.games.extend([LONG.into(), "The Lantern Keeper Two".into()]));
    screen.settings(Screen::scene("night"));
    screen.scroll_down();
    screen.press("When an app starts");
    screen.settle();
    screen.write("lantern");
    let shown = |screen: &Screen, name: &str| screen.texts.iter().find(|(t, _)| t == name).unwrap().1;
    let ink = |screen: &mut Screen| {
        // The first and last letters are at these edges, the soft end is fainter.
        let rect = shown(screen, LONG);
        let paper = screen.paper.draw(&screen.ctx, screen.size(), 1.0, Color32::BLACK);
        let side = |from: f32| (from as u32..from as u32 + 6).flat_map(|x| (rect.top() as u32..rect.bottom() as u32).map(move |y| (x, y))).map(|(x, y)| paper.get_pixel(x, y).0[1]).max().unwrap();
        (side(rect.left()), side(rect.right() - 6.0))
    };
    screen.point(pos2(400.0, 500.0));
    // Only the bar in the search field blinks.
    let still = |screen: &Screen| screen.delay > Duration::from_millis(100);
    screen.wait(1.0);
    assert!(still(&screen), "it rests while nobody points at it: {:?}", screen.delay);
    let (left, right) = ink(&mut screen);
    assert!(left > 110 && right < 90, "its end is soft: {left} {right}");
    let there = shown(&screen, LONG).center();
    screen.point(there);
    screen.wait(8.0);
    let (left, right) = ink(&mut screen);
    assert!(left < 90 && right > 110, "and can be read now: {left} {right}");
    assert!(still(&screen));
    // Whoever goes away finds it as it was.
    screen.point(pos2(400.0, 500.0));
    screen.wait(1.0);
    assert!(ink(&mut screen).0 > 110 && still(&screen));
    // It's picked by a click as any other.
    screen.press(LONG);
    assert_eq!(screen.app.kept.scene("night").unwrap().starts.as_ref().map(|app| app.name.as_str()), Some(LONG));
}

#[test]
fn the_card_says_what_it_waits_for() {
    let mut screen = evening();
    opens(&mut screen, GAME);
    screen.open(false);
    let (until, closes) = (screen.place("until"), screen.place("closes"));
    assert!((until.y - closes.y).abs() < 3.0 && closes.x - until.x > 40.0, "with room for its logo");
    screen.press("Night");
    screen.settle();
    assert!(!screen.has("closes"));
}

#[test]
fn files_from_before_are_read_and_nothing_goes_by_itself() {
    let mut kept = Kept::default();
    (kept.scenes[0].starts, kept.scenes[0].leaves) = (Some(game()), true);
    let mut value: serde_json::Value = serde_json::from_slice(&kept.export()).unwrap();
    assert_eq!(Kept::import(value.to_string().as_bytes()).unwrap(), kept.scenes);
    value["scenes"][0].as_object_mut().unwrap().remove("leaves");
    let read = Kept::import(value.to_string().as_bytes()).unwrap();
    assert_eq!((read[0].starts.as_ref(), read[0].leaves), (Some(&game()), false));
    // With nothing to go with.
    value["scenes"][1]["leaves"] = true.into();
    assert!(!Kept::import(value.to_string().as_bytes()).unwrap()[1].leaves);
    let id = kept.copy("play").unwrap();
    assert_eq!((kept.scene(&id).unwrap().starts.as_ref(), kept.scene(&id).unwrap().leaves), (None, false));
    let old = r#"{"since":5,"until":420,"back":{"scene":null,"before":{"sound":null,"volumes":[],"layout":null}},"left":{"sound":null,"volumes":[],"layout":null}}"#;
    let timed: Timed = serde_json::from_str(old).unwrap();
    assert_eq!((timed.with, timed.leaves), (None, false));
}
