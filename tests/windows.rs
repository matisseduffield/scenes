//! Where windows go, on a made-up desk with a big monitor and a smaller one next to it.

use scenes::{
    places::{self, Area, Fixed, LATE, Open, Place, Windows},
    pretend::{Coming, Pretend, World},
    scene::{App, Kept, Screens},
    switch::{self, Before, Outcome, Step},
    system::System,
};
use std::{cell::Cell, time::Duration};

fn window(window: isize, exe: &str, area: Area, desk: &str) -> Open {
    Open { window, exe: exe.into(), area, desk: Some(desk.into()), big: false, small: false, sizes: true, fixed: None }
}

/// Chrome on the left half of the big one, and Discord on the small one.
fn pc() -> Pretend {
    let windows = vec![window(1, "chrome.exe", Area::new(-7, 0, 1294, 1387), "one"), window(2, "discord.exe", Area::new(2660, 280, 1200, 800), "two")];
    Pretend::new(World { windows, open: vec!["Chrome".into(), "Discord".into()], ..Default::default() })
}

fn apps() -> Vec<App> {
    vec![App::new("Chrome", "chrome.exe"), App::new("Discord", "discord.exe"), App::new("Steam", "steam.exe")]
}

fn puts(pc: &Pretend) -> usize {
    pc.world().log.iter().filter(|l| l.starts_with("put")).count()
}

fn area(pc: &Pretend, window: isize) -> Area {
    pc.world().windows.iter().find(|w| w.window == window).unwrap().area
}

fn put(pc: &mut Pretend, places: &[Place]) -> Vec<String> {
    places::put(pc, places, &[], &apps(), places::SOON, &|| true)
}

fn mess_up(pc: &Pretend) {
    pc.change(|w| {
        (w.windows[0].area, w.windows[0].desk) = (Area::new(2700, 300, 900, 600), Some("two".into()));
        (w.windows[1].area, w.windows[1].desk) = (Area::new(200, 200, 700, 700), Some("one".into()));
        w.log.clear();
    });
}

/// A PC, with a scene that has its places.
fn scene(pc: &mut Pretend, id: usize) -> Kept {
    let mut kept = Kept::default();
    (kept.scenes[id].places, kept.scenes[id].puts) = (places::save(pc, &apps()).0, true);
    kept
}

fn go(pc: &mut Pretend, kept: &Kept, id: &str) -> (Outcome, Before, Vec<Step>) {
    let (mut before, mut steps) = (Before::default(), Vec::new());
    let out = switch::to_scene(pc, kept.scene(id).unwrap(), kept, true, &mut |b| { before = b.clone(); Ok(()) }, &mut |step| steps.push(step)).unwrap();
    (out, before, steps)
}

#[test]
fn windows_go_back_to_the_very_same_place() {
    let mut pc = pc();
    let was = pc.world().windows;
    let (places, left_out) = places::save(&mut pc, &apps());
    assert_eq!((places.len(), left_out.len()), (2, 0));
    assert_eq!(put(&mut pc, &places), Vec::<String>::new());
    assert_eq!((puts(&pc), pc.world().waited), (0, Duration::ZERO), "what's right is left alone");
    mess_up(&pc);
    assert_eq!(put(&mut pc, &places), Vec::<String>::new());
    assert_eq!((pc.world().windows, puts(&pc)), (was, 2));
}

#[test]
fn nothing_that_is_written_on_a_window_is_kept() {
    let mut pc = pc();
    let text = serde_json::to_string(&places::save(&mut pc, &apps()).0[0]).unwrap();
    let fields: Vec<String> = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text).unwrap().keys().cloned().collect();
    assert_eq!(fields, ["big", "desk", "exe", "high", "left", "top", "wide"]);
}

