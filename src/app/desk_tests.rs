//! The part of a scene's page about screens, and dimming, in the app itself.

use super::pictures::windows;
use super::tests::{Screen, rests};
use super::*;

fn page(id: &str) -> Screen {
    let mut screen = Screen::new(1.0);
    windows(&screen.pc);
    screen.settings(Screen::scene(id));
    screen.press("Screens");
    screen.settle();
    screen
}

fn kept(screen: &Screen, id: &str) -> Scene {
    Kept::load(&screen.folder).scene(id).unwrap().clone()
}

fn bright(screen: &Screen) -> Vec<u8> {
    screen.pc.world().bright.iter().map(|(_, b)| *b).collect()
}

/// Until this is so, as it happens on another thread.
fn soon(screen: &mut Screen, what: &str, so: impl Fn(&Screen) -> bool) {
    for _ in 0..400 {
        screen.frame(Vec::new());
        if so(screen) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("{what} never happened");
}

/// The middle of a slider that has this number behind it.
fn slider(screen: &Screen, number: &str) -> (Pos2, Pos2) {
    let at = screen.place(number);
    (at - vec2(60.0, 0.0), at - vec2(130.0, 0.0))
}

#[test]
fn everything_about_screens_starts_off() {
    let screen = page("play");
    assert!(["Brightness", "Screens on", "Put windows back", "Advanced options"].iter().all(|w| screen.has(w)));
    let scene = &screen.app.kept.scenes[0];
    assert_eq!((scene.bright, scene.puts, scene.fade, scene.dusk.is_none()), (None, false, 0, true));
    assert!(!screen.has("Fade slowly") && !screen.log().iter().any(|l| l.starts_with("bright") || l.starts_with("put")));
}

#[test]
fn brightness_starts_from_how_it_is_and_only_the_drawing_changes() {
    let mut screen = page("play");
    screen.press("Brightness");
    let scene = kept(&screen, "play");
    assert_eq!((scene.level("one"), scene.level("two")), (Some(80), Some(70)));
    let (from, to) = slider(&screen, "80");
    screen.drag(from, to);
    let scene = kept(&screen, "play");
    assert!(scene.level("one").unwrap() < 70 && scene.level("two") == Some(70), "{scene:?}");
    assert_eq!(bright(&screen), [80, 70], "it isn't the scene that's on");
    screen.press("Brightness");
    assert_eq!(kept(&screen, "play").bright, None);
}

#[test]
fn a_slider_of_the_scene_that_is_on_moves_the_real_one() {
    let mut screen = Screen::new(1.0);
    screen.app.now.active = Some("play".into());
    screen.settings(Screen::scene("play"));
    screen.press("Screens");
    screen.settle();
    screen.press("Brightness");
    let (from, to) = slider(&screen, "80");
    screen.drag(from, to);
    let wanted = kept(&screen, "play").level("one").unwrap();
    soon(&mut screen, "the real one", |s| bright(s) == [wanted, 70]);
}

#[test]
fn a_monitor_that_is_away_or_cannot_be_dimmed_says_so() {
    let mut screen = page("play");
    screen.press("Brightness");
    screen.pc.change(|w| (w.away, w.connected) = (vec!["two".into()], 1));
    screen.app.look_around();
    soon(&mut screen, "gone", |s| s.has("Not connected"));
    screen.wait(0.5);
    let (from, to) = slider(&screen, "70");
    screen.drag(from, to);
    assert_eq!(kept(&screen, "play").level("two"), Some(70), "greyed out, and its value is kept");
    // Connected, and turned off by a scene: that's not missing.
    screen.pc.change(|w| w.connected = 2);
    screen.app.look_around();
    soon(&mut screen, "off", |s| !s.has("Not connected"));
    let mut other = Screen::new(1.0);
    other.pc.change(|w| w.locked = vec!["two".into()]);
    other.settings(Screen::scene("play"));
    other.press("Screens");
    other.settle();
    assert!(other.has("Can’t be dimmed") && other.has("80"));
}

#[test]
fn windows_are_saved_in_one_click() {
    let mut screen = page("work");
    screen.press("Save how they are now");
    soon(&mut screen, "saved", |s| s.app.kept.scenes[1].puts);
    let work = kept(&screen, "work");
    assert_eq!((work.places.len(), work.puts), (4, true));
    screen.wait(0.3);
    assert!(screen.has("4 windows saved"));
    screen.press("Put windows back");
    assert!(!kept(&screen, "work").puts && kept(&screen, "work").places.len() == 4);
    // With nothing saved yet, the switch saves them as well.
    screen.press("Play");
    screen.settle();
    screen.press("Put windows back");
    soon(&mut screen, "saved", |s| s.app.kept.scenes[0].puts);
    assert_eq!(kept(&screen, "play").places.len(), 4);
}

#[test]
fn the_rarer_screen_options_are_kept() {
    let mut screen = page("night");
    screen.press("Advanced options");
    screen.settle();
    screen.press("30 min");
    screen.press("Dim by itself");
    screen.settle();
    let night = kept(&screen, "night");
    assert_eq!((night.fade, night.bright.is_some()), (30, true));
    let dusk = |screen: &Screen| kept(screen, "night").dusk.unwrap();
    assert_eq!((dusk(&screen).from, dusk(&screen).until), (1260, 420));
    screen.press("21:00");
    screen.select_all();
    screen.write("10 pm");
    // Straight on to the other one, and the first still counts.
    screen.press("7:00");
    screen.select_all();
    screen.write("6:30");
    screen.key(Key::Enter);
    assert_eq!((dusk(&screen).from, dusk(&screen).until), (1320, 390));
    screen.press("22:00");
    screen.select_all();
    screen.write("5");
    screen.key(Key::Escape);
    assert!(screen.app.settings.is_some() && dusk(&screen).from == 1320);
    let left_out = screen.place("Not during") + vec2(67.0, 0.0);
    screen.click(left_out);
    assert_eq!(dusk(&screen).except, ["play"]);
    screen.click(left_out);
    assert!(dusk(&screen).except.is_empty());
    screen.press("Dim by itself");
    assert_eq!(kept(&screen, "night").dusk, None);
}

/// Night dims from 21:00 on the made-up PC.
fn dimming() -> Screen {
    let mut screen = Screen::new(1.0);
    let night = &mut screen.app.kept.scenes[2];
    (night.bright, night.dusk) = (Some(30), Some(scenes::dim::Dusk::default()));
    screen.pc.change(|w| w.clock.minute = 21 * 60);
    screen.app.keep();
    soon(&mut screen, "dimmed", |s| bright(s) == [30, 30]);
    screen
}

#[test]
fn not_now_is_offered_the_next_time_it_opens() {
    let mut screen = dimming();
    soon(&mut screen, "said", |s| s.app.dims.is_some());
    assert!(screen.log().iter().all(|l| !l.starts_with("message")), "no message unless those are on");
    screen.open(false);
    assert!(screen.has("Dimming for Night"));
    screen.press("Not now");
    soon(&mut screen, "the day", |s| bright(s) == [80, 70]);
    screen.key(Key::Escape);
    screen.open(false);
    assert!(!screen.has("Dimming for Night"), "only once");
}

#[test]
fn a_switch_and_the_way_back_work_while_it_dims() {
    let mut screen = dimming();
    screen.app.kept.scenes[0].bright = Some(90);
    screen.app.keep();
    screen.open(false);
    screen.press("Play");
    screen.settle();
    assert_eq!(bright(&screen), [90, 90]);
    screen.press("Go back");
    screen.settle();
    assert_eq!(bright(&screen), [30, 30]);
    screen.pc.change(|w| (w.clock.day, w.clock.minute) = (w.clock.day + 1, 12 * 60));
    screen.app.keep();
    soon(&mut screen, "morning", |s| bright(s) == [80, 70]);
}

#[test]
fn late_windows_are_put_in_place_after_the_switch() {
    use scenes::pretend::Coming;
    let mut screen = page("play");
    screen.press("Save how they are now");
    soon(&mut screen, "saved", |s| s.app.kept.scenes[0].puts);
    screen.key(Key::Escape);
    let steam = screen.pc.world().windows[2].clone();
    let right = steam.area;
    screen.pc.change(|w| {
        w.windows.remove(2);
        let window = places::Open { window: 30, area: places::Area::new(10, 10, 700, 500), ..steam };
        w.coming = vec![Coming { app: "Steam".into(), after: Duration::from_secs(4), stays: None, window, going: false }];
    });
    screen.open(false);
    screen.press("Play");
    screen.settle();
    soon(&mut screen, "in place", |s| s.pc.world().windows.iter().any(|w| w.window == 30 && w.area == right));
}

#[test]
fn it_rests_while_dimmed_and_with_the_page_open() {
    let mut screen = page("work");
    screen.press("Brightness");
    screen.press("Save how they are now");
    screen.settle();
    screen.frame(vec![egui::Event::PointerMoved(pos2(2.0, 2.0))]);
    screen.app.toast = None;
    rests(&mut screen, "the desk");
}

#[test]
fn the_part_stays_from_one_scene_to_the_next() {
    let mut screen = page("play");
    screen.press("Night");
    screen.settle();
    assert!(screen.has("Screens on") && !screen.has("Opens"));
    screen.press("Sound and apps");
    screen.settle();
    assert!(screen.has("Opens") && !screen.has("Screens on"));
}

/// Play is switched to with its brightness off, and only then given one.
fn play_without_brightness() -> Screen {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.press("Play");
    screen.settle();
    screen.app.open_settings(Screen::scene("play"));
    screen.settle();
    screen.press("Screens");
    screen.settle();
    screen.press("Brightness");
    screen
}

fn go_back(screen: &mut Screen) {
    screen.key(Key::Escape);
    screen.open(false);
    screen.press("Go back");
    screen.settle();
}

#[test]
fn a_slider_moved_later_is_undone_by_going_back() {
    let mut screen = play_without_brightness();
    for number in ["80", "70"] {
        let (from, to) = slider(&screen, number);
        screen.drag(from, to);
    }
    let play = kept(&screen, "play");
    let wanted = [play.level("one").unwrap(), play.level("two").unwrap()];
    soon(&mut screen, "both", |s| bright(s) == wanted);
    // Moved again, the first one still counts, also after a restart.
    let (from, to) = slider(&screen, &wanted[0].to_string());
    screen.drag(from, to);
    let again = kept(&screen, "play").level("one").unwrap();
    soon(&mut screen, "again", |s| bright(s)[0] == again);
    let mut was = Now::load(&screen.folder).back.unwrap().before.bright;
    was.sort();
    assert_eq!(was, [("one".to_owned(), 80), ("two".to_owned(), 70)]);
    go_back(&mut screen);
    assert_eq!(bright(&screen), [80, 70]);
}

#[test]
fn choosing_the_scene_again_with_brightness_is_undone_too() {
    let mut screen = play_without_brightness();
    screen.app.kept.scenes[0].bright = Some(20);
    screen.app.kept.scenes[0].levels.clear();
    screen.app.keep();
    screen.key(Key::Escape);
    screen.open(false);
    screen.press("Play");
    screen.settle();
    assert_eq!(bright(&screen), [20, 20]);
    go_back(&mut screen);
    assert_eq!(bright(&screen), [80, 70]);
}

/// Work with four windows saved and Advanced options open.
fn with_windows() -> Screen {
    let mut screen = page("work");
    screen.press("Advanced options");
    screen.press("Save how they are now");
    soon(&mut screen, "saved", |s| s.app.kept.scenes[1].puts);
    screen.settle();
    screen
}

/// The buttons of the row about apps, from the right: the bin, and then the apps.
fn on_row(screen: &Screen, words: &str, from_right: f32) -> Pos2 {
    pos2(SETTINGS.x - 24.0 - from_right, screen.place(words).y)
}

fn heard(screen: &Screen, cue: &str) -> usize {
    screen.log().iter().filter(|l| l.starts_with(&format!("play {cue} "))).count()
}

#[test]
fn an_app_can_be_left_out_and_taken_back() {
    let mut screen = with_windows();
    assert!(screen.has("Apps put back") && screen.has("Copy from"));
    let last = on_row(&screen, "Apps put back", 13.0 + 34.0 + 19.0);
    screen.click(last);
    let work = kept(&screen, "work");
    let out = work.out.clone();
    assert_eq!((out.len(), work.places.len(), work.windows().len()), (1, 4, 3));
    // Saving them again doesn't bring it back, and only counts the others.
    screen.press("Save how they are now");
    screen.settle();
    assert_eq!((kept(&screen, "work").out, screen.has("3 windows saved")), (out.clone(), true));
    // Everything's somewhere else now, and only that one stays there.
    screen.pc.change(|w| w.windows.iter_mut().for_each(|o| o.area = places::Area::new(700, 300, 500, 400)));
    screen.key(Key::Escape);
    screen.open(false);
    screen.press("Work");
    screen.settle();
    let stayed: Vec<String> = screen.pc.world().windows.iter().filter(|o| o.area == places::Area::new(700, 300, 500, 400)).map(|o| o.exe.clone()).collect();
    assert_eq!(stayed, out);
    screen.settings(Screen::scene("work"));
    screen.press("Screens");
    screen.press("Advanced options");
    screen.settle();
    // The page is further down than it was then.
    screen.click(on_row(&screen, "Apps put back", 13.0 + 34.0 + 19.0));
    let work = kept(&screen, "work");
    assert_eq!((work.out.len(), work.places.len()), (0, 4));
}

#[test]
fn forgetting_the_windows_asks_first_and_can_be_undone() {
    let mut screen = with_windows();
    let was = kept(&screen, "work");
    let bin = on_row(&screen, "Apps put back", 26.0);
    screen.click(bin);
    assert!(screen.has("Forget 4 windows?") && kept(&screen, "work") == was);
    screen.press("Keep");
    screen.settle();
    assert!(screen.has("Apps put back") && kept(&screen, "work") == was);
    screen.click(bin);
    screen.key(Key::Escape);
    assert!(screen.app.settings.is_some() && screen.has("Apps put back"));
    screen.click(bin);
    screen.press("Forget");
    screen.settle();
    let work = kept(&screen, "work");
    assert!(work.places.is_empty() && !work.puts && !screen.has("Apps put back"));
    // Whatever else was changed since then stays.
    screen.app.kept.scenes[1].volume = 7;
    screen.press("Undo");
    assert_eq!(kept(&screen, "work"), Scene { volume: 7, ..was });
    std::thread::sleep(Duration::from_millis(230));
    screen.settle();
    assert!(!screen.has("Undo"));
}

#[test]
fn the_screens_of_another_scene_can_be_copied() {
    let mut screen = with_windows();
    let work = &mut screen.app.kept.scenes[1];
    (work.bright, work.fade, work.dusk, work.screens) = (Some(40), 30, Some(scenes::dim::Dusk::default()), Screens::Main);
    screen.press("Play");
    screen.settle();
    screen.press("Advanced options");
    screen.settle();
    let was = screen.app.kept.scenes[0].clone();
    screen.click(on_row(&screen, "Copy from", 13.0 + 48.0 + 20.0));
    let (play, work) = (kept(&screen, "play"), kept(&screen, "work"));
    assert_eq!((play.bright, play.fade, play.screens, &play.places, play.puts), (Some(40), 30, Screens::Main, &work.places, true));
    assert_eq!((play.dusk.is_none(), &play.name, &play.opens, play.volume), (true, &was.name, &was.opens, was.volume), "nothing else");
    assert_eq!(bright(&screen), [80, 70], "it counts from the next switch on");
    screen.press("Undo");
    assert_eq!(kept(&screen, "play"), was);
}

#[test]
fn copying_never_loses_what_the_other_one_has_not() {
    let mut scenes = Kept::default().scenes;
    (scenes[2].bright, scenes[2].dusk) = (Some(25), Some(scenes::dim::Dusk::default()));
    let play = scenes[0].clone();
    let mut pc = Pretend::default();
    windows(&pc);
    (scenes[2].places, scenes[2].puts) = (places::save(&mut pc, &[]).0, true);
    scenes[2].take_screens(&play);
    assert!(scenes[2].puts && scenes[2].places.len() == 4, "and its windows, if there are none to copy");
    assert_eq!((scenes[2].bright, scenes[2].screens), (Some(25), play.screens));
}

#[test]
fn sounds_go_with_windows_and_dimming_only_when_they_are_on() {
    for on in [false, true] {
        let mut screen = page("play");
        screen.app.kept.sounds = on;
        screen.press("Save how they are now");
        soon(&mut screen, "saved", |s| s.app.kept.scenes[0].puts);
        screen.press("Brightness");
        screen.settle();
        let many = |screen: &Screen, cue| heard(screen, cue);
        assert_eq!(many(&screen, "Saved"), usize::from(on));
        let was = screen.log().iter().filter(|l| l.starts_with("play ")).count();
        let (from, to) = slider(&screen, "80");
        screen.drag(from, to);
        assert_eq!(screen.log().iter().filter(|l| l.starts_with("play ")).count(), was, "none while dragging");
        screen.app.dimming("night".into());
        screen.settle();
        assert_eq!(many(&screen, "Dim"), usize::from(on));
        screen.key(Key::Escape);
        screen.open(false);
        screen.press("Play");
        screen.settle();
        assert_eq!((many(&screen, "Placed"), many(&screen, "Done")), (usize::from(on), 0));
    }
}

#[test]
fn everything_new_comes_to_rest_and_can_be_still() {
    let mut screen = with_windows();
    screen.app.kept.still = true;
    motion::settle(true);
    screen.press("Save how they are now");
    screen.settle();
    assert_eq!(ticked(&screen.ctx, Id::unique("save windows")), 0.0, "nothing moves when it's switched off");
    screen.app.kept.still = false;
    motion::settle(false);
    screen.click(on_row(&screen, "Copy from", 33.0));
    screen.press("Undo");
    std::thread::sleep(Duration::from_millis(230));
    screen.settle();
    screen.frame(vec![egui::Event::PointerMoved(pos2(2.0, 2.0))]);
    rests(&mut screen, "after copying and undoing");
}

#[test]
fn a_dimming_time_that_is_being_typed_counts_when_another_scene_is_opened() {
    let mut screen = page("night");
    screen.press("Advanced options");
    screen.press("Dim by itself");
    screen.settle();
    screen.press("21:00");
    screen.select_all();
    screen.write("10 pm");
    screen.press("Work");
    screen.settle();
    assert_eq!(kept(&screen, "night").dusk.unwrap().from, 1320);
}

/// The rows reach down to the bottom of the settings, so a message there would hide one of them.
#[test]
fn a_message_covers_nothing_in_the_settings() {
    for part in ["Sound and apps", "Screens"] {
        let mut screen = page("play");
        screen.press(part);
        screen.settle();
        for undo in [false, true] {
            let words = "Screens copied from Work";
            let since = Instant::now() - Duration::from_millis(500);
            screen.app.toast = Some(Toast { since, undo: undo.then(|| Undo::All(screen.app.kept.scenes.clone(), screen.app.now.clone())), ..Toast::new(words) });
            screen.frame(Vec::new());
            let own = ["Undo", words].map(|own| screen.texts.iter().rfind(|(t, _)| t == own).map(|(_, place)| place.expand2(vec2(15.0, 8.5))));
            let under: Vec<_> = screen.texts.iter().filter(|(t, place)| t != words && t != "Undo" && own.iter().flatten().any(|own| place.intersects(*own))).collect();
            assert!(own[1].is_some() && own[0].is_some() == undo && under.is_empty(), "{part}: {under:?}");
            // A row can also have a switch or a picture there, so it has to be above all of them.
            let tabs = screen.texts.iter().find(|(t, _)| t == part).unwrap().1.top();
            assert!(own.iter().flatten().all(|own| own.bottom() < tabs), "{part}: {own:?} is below {tabs}");
        }
    }
}
