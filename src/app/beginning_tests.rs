//! The scene that comes once Windows has started.

use super::ending_tests::{all, at, look, on, quiet, time};
use super::tests::Screen;
use super::*;

const ROW: &str = "When Windows starts";

/// Work comes with Windows, at nine in the morning.
fn morning() -> Screen {
    let mut screen = Screen::new(1.0);
    quiet(&mut screen);
    screen.app.kept.begin_with(Some("work"));
    time(&screen, 0, 9, 0);
    screen.app.keep();
    screen
}

/// Windows has started, and has had its time.
fn starts(screen: &mut Screen) {
    screen.app.begin_in(Duration::ZERO);
    while screen.app.begins {
        std::thread::sleep(Duration::from_millis(5));
        screen.frame(Vec::new());
    }
    screen.settle();
}

/// The PC is switched off and on again.
fn restart(screen: &mut Screen) {
    screen.pc.change(|w| (w.open, w.start) = (Vec::new(), w.start + 1));
    screen.app.now = Now::load(&screen.folder);
    screen.app.kept = Kept::load(&screen.folder);
    screen.app.watcher = None;
    screen.app.listen();
    look(screen);
    starts(screen);
}

#[test]
fn it_comes_and_going_back_undoes_it() {
    let mut screen = morning();
    screen.app.kept.tell = true;
    let was = all(&screen);
    starts(&mut screen);
    assert_eq!(on(&screen), Some("work"));
    assert_ne!(all(&screen), was);
    assert_eq!(screen.log().last().unwrap(), "message Work is on: Switched by itself");
    assert_eq!(Now::load(&screen.folder), screen.app.now);
    assert!(screen.app.now.timed.is_none(), "it stays");
    screen.app.go_back();
    screen.settle();
    assert_eq!((on(&screen), all(&screen)), (None, was));
}

#[test]
fn without_one_nothing_happens() {
    let mut screen = morning();
    screen.app.kept.begin_with(None);
    screen.app.keep();
    let (was, log) = (all(&screen), screen.log());
    starts(&mut screen);
    assert_eq!((on(&screen), all(&screen), screen.log()), (None, was, log));
}

#[test]
fn the_one_that_was_on_before_opens_its_apps_again() {
    let mut screen = morning();
    screen.app.kept.scenes[1].opens = vec![scene::App::new("Chrome", "chrome.exe")];
    screen.app.keep();
    screen.app.switch_to("work");
    screen.settle();
    let back = screen.app.now.back.clone();
    restart(&mut screen);
    assert_eq!(on(&screen), Some("work"));
    assert!(screen.pc.world().open.contains(&"Chrome".into()));
    // And the way back is still the one from before.
    assert_eq!(screen.app.now.back.as_ref().unwrap().scene, back.unwrap().scene);
}

#[test]
fn it_comes_instead_of_another_one_that_was_on() {
    let mut screen = morning();
    screen.app.switch_to("play");
    screen.settle();
    restart(&mut screen);
    assert_eq!(on(&screen), Some("work"));
}

#[test]
fn whoever_was_quicker_keeps_their_choice() {
    for by_hand in [true, false] {
        let mut screen = morning();
        screen.app.kept.scenes[0].starts = Some(scene::App::new("Steam", "steam.exe"));
        screen.app.begin_in(Duration::from_millis(300));
        if by_hand { screen.app.switch_to("play") } else { screen.app.came("play", None) }
        screen.settle();
        assert!(!screen.app.begins);
        std::thread::sleep(Duration::from_millis(400));
        screen.settle();
        assert_eq!(on(&screen), Some("play"), "{by_hand}");
    }
}

#[test]
fn it_waits_for_what_is_going_on() {
    let mut screen = morning();
    screen.hold("night", Step::Sound);
    screen.app.begins = true;
    screen.app.begin();
    assert!(screen.app.begins && on(&screen).is_none());
    screen.app.run = None;
    // A new version doesn't take over before it has come, as that one wouldn't know.
    assert!(!screen.app.is_free());
    starts(&mut screen);
    assert_eq!(on(&screen), Some("work"));
}