#[test]
fn a_share_fits_a_monitor_of_another_size() {
    let mut pc = pc();
    let (places, _) = places::save(&mut pc, &apps());
    mess_up(&pc);
    // The big one is now a small laptop with a taskbar on the left.
    pc.change(|w| (w.desks[0].whole, w.desks[0].work) = (Area::new(0, 0, 1280, 720), Area::new(60, 0, 1220, 720)));
    put(&mut pc, &places);
    let now = area(&pc, 1);
    assert_eq!((now.top, now.high()), (0, 724));
    assert!((now.left - 57).abs() <= 1 && (now.wide() - 617).abs() <= 1, "{now:?}");
}

#[test]
fn without_its_monitor_a_window_goes_to_the_main_one_in_view() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 1);
    pc.change(|w| (w.away, w.connected) = (vec!["two".into()], 1));
    kept.scenes[1].display = false;
    pc.change(|w| (w.windows[1].area, w.windows[1].desk) = (Area::new(2500, 1300, 1200, 800), Some("one".into())));
    let (out, ..) = go(&mut pc, &kept, "work");
    assert_eq!(out.skipped, ["A monitor isn’t on, so its windows went to the main one"]);
    let now = area(&pc, 2);
    assert!(now.left >= -8 && now.top >= 0 && now.right <= 2568 && now.bottom <= 1388, "{now:?}");
    assert_eq!(kept.scenes[1].places[1].desk, "two", "and its own place is kept");
    // With the monitor back, so is the window.
    pc.change(|w| w.away.clear());
    assert_eq!(go(&mut pc, &kept, "work").0.skipped, Vec::<String>::new());
    assert_eq!(area(&pc, 2), Area::new(2660, 280, 1200, 800));
}

#[test]
fn a_scene_that_turns_a_screen_off_does_not_complain_about_it() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 2);
    kept.scenes[2].closes.clear();
    assert_eq!(kept.scenes[2].screens, Screens::Main);
    assert_eq!(go(&mut pc, &kept, "night").0.skipped, Vec::<String>::new());
    assert_eq!(pc.world().windows[1].desk.as_deref(), Some("one"));
}

#[test]
fn a_place_out_of_view_is_pulled_in() {
    let mut pc = pc();
    let place = |left, top| Place { exe: "chrome.exe".into(), desk: "one".into(), left, top, wide: 0.4, high: 0.5, big: false, window: None };
    for (left, top) in [(2.5, 0.1), (-2.0, 0.1), (0.1, 2.0), (0.1, -1.0), (0.99, 0.99)] {
        assert_eq!(put(&mut pc, &[place(left, top)]), Vec::<String>::new());
        let now = area(&pc, 1);
        assert!(now.left >= -8 && now.right <= 2568 && now.top >= 0 && now.bottom <= 1388, "{left} {top}: {now:?}");
    }
    // Half over the edge, as it was left, is fine.
    put(&mut pc, &[place(0.8, 0.1)]);
    assert_eq!(area(&pc, 1).left, 2048);
}

#[test]
fn a_maximised_window_is_maximised_on_its_own_monitor() {
    let mut pc = pc();
    pc.change(|w| w.windows[1].big = true);
    let (places, _) = places::save(&mut pc, &apps());
    mess_up(&pc);
    pc.change(|w| w.windows[1].big = false);
    put(&mut pc, &places);
    let now = &pc.world().windows[1];
    assert_eq!((now.big, now.desk.as_deref()), (true, Some("two")));
    // On the wrong one, it isn't right yet.
    pc.change(|w| w.windows[1].desk = Some("one".into()));
    put(&mut pc, &places);
    assert_eq!(pc.world().windows[1].desk.as_deref(), Some("two"));
    // One that's maximised and shouldn't be.
    pc.change(|w| w.windows[0].big = true);
    put(&mut pc, &places);
    assert!(!pc.world().windows[0].big);
}

#[test]
fn what_cannot_move_is_said_and_left_alone() {
    let mut pc = pc();
    let (places, _) = places::save(&mut pc, &apps());
    mess_up(&pc);
    pc.change(|w| (w.windows[0].fixed, w.windows[1].fixed) = (Some(Fixed::Admin), Some(Fixed::Full)));
    let was = pc.world().windows;
    let said = ["Chrome runs as administrator, so its window stays", "Discord is full screen, so it stays"];
    assert_eq!(put(&mut pc, &places), said);
    assert_eq!((pc.world().windows, puts(&pc)), (was, 0));
    assert_eq!(places::save(&mut pc, &apps()), (Vec::new(), said.map(str::to_owned).to_vec()));
}

#[test]
fn minimised_windows_are_not_saved_and_stay_minimised() {
    let mut pc = pc();
    let (places, _) = places::save(&mut pc, &apps());
    mess_up(&pc);
    pc.change(|w| w.windows[0].small = true);
    assert_eq!(places::save(&mut pc, &apps()).0.len(), 1);
    assert_eq!(put(&mut pc, &places), Vec::<String>::new());
    assert!(pc.world().windows[0].small);
    assert_eq!(area(&pc, 1).left, -7, "it comes back in the right place");
}

#[test]
fn several_windows_of_one_app_take_the_shortest_way() {
    let mut pc = pc();
    pc.change(|w| w.windows = vec![window(1, "chrome.exe", Area::new(0, 0, 1000, 900), "one"), window(2, "chrome.exe", Area::new(1200, 0, 1000, 900), "one"), window(3, "chrome.exe", Area::new(2600, 200, 1000, 900), "two")]);
    let (places, _) = places::save(&mut pc, &apps());
    // The front one is another now, and each has moved a little.
    pc.change(|w| {
        w.windows.reverse();
        w.windows.iter_mut().for_each(|w| w.area = Area::new(w.area.left + 40, w.area.top + 30, 1000, 900));
    });
    assert_eq!(put(&mut pc, &places), Vec::<String>::new());
    assert_eq!([1, 2, 3].map(|w| area(&pc, w).left), [0, 1200, 2600]);
    // One less open is fine, and one more is left alone.
    pc.change(|w| drop(w.windows.remove(0)));
    assert_eq!(put(&mut pc, &places), Vec::<String>::new());
    assert_eq!(put(&mut pc, &places[..1]), Vec::<String>::new());
}

#[test]
fn a_window_with_a_size_of_its_own_only_moves() {
    let mut pc = pc();
    let (places, _) = places::save(&mut pc, &apps());
    mess_up(&pc);
    pc.change(|w| {
        w.windows[1].sizes = false;
        // Never smaller than this.
        w.least = vec![(1, 1500, 400)];
    });
    assert_eq!(put(&mut pc, &places), Vec::<String>::new());
    assert_eq!((area(&pc, 1).left, area(&pc, 1).wide()), (-7, 1500));
    assert_eq!(area(&pc, 2), Area::new(2660, 280, 700, 700));
}

#[test]
fn one_that_will_not_stay_is_given_up_and_said() {
    let mut pc = pc();
    let (places, _) = places::save(&mut pc, &apps());
    mess_up(&pc);
    pc.change(|w| w.restless = vec![(1, 100), (2, 1)]);
    assert_eq!(put(&mut pc, &places), ["Chrome didn’t take its place"]);
    assert_eq!(area(&pc, 2), Area::new(2660, 280, 1200, 800), "asked twice, and then it listened");
    assert!(puts(&pc) <= 6);
}

/// Steam comes after five seconds, with a small picture first.
fn slow_steam(pc: &Pretend) -> Place {
    let steam = |id, area| window(id, "steam.exe", area, "one");
    pc.change(|w| {
        w.coming = vec![
            Coming { app: "Steam".into(), after: Duration::from_secs(1), stays: Some(Duration::from_secs(3)), window: steam(10, Area::new(1100, 600, 300, 200)), going: false },
            Coming { app: "Steam".into(), after: Duration::from_secs(5), stays: None, window: steam(11, Area::new(300, 300, 1200, 800)), going: false },
        ]
    });
    Place { exe: "steam.exe".into(), desk: "two".into(), left: 0.1, top: 0.1, wide: 0.6, high: 0.7, big: false, window: None }
}