#[test]
fn one_that_is_on_until_later_stays_until_then() {
    let mut screen = morning();
    screen.app.kept.scenes[2].at = at(22, 7);
    screen.app.keep();
    time(&screen, 0, 21, 0);
    look(&mut screen);
    let was = all(&screen);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    time(&screen, 0, 23, 30);
    restart(&mut screen);
    assert_eq!(on(&screen), Some("night"));
    // By now it's over, and that goes first.
    time(&screen, 1, 9, 0);
    restart(&mut screen);
    assert_eq!(on(&screen), Some("work"));
    screen.app.go_back();
    screen.settle();
    assert_eq!((on(&screen), all(&screen)), (None, was));
}

#[test]
fn if_that_is_the_same_one_it_still_goes_at_its_time() {
    let mut screen = morning();
    screen.app.kept.begin_with(Some("night"));
    screen.app.kept.scenes[2].at = at(22, 7);
    screen.app.kept.scenes[2].opens = vec![scene::App::new("Spotify", "spotify.exe")];
    screen.app.keep();
    time(&screen, 0, 21, 0);
    look(&mut screen);
    let was = all(&screen);
    time(&screen, 0, 22, 0);
    look(&mut screen);
    time(&screen, 0, 23, 30);
    restart(&mut screen);
    assert!(screen.pc.world().open.contains(&"Spotify".into()));
    assert_eq!(screen.app.now.ends().unwrap().0, "night");
    time(&screen, 1, 7, 0);
    look(&mut screen);
    assert_eq!((on(&screen), all(&screen)), (None, was));
}

#[test]
fn only_one_scene_does_and_scenes_starts_along() {
    let mut screen = Screen::new(1.0);
    let kept = |screen: &Screen| Kept::load(&screen.folder).scenes.iter().filter(|s| s.begins).map(|s| s.id.clone()).collect::<Vec<_>>();
    let show = |screen: &mut Screen, name: &str| {
        screen.press(name);
        screen.settle();
        screen.scroll_down();
    };
    screen.settings(Screen::scene("play"));
    screen.scroll_down();
    screen.press(ROW);
    assert!(screen.app.along && screen.has("Scenes starts with Windows now"));
    assert_eq!(kept(&screen), ["play"]);
    show(&mut screen, "Work");
    assert!(!screen.has("Instead of Play"));
    screen.press(ROW);
    assert!(screen.has("Instead of Play"), "{:?}", screen.words());
    assert_eq!(kept(&screen), ["work"]);
    // A copy doesn't come as well.
    screen.app.kept.copy("work");
    assert_eq!(screen.app.kept.scenes.iter().filter(|s| s.begins).count(), 1);
    // If Scenes isn't there it can't come, and the switch says so.
    screen.app.flip_along();
    show(&mut screen, "Play");
    show(&mut screen, "Work");
    screen.press(ROW);
    assert!(screen.app.along);
    assert_eq!(kept(&screen), ["work"]);
    screen.press(ROW);
    assert!(kept(&screen).is_empty() && screen.app.along, "Scenes itself still starts");
}

#[test]
fn one_that_was_removed_comes_back_without_taking_over() {
    for meanwhile in [None, Some("night")] {
        let mut screen = morning();
        let left: Vec<Scene> = screen.app.kept.scenes.iter().filter(|s| s.id != "work").cloned().collect();
        screen.app.replace(left, "Work removed");
        assert!(screen.app.kept.first().is_none());
        if meanwhile.is_some() {
            screen.app.kept.begin_with(meanwhile);
        }
        screen.app.undo();
        let first: Vec<&str> = screen.app.kept.scenes.iter().filter(|s| s.begins).map(|s| s.id.as_str()).collect();
        assert_eq!(first, [meanwhile.unwrap_or("work")]);
    }
}