#[test]
fn an_app_that_was_just_opened_gets_its_place_when_it_comes() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 0);
    let steam = slow_steam(&pc);
    kept.scenes[0].places.push(steam);
    let (out, _, steps) = go(&mut pc, &kept, "play");
    assert_eq!(out.late.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Steam"], "the switch itself doesn't wait for it");
    assert_eq!(steps.last(), Some(&Step::Windows));
    assert!(pc.world().waited < Duration::from_secs(1));
    assert_eq!(switch::late(&mut pc, &kept.scenes[0], &out.late, &|| true), Vec::<String>::new());
    assert_eq!(area(&pc, 11), Area::new(2752, 288, 1152, 756));
    assert!(pc.world().waited < LATE);
}

#[test]
fn waiting_stops_when_told_and_after_half_a_minute() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 0);
    kept.scenes[0].places.push(slow_steam(&pc));
    pc.change(|w| w.coming.clear());
    let (out, ..) = go(&mut pc, &kept, "play");
    let looks = Cell::new(0);
    assert_eq!(switch::late(&mut pc, &kept.scenes[0], &out.late, &|| { looks.set(looks.get() + 1); looks.get() < 4 }), Vec::<String>::new());
    assert!(pc.world().waited < Duration::from_secs(3), "another scene was chosen");
    pc.change(|w| w.waited = Duration::ZERO);
    assert_eq!(switch::late(&mut pc, &kept.scenes[0], &out.late, &|| true), ["Steam opened no window to put back"]);
    assert_eq!(pc.world().waited, LATE);
}

#[test]
fn an_app_that_is_not_open_is_not_missed() {
    let mut pc = pc();
    let (places, _) = places::save(&mut pc, &apps());
    pc.change(|w| w.windows.clear());
    assert_eq!((put(&mut pc, &places), pc.world().waited), (Vec::new(), Duration::ZERO));
}

#[test]
fn going_back_returns_every_window() {
    let mut pc = pc();
    pc.change(|w| w.windows.push(window(3, "chrome.exe", Area::new(1300, 100, 1000, 900), "one")));
    let mut kept = scene(&mut pc, 1);
    kept.scenes[1].closes.clear();
    mess_up(&pc);
    // Two of the same app, swapped: what's nearest isn't what's right here.
    pc.change(|w| (w.windows[0].area, w.windows[0].desk, w.windows[2].area) = (Area::new(1310, 110, 1000, 900), Some("one".into()), Area::new(0, 5, 1294, 1380)));
    let was = pc.world().windows;
    let (_, before, _) = go(&mut pc, &kept, "work");
    assert_ne!(pc.world().windows, was);
    assert_eq!(before.windows.len(), 3);
    let kept: Before = serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap();
    assert_eq!(switch::back(&mut pc, &kept, &mut |_| {}), Outcome::default());
    assert_eq!(pc.world().windows, was);
}

#[test]
fn windows_put_back_later_while_the_scene_is_on_go_back_too() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 1);
    kept.scenes[1].closes.clear();
    kept.scenes[1].puts = false;
    mess_up(&pc);
    let was = pc.world().windows;
    let (_, before, _) = go(&mut pc, &kept, "work");
    let first = switch::after(&Default::default(), "work", &before);
    kept.scenes[1].puts = true;
    let (_, before, _) = go(&mut pc, &kept, "work");
    assert_ne!(pc.world().windows, was);
    let second = switch::after(&first, "work", &before);
    // A third time changes nothing any more: the first places count.
    let (_, before, _) = go(&mut pc, &kept, "work");
    let third = switch::after(&second, "work", &before);
    assert_eq!(third, second);
    switch::back(&mut pc, &third.back.unwrap().before, &mut |_| {});
    assert_eq!(pc.world().windows, was);
}

#[test]
fn off_means_no_window_is_even_looked_for() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 1);
    kept.scenes[1].puts = false;
    mess_up(&pc);
    let (_, before, steps) = go(&mut pc, &kept, "work");
    assert_eq!((puts(&pc), before.windows.len(), steps.contains(&Step::Windows)), (0, 0, false));
    assert!(Kept::default().scenes.iter().all(|s| !s.puts && s.places.is_empty()));
}

#[test]
fn a_file_with_impossible_places_loses_only_those() {
    let mut pc = pc();
    let kept = scene(&mut pc, 1);
    let text = String::from_utf8(kept.export()).unwrap();
    let bad = text.replacen("\"wide\": 0.", "\"wide\": 99.", 1);
    assert_ne!(bad, text);
    assert_eq!(Kept::import(bad.as_bytes()).unwrap()[1].places.len(), 1);
    assert_eq!(pc.desks().len(), 2);
}

#[test]
fn an_app_that_opens_fewer_windows_than_were_saved_did_open_one() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 0);
    let steam = slow_steam(&pc);
    let second = Place { left: 0.3, ..steam.clone() };
    kept.scenes[0].places.extend([steam, second]);
    let (out, ..) = go(&mut pc, &kept, "play");
    assert_eq!(switch::late(&mut pc, &kept.scenes[0], &out.late, &|| true), Vec::<String>::new());
}

#[test]
fn a_picture_that_shows_already_is_not_taken_for_the_window() {
    let mut pc = pc();
    let mut kept = scene(&mut pc, 0);
    let steam = slow_steam(&pc);
    kept.scenes[0].places.push(steam);
    let (out, ..) = go(&mut pc, &kept, "play");
    // The other apps took a while to open, so by the first look the picture is there.
    pc.wait(Duration::from_millis(1500));
    assert!(pc.world().windows.iter().any(|w| w.window == 10));
    assert_eq!(switch::late(&mut pc, &kept.scenes[0], &out.late, &|| true), Vec::<String>::new());
    assert_eq!(area(&pc, 11), Area::new(2752, 288, 1152, 756));
}

#[test]
fn a_minimised_window_comes_back_maximised_only_if_it_was_saved_so() {
    for big in [false, true] {
        let mut pc = pc();
        pc.change(|w| w.windows[0].big = big);
        let (places, _) = places::save(&mut pc, &apps());
        // Where it goes when it isn't maximised is still the same.
        pc.change(|w| (w.windows[0].big, w.windows[0].small) = (!big, true));
        assert_eq!(put(&mut pc, &places), Vec::<String>::new());
        let now = pc.world().windows[0].clone();
        assert_eq!((now.big, now.small), (big, true));
    }
}

/// Windows doesn't say what file such an app has until it's running.
#[test]
fn a_store_app_that_was_just_opened_gets_its_place_too() {
    let mut pc = pc();
    let mut place = slow_steam(&pc);
    (place.exe, place.window) = ("claude.exe".into(), None);
    pc.change(|w| {
        w.coming.remove(0);
        (w.coming[0].app, w.coming[0].window.exe) = ("Claude".into(), "claude.exe".into());
        w.files = vec![("Claude".into(), "claude.exe".into())];
    });
    let mut kept = Kept::default();
    kept.scenes[1].opens = vec![App { name: "Claude".into(), exe: String::new(), id: Some("Claude_pzs8sxrjxfjjc!Claude".into()) }];
    (kept.scenes[1].places, kept.scenes[1].puts) = (vec![place.clone()], true);
    let (out, ..) = go(&mut pc, &kept, "work");
    assert_eq!((out.skipped, out.late.len()), (vec![], 1));
    assert_eq!(switch::late(&mut pc, &kept.scenes[1], &out.late, &|| true), Vec::<String>::new());
    let mut now = places::save(&mut pc, &apps()).0;
    now.retain(|p| p.exe == "claude.exe");
    assert_eq!(now, [place]);
    // One that has no place of its own is let go of after a while, without a word.
    kept.scenes[1].places[0].exe = "other.exe".into();
    pc.change(|w| (w.files, w.open) = (Vec::new(), Vec::new()));
    let (out, ..) = go(&mut pc, &kept, "work");
    assert_eq!(switch::late(&mut pc, &kept.scenes[1], &out.late, &|| true), Vec::<String>::new());
}
