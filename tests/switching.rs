//! Switching, undo and saving, on a made-up PC.

use scenes::{
    pretend::{Pretend, World},
    scene::{App, At, Clock, Keys, Kept, Look, Now, Scene, Screens, Speaker},
    switch::{self, Before, Outcome, Step},
    system::Sound,
    watch::{Watched, Watcher, Word},
};
use std::{path::PathBuf, time::Duration};

fn go(pc: &mut Pretend, kept: &Kept, id: &str) -> (Outcome, Before, Vec<Step>) {
    let (mut before, mut steps) = (Before::default(), Vec::new());
    let out = switch::to_scene(pc, kept.scene(id).unwrap(), kept, true, &mut |b| { before = b.clone(); Ok(()) }, &mut |step| steps.push(step)).unwrap();
    steps.dedup();
    (out, before, steps)
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("scenes-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn the_scenes_that_come_along_are_the_ones_asked_for() {
    let kept = Kept::default();
    let names = |apps: &[App]| apps.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(" ");
    let all: Vec<_> = kept.scenes.iter().map(|s| (s.name.as_str(), s.speaker, s.volume, s.screens, names(&s.opens), names(&s.closes))).collect();
    assert_eq!(all[0], ("Play", Speaker::Headset, 80, Screens::Both, "Steam Discord Spotify".into(), "".into()));
    assert_eq!(all[1], ("Work", Speaker::Speakers, 40, Screens::Both, "Chrome Claude".into(), "Steam".into()));
    assert_eq!(all[2], ("Night", Speaker::Headset, 25, Screens::Main, "Spotify".into(), "Steam Discord".into()));
}

#[test]
fn play_changes_sound_and_opens_what_is_not_open() {
    let mut pc = Pretend::default();
    pc.change(|w| w.open.push("Spotify".into()));
    let (out, _, steps) = go(&mut pc, &Kept::default(), "play");
    assert_eq!(out, Outcome::default());
    // Both screens were on already, Spotify was open, and nothing closes.
    assert_eq!(pc.world().log, ["volume game 80", "sound game", "open Steam", "open Discord"]);
    assert_eq!(steps, [Step::Sound, Step::Screens, Step::Opening("Steam".into()), Step::Opening("Discord".into())]);
}

#[test]
fn night_closes_waits_and_goes_to_one_screen() {
    let mut pc = Pretend::new(World { open: vec!["Steam".into(), "Discord".into(), "Spotify".into()], ..Default::default() });
    let (out, _, steps) = go(&mut pc, &Kept::default(), "night");
    assert_eq!(out, Outcome::default());
    assert_eq!(pc.world().log, ["ask Steam", "ask Discord", "volume game 25", "sound game", "screens 1"]);
    assert_eq!(pc.world().open, ["Spotify"]);
    assert_eq!(steps.first().unwrap().says(), "Closing Steam");
    assert!(pc.world().waited < Duration::from_secs(2));
}

#[test]
fn back_puts_everything_where_it_was() {
    let mut pc = Pretend::default();
    pc.change(|w| (w.sound, w.volumes) = (Sound { main: "ear".into(), calls: "screen".into() }, vec![("ear".into(), 66), ("game".into(), 55), ("screen".into(), 30)]));
    let was = pc.world();
    let (_, before, _) = go(&mut pc, &Kept::default(), "night");
    assert_ne!(pc.world().volumes, was.volumes);
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}), Outcome::default());
    let now = pc.world();
    // The headset has its own old volume back too, not only the output that was in use.
    assert_eq!((now.sound, now.volumes, now.on), (was.sound, was.volumes, was.on));
}

#[test]
fn back_works_after_windows_restarted() {
    let mut pc = Pretend::default();
    let (_, before, _) = go(&mut pc, &Kept::default(), "night");
    pc.change(|w| w.start += 1);
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}), Outcome::default());
    assert_eq!(pc.world().on, 2);
}

#[test]
fn back_says_so_when_an_output_or_a_screen_has_gone() {
    let mut pc = Pretend::default();
    let (_, before, _) = go(&mut pc, &Kept::default(), "night");
    pc.change(|w| {
        w.outputs.retain(|o| o.id != "ear");
        w.connected = 1;
    });
    let out = switch::back(&mut pc, &before, &mut |_| {});
    assert_eq!(out.skipped, ["No second screen found", "The old sound output isn’t there"]);
    assert_eq!(pc.world().volumes[1], ("game".into(), 55), "what can go back does");
}

#[test]
fn an_app_that_stays_open_is_said_and_stops_nothing() {
    let mut pc = Pretend::new(World { open: vec!["Steam".into(), "Discord".into()], stubborn: vec!["Discord".into()], ..Default::default() });
    let kept = Kept::default();
    let (out, ..) = go(&mut pc, &kept, "night");
    assert_eq!(out.still.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Discord"]);
    let world = pc.world();
    assert_eq!((world.on, world.sound.main.as_str()), (1, "game"));
    assert_eq!(world.open, ["Discord", "Spotify"], "it's still there: nothing is ended by force");
    assert!(world.waited >= Duration::from_secs(8) && world.waited < Duration::from_secs(8) + Duration::from_secs(1));
    // Try again asks only that one, and this time it goes.
    pc.change(|w| w.stubborn.clear());
    assert_eq!(switch::close(&mut pc, &out.still, 8, &mut |_| {}), Outcome::default());
    assert_eq!(pc.world().log.iter().filter(|l| *l == "ask Discord").count(), 2);
    assert_eq!(pc.world().log.iter().filter(|l| *l == "ask Steam").count(), 1);
    assert_eq!(pc.world().open, ["Spotify"]);
}

#[test]
fn steam_gets_longer_than_the_others() {
    let mut pc = Pretend::new(World { open: vec!["Steam".into()], stubborn: vec!["Steam".into()], ..Default::default() });
    let (out, ..) = go(&mut pc, &Kept::default(), "work");
    assert_eq!(out.still.len(), 1);
    assert!(pc.world().waited >= switch::STEAM);
}

#[test]
fn a_missing_headset_leaves_the_sound_alone() {
    let mut pc = Pretend::default();
    pc.change(|w| w.outputs.retain(|o| o.id != "game"));
    let was = pc.world();
    let (out, ..) = go(&mut pc, &Kept::default(), "play");
    assert_eq!(out.skipped, ["No headset found"]);
    let now = pc.world();
    // Eighty is for ears, not for whatever else is playing. Nor is the headset behind Sonar chosen instead.
    assert_eq!((now.sound, now.volumes), (was.sound, was.volumes));
    assert!(now.open.contains(&"Steam".into()), "the rest still happens");
}

#[test]
fn an_output_picked_by_hand_is_the_one_or_none() {
    let mut pc = Pretend::default();
    let mut kept = Kept { headset: Some("ear".into()), ..Default::default() };
    go(&mut pc, &kept, "play");
    assert_eq!(pc.world().sound.main, "ear");
    kept.headset = Some("gone".into());
    assert_eq!(go(&mut pc, &kept, "play").0.skipped, ["No headset found"]);
}

#[test]
fn a_missing_screen_or_app_is_said_plainly() {
    let mut pc = Pretend::new(World { on: 1, connected: 1, ..Default::default() });
    pc.change(|w| w.installed.retain(|name| name != "Discord"));
    let (out, ..) = go(&mut pc, &Kept::default(), "play");
    assert_eq!(out.skipped, ["No second screen found", "Discord isn’t installed"]);
    assert!(pc.world().open.contains(&"Spotify".into()));
}

#[test]
fn a_refused_output_is_said() {
    let mut pc = Pretend::new(World { refuse_sound: true, ..Default::default() });
    assert_eq!(go(&mut pc, &Kept::default(), "play").0.skipped, ["Windows kept the old sound output"]);
}

#[test]
fn nothing_changes_if_the_way_back_cannot_be_kept() {
    let mut pc = Pretend::default();
    let kept = Kept::default();
    let out = switch::to_scene(&mut pc, kept.scene("night").unwrap(), &kept, true, &mut |_| Err("disk full".into()), &mut |_| {});
    assert_eq!(out, Err("disk full".into()));
    assert!(pc.world().log.is_empty());
}

#[test]
fn what_a_scene_leaves_alone_stays() {
    let mut pc = Pretend::default();
    let mut kept = Kept::default();
    (kept.scenes[2].sound, kept.scenes[2].display) = (false, false);
    let (_, before, _) = go(&mut pc, &kept, "night");
    assert_eq!(before, Before::default());
    assert_eq!(pc.world().log, ["open Spotify"]);
}

#[test]
fn the_way_back_goes_to_the_scene_before() {
    let before = |volume| Before { volumes: vec![("game".into(), volume)], ..Default::default() };
    let first = switch::after(&Now::default(), "play", &before(1));
    assert_eq!(first.back.as_ref().unwrap().scene, None);
    let second = switch::after(&first, "night", &before(2));
    assert_eq!(second.back.as_ref().unwrap().scene.as_deref(), Some("play"));
    // The same one again doesn't make itself the way back.
    assert_eq!(switch::after(&second, "night", &before(3)), second);
}

#[test]
fn what_is_kept_comes_back() {
    let folder = folder("kept");
    let mut kept = Kept::default();
    let id = kept.add();
    assert_eq!(kept.scene(&id).unwrap().name, "Scene 4");
    kept.scenes[0].volume = 61;
    kept.speakers = Some("screen".into());
    kept.save(&folder).unwrap();
    assert_eq!(Kept::load(&folder), kept);
    let mut pc = Pretend::default();
    let (_, before, _) = go(&mut pc, &kept, "night");
    let now = switch::after(&Now { active: Some("play".into()), back: None, timed: None }, "night", &before);
    now.save(&folder).unwrap();
    assert_eq!(Now::load(&folder), now);
    let left: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
    assert_eq!(left, ["now.json", "scenes.json"], "nothing half written is left");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_broken_file_is_put_aside_and_not_lost() {
    let folder = folder("broken");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(Kept::file(&folder), b"{ half a fi").unwrap();
    assert_eq!(Kept::load(&folder), Kept::default());
    assert_eq!(std::fs::read(folder.join("scenes.unreadable-1.json")).unwrap(), b"{ half a fi");
    // One value that a later version wrote doesn't take the others along.
    std::fs::write(Kept::file(&folder), br#"{ "scenes": 5, "still": true, "headset": ["x"], "new": 1 }"#).unwrap();
    let kept = Kept::load(&folder);
    assert_eq!((kept.still, kept.headset, kept.scenes.len()), (true, None, 3));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_that_cannot_be_written_leaves_the_old_one() {
    let folder = folder("locked");
    let kept = Kept::default();
    kept.save(&folder).unwrap();
    // Something is in the way of the new file.
    std::fs::create_dir_all(folder.join("scenes.json.tmp")).unwrap();
    assert!(Kept { still: true, ..kept.clone() }.save(&folder).is_err());
    assert_eq!(Kept::load(&folder), kept);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_headset_is_sonar_and_the_speakers_are_the_monitor() {
    let mut pc = Pretend::default();
    let kept = Kept::default();
    go(&mut pc, &kept, "play");
    assert_eq!(pc.world().sound, Sound { main: "game".into(), calls: "chat".into() }, "with Sonar's own output for calls");
    assert_eq!(pc.world().volumes[0], ("ear".into(), 55 + 11), "the headset behind it is left alone");
    go(&mut pc, &kept, "work");
    assert_eq!(pc.world().sound, Sound { main: "screen".into(), calls: "screen".into() });
}

#[test]
fn a_monitor_that_is_switched_off_stays_off() {
    let mut pc = Pretend::default();
    pc.change(|w| w.outputs.iter_mut().filter(|o| o.id == "screen").for_each(|o| o.off = true));
    let was = pc.world();
    let (out, before, _) = go(&mut pc, &Kept::default(), "work");
    assert_eq!(out.skipped, ["Speakers are off in Windows"]);
    let now = pc.world();
    assert_eq!((now.sound, now.volumes, now.outputs), (was.sound.clone(), was.volumes.clone(), was.outputs));
    assert!(now.open.contains(&"Claude".into()), "the rest still happens");
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}), Outcome::default());
    assert_eq!((pc.world().sound, pc.world().volumes), (was.sound, was.volumes));
}

#[test]
fn no_monitor_or_two_of_them_is_never_a_guess() {
    let mut pc = Pretend::default();
    pc.change(|w| {
        let mut second = w.outputs[2].clone();
        second.id = "second".into();
        w.outputs.push(second);
    });
    let was = pc.world().sound;
    assert_eq!(go(&mut pc, &Kept::default(), "work").0.skipped, ["Choose speakers in General"]);
    pc.change(|w| w.outputs.retain(|o| !["screen", "second"].contains(&o.id.as_str())));
    assert_eq!(go(&mut pc, &Kept::default(), "work").0.skipped, ["No speakers found"]);
    assert_eq!(pc.world().sound, was);
}

/// The main monitor's sound is switched off in Windows, and the other monitor only just comes on.
#[test]
fn the_sound_of_a_screen_that_comes_on_is_waited_for_beside_one_that_is_off() {
    let mut pc = Pretend::new(World { on: 1, far: Some(("second".into(), 3)), ..Default::default() });
    pc.change(|w| {
        let second = w.outputs[2].clone();
        w.outputs[2].off = true;
        w.outputs.push(scenes::system::Output { id: "second".into(), ..second });
        w.volumes.push(("second".into(), 20));
    });
    assert!(go(&mut pc, &Kept::default(), "work").0.skipped.is_empty());
    assert_eq!(pc.world().sound.main, "second");
}

#[test]
fn of_two_monitors_the_one_that_is_on_plays() {
    let mut pc = Pretend::default();
    pc.change(|w| {
        let mut second = w.outputs[2].clone();
        (second.id, second.off) = ("second".into(), true);
        w.outputs.push(second);
    });
    let out = go(&mut pc, &Kept::default(), "work").0;
    assert!(out.skipped.is_empty(), "{:?}", out.skipped);
    assert_eq!(pc.world().sound.main, "screen");
    // With both off there's nothing to choose either.
    pc.change(|w| w.outputs.iter_mut().filter(|o| o.id == "screen").for_each(|o| o.off = true));
    assert_eq!(go(&mut pc, &Kept::default(), "work").0.skipped, ["Speakers are off in Windows"]);
}

#[test]
fn back_returns_to_exactly_what_was_used() {
    for used in ["ear", "chat", "mic", "game"] {
        let mut pc = Pretend::default();
        pc.change(|w| w.sound = Sound { main: used.into(), calls: "ear".into() });
        let was = pc.world().sound;
        let (_, before, _) = go(&mut pc, &Kept::default(), "work");
        assert_eq!(pc.world().sound.main, "screen");
        switch::back(&mut pc, &before, &mut |_| {});
        assert_eq!(pc.world().sound, was);
    }
}

#[test]
fn files_from_before_still_load() {
    let folder = folder("old");
    std::fs::create_dir_all(&folder).unwrap();
    // As the first version wrote it.
    let old = br#"{ "anchor": [2100, 1390], "headset": null, "scenes": [ { "closes": [ { "exe": "steam.exe", "id": null, "name": "Steam" } ], "display": true, "id": "work", "look": "Work",
        "name": "Desk", "opens": [], "screens": "Both", "sound": false, "speaker": "Speakers", "volume": 35 } ], "speakers": "abc", "still": true }"#;
    std::fs::write(Kept::file(&folder), old).unwrap();
    let kept = Kept::load(&folder);
    let scene = &kept.scenes[0];
    assert_eq!((kept.scenes.len(), scene.name.as_str(), scene.volume, scene.sound), (1, "Desk", 35, false));
    assert_eq!((kept.speakers.as_deref(), kept.still, kept.anchor), (Some("abc"), true, Some((2100, 1390))));
    // What came later is off, but for asking before anything closes.
    assert_eq!((scene.keys, scene.mic.as_ref(), scene.bright, scene.at, scene.starts.as_ref()), (None, None, None, None, None));
    assert_eq!(kept.loud, 50);
    assert_eq!((kept.ask, kept.sounds, kept.patience, kept.details, kept.tell), (true, false, 8, true, false));
    assert!(!folder.join("scenes.unreadable-1.json").exists());
    std::fs::write(Now::file(&folder), br#"{ "active": "work", "back": { "scene": null, "before": { "sound": null, "volumes": [["x", 5]], "layout": null } } }"#).unwrap();
    assert_eq!(Now::load(&folder).back.unwrap().before.volumes, [("x".to_owned(), 5)]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn every_new_option_is_kept() {
    let folder = folder("all");
    let mut kept = Kept { ask: false, sounds: true, loud: 35, patience: 15, details: false, tell: true, ..Default::default() };
    let scene = &mut kept.scenes[2];
    (scene.keys, scene.mic, scene.bright) = (Some(Keys { with: 3, key: b'N' }), Some("yeti".into()), Some(30));
    (scene.at, scene.starts) = (Some(At { minute: 1350, days: 0b11111, until: None }), Some(App::new("Netflix", "netflix.exe")));
    kept.save(&folder).unwrap();
    assert_eq!(Kept::load(&folder), kept);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn microphone_and_brightness_change_and_go_back() {
    let mut pc = Pretend::default();
    let mut kept = Kept::default();
    (kept.scenes[2].mic, kept.scenes[2].bright, kept.scenes[2].screens) = (Some("boom".into()), Some(20), Screens::Both);
    let was = pc.world();
    // The first screen that comes on isn't listening yet.
    pc.change(|w| w.deaf = 1);
    let (out, before, _) = go(&mut pc, &kept, "night");
    assert_eq!(out.skipped, Vec::<String>::new());
    assert_eq!(pc.world().mic, Sound { main: "boom".into(), calls: "boom".into() });
    assert_eq!(pc.world().bright, [("one".to_owned(), 20), ("two".to_owned(), 20)]);
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}), Outcome::default());
    assert_eq!((pc.world().mic, pc.world().bright), (was.mic, was.bright), "each screen has its own back");
}

#[test]
fn a_microphone_or_screen_that_cannot_is_said() {
    let mut pc = Pretend::default();
    let mut kept = Kept::default();
    (kept.scenes[0].mic, kept.scenes[0].bright) = (Some("cam".into()), Some(20));
    pc.change(|w| w.bright.clear());
    assert_eq!(go(&mut pc, &kept, "play").0.skipped, ["Microphone is off in Windows", "The brightness didn’t change"]);
    kept.scenes[0].mic = Some("gone".into());
    assert_eq!(go(&mut pc, &kept, "play").0.skipped[0], "No microphone found");
    assert_eq!(pc.world().mic.main, "yeti");
}

#[test]
fn a_shorter_wait_gives_up_sooner() {
    let mut pc = Pretend::new(World { open: vec!["Discord".into()], stubborn: vec!["Discord".into()], ..Default::default() });
    switch::close(&mut pc, &[App::new("Discord", "discord.exe")], 5, &mut |_| {});
    assert_eq!(pc.world().waited, Duration::from_secs(5));
}

#[test]
fn keys_are_only_fine_if_nothing_else_uses_them() {
    let keys = |with, key| Keys { with, key };
    assert!(keys(Keys::CTRL | Keys::ALT, b'1').fine() && keys(Keys::CTRL, 0x74).fine());
    for bad in [keys(Keys::CTRL, b'C'), keys(0, b'A'), keys(0, 0x74), keys(7, 0x1B), keys(0, 0)] {
        assert!(!bad.fine(), "{bad:?}");
    }
    assert_eq!(keys(7, b'N').says(), "Ctrl Alt Shift N");
    assert_eq!(keys(Keys::SHIFT, 0x7B).says(), "Shift F12");
}

#[test]
fn times_are_read_the_way_people_write_them() {
    for (text, minute) in [("22:30", 1350), ("2230", 1350), ("22", 1320), ("7.05", 425), ("10:30 pm", 1350), ("12am", 0), ("12 pm", 720), (" 0:00 ", 0)] {
        assert_eq!(At::read(text), Some(minute), "{text}");
    }
    for text in ["", "24:00", "22:60", "13 pm", "0 am", "22:3", "ten", "1:2:3", "-1", "٢٢"] {
        assert_eq!(At::read(text), None, "{text}");
    }
    assert_eq!(At { minute: 425, days: 1, until: None }.says(), "7:05");
}

#[test]
fn a_time_comes_once_on_its_days_and_never_late() {
    // 27 December 2026 is a Sunday.
    let at = |day, hour, minute| Clock::new(2026, 12, day, hour * 60u16 + minute);
    assert_eq!((at(27, 0, 0).weekday(), Clock::new(2028, 2, 29, 0).weekday()), (6, 1));
    assert_eq!(Clock::new(2027, 1, 1, 0).day - at(31, 0, 0).day, 1);
    let night = At { minute: 22 * 60, days: 0b0011111, until: None };
    assert!(night.due(at(28, 21, 59), at(28, 22, 0)));
    assert!(!night.due(at(28, 22, 0), at(28, 22, 1)), "only once");
    assert!(!night.due(at(27, 21, 59), at(27, 22, 0)), "not on a Sunday");
    assert!(night.due(at(28, 20, 0), at(28, 22, 9)), "after a short sleep");
    assert!(!night.due(at(28, 20, 0), at(28, 23, 0)), "not an hour late");
    // Just before midnight, seen just after it.
    let late = At { minute: 1439, days: 1, until: None };
    assert!(late.due(at(28, 23, 58), at(29, 0, 1)) && !late.due(at(29, 23, 58), at(30, 0, 1)));
}

#[test]
fn a_scene_comes_when_its_app_starts_but_not_if_it_was_open() {
    let mut pc = Pretend::default();
    let mut scene = Scene::new("film", "Film", Look::Dawn);
    let watched = |scene: &Scene| Watched { scenes: vec![scene.clone()], ..Default::default() };
    assert_eq!(watched(&scene).rest(), None, "nothing wakes up for nothing");
    scene.starts = Some(App::new("Netflix", "netflix.exe"));
    let scenes = watched(&scene);
    assert!(scenes.rest().is_some());
    let mut watcher = Watcher::default();
    pc.change(|w| w.open.push("Netflix".into()));
    assert_eq!(watcher.look(&mut pc, &scenes), None);
    pc.change(|w| w.open.clear());
    assert_eq!(watcher.look(&mut pc, &scenes), None);
    pc.change(|w| w.open.push("Netflix".into()));
    assert_eq!(watcher.look(&mut pc, &scenes), Some(Word::Came("film".into(), None)));
    assert_eq!(watcher.look(&mut pc, &scenes), None, "only once");
}

#[test]
fn an_app_that_starts_itself_anew_has_not_been_closed() {
    let pc = Pretend::default();
    let app = App::new("Netflix", "netflix.exe");
    let scene = Scene { starts: Some(app.clone()), leaves: true, ..Scene::new("film", "Film", Look::Dawn) };
    let kept = Kept { scenes: vec![scene.clone()], ..Kept::default() };
    let before = switch::Before::default();
    let now = switch::after(&Now::default(), "film", &before).time(&Now::default(), &scene, &kept, 0, Some(app.clone()), before.clone());
    let watched = Watched { end: now.timed, patience: Duration::from_millis(150), ..Default::default() };
    assert!(watched.rest().unwrap() < Duration::from_secs(10), "also if no scene would come");
    let mut watcher = Watcher::default();
    let open = |on: bool| pc.change(|w| if on { w.open.push("Netflix".into()) } else { w.open.clear() });
    open(true);
    let mut look = |on: Option<bool>, wait: u64| {
        std::thread::sleep(Duration::from_millis(wait));
        if let Some(on) = on {
            open(on);
        }
        watcher.look(&mut pc.clone(), &watched)
    };
    assert_eq!(look(None, 0), None);
    assert_eq!(look(Some(false), 0), None, "it may be back in a moment");
    assert_eq!(look(Some(true), 200), None);
    assert_eq!(look(Some(false), 0), None, "and that starts over");
    assert!(matches!(look(None, 200), Some(Word::Closed(apps, _)) if apps == [app.clone()]));
    assert!(look(None, 0).is_some(), "said until someone has heard it");
}

#[test]
fn a_copy_does_not_come_by_itself() {
    let mut kept = Kept::default();
    (kept.scenes[0].keys, kept.scenes[0].at) = (Some(Keys { with: 3, key: b'P' }), Some(At { minute: 5, days: 1, until: None }));
    let id = kept.copy("play").unwrap();
    assert_eq!(kept.scenes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Play", "Play 2", "Work", "Night"]);
    let copy = kept.scene(&id).unwrap();
    assert_eq!((copy.volume, copy.opens.len(), copy.keys, copy.at), (80, 3, None, None));
}

#[test]
fn a_file_of_scenes_is_all_right_or_not_taken() {
    let mut kept = Kept::default();
    kept.scenes[1].volume = 12;
    let file = kept.export();
    assert_eq!(Kept::import(&file).unwrap(), kept.scenes);
    let text = String::from_utf8(file).unwrap();
    for (bad, why) in [
        ("hello".to_owned(), "isn’t a Scenes file"),
        ("{}".to_owned(), "isn’t a Scenes file"),
        (text.replace("\"version\": 1", "\"version\": 2"), "newer"),
        (text.replace("\"Night\"", "\"Nigth\"").replace("\"look\": \"Nigth\"", "\"look\": 5"), "broken"),
        (text.replace("\"id\": \"work\"", "\"id\": \"play\""), "broken"),
        (text.replace("\"name\": \"Work\"", "\"name\": \" \""), "broken"),
        (r#"{"app":"Scenes","version":1,"scenes":[]}"#.to_owned(), "broken"),
        (text[..text.len() / 2].to_owned(), "isn’t"),
    ] {
        assert!(Kept::import(bad.as_bytes()).unwrap_err().contains(why), "{why}");
    }
    let loud = text.replace("\"volume\": 80", "\"volume\": 250");
    assert_eq!(Kept::import(loud.as_bytes()).unwrap()[0].volume, 100);
}

/// Nobody can keep a file from others like that on Linux.
#[cfg(not(windows))]
fn busy(_: PathBuf) -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| {})
}

/// Holds a file so that nobody else may even read it, as a virus scanner does, and lets go after a moment.
#[cfg(windows)]
fn busy(file: PathBuf) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        drop(held);
    })
}

#[test]
fn a_file_that_is_busy_for_a_moment_is_not_taken_for_none() {
    let folder = folder("busy");
    let kept = Kept { patience: 15, ..Default::default() };
    let now = Now { active: Some("play".into()), back: None, timed: None };
    kept.save(&folder).unwrap();
    now.save(&folder).unwrap();
    let held = busy(Kept::file(&folder));
    assert_eq!(Kept::load(&folder), kept);
    held.join().unwrap();
    let held = busy(Now::file(&folder));
    assert_eq!(Now::load(&folder), now);
    held.join().unwrap();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn of_two_times_that_have_come_the_later_one_counts() {
    let mut pc = Pretend::default();
    let at = |id: &str, minute| Scene { at: Some(At { minute, days: 0x7F, until: None }), ..Scene::new(id, id, Look::Dawn) };
    // Asleep from ten to four past, in either order.
    for scenes in [[at("ten", 1320), at("later", 1323)], [at("later", 1323), at("ten", 1320)]] {
        let scenes = Watched { scenes: scenes.to_vec(), ..Default::default() };
        let mut watcher = Watcher::default();
        pc.change(|w| w.clock.minute = 1310);
        assert_eq!(watcher.look(&mut pc, &scenes), None);
        pc.change(|w| w.clock.minute = 1324);
        assert_eq!(watcher.look(&mut pc, &scenes), Some(Word::Came("later".into(), Some(pc.world().clock.day * 1440 + 1323))));
    }
}

#[test]
fn a_time_does_not_come_twice_when_the_clock_goes_back() {
    let mut pc = Pretend::default();
    let scenes = Watched { scenes: vec![Scene { at: Some(At { minute: 150, days: 0x7F, until: None }), ..Scene::new("film", "Film", Look::Dawn) }], ..Default::default() };
    let mut watcher = Watcher::default();
    let mut came = |day: i64, minute: u16| {
        pc.change(|w| w.clock = Clock { day: 20_000 + day, minute });
        watcher.look(&mut pc, &scenes).is_some()
    };
    assert_eq!([came(0, 149), came(0, 150), came(0, 179)], [false, true, false]);
    // From three back to two, as in autumn.
    assert_eq!([came(0, 120), came(0, 149), came(0, 150), came(0, 180)], [false; 4]);
    assert_eq!([came(1, 149), came(1, 150)], [false, true], "and the next night as always");
    // A clock that was wrong by days is another matter.
    assert_eq!([came(-3, 149), came(-3, 150)], [false, true]);
}

#[test]
fn after_a_switch_that_was_cut_short_the_way_back_leads_to_before_it() {
    let folder = folder("half");
    let mut pc = Pretend::default();
    let (kept, was) = (Kept::default(), pc.world());
    // The program ends in the middle: there's sound, but still both screens.
    let (_, before, _) = go(&mut pc, &kept, "night");
    pc.change(|w| w.on = 2);
    let now = Now { active: Some("work".into()), back: None, timed: None };
    switch::begun(&now, &switch::after(&now, "night", &before)).save(&folder).unwrap();
    let cut = Now::load(&folder);
    assert_eq!((cut.active.as_deref(), cut.back.as_ref().unwrap().before.sound.as_ref()), (Some("work"), Some(&was.sound)));
    // Whichever scene is chosen now, what's half done isn't what to go back to.
    let (_, before, _) = go(&mut pc, &kept, "play");
    let on = switch::after(&cut, "play", &before);
    let back = on.back.clone().unwrap();
    assert_eq!((back.scene.as_deref(), back.before.half), (Some("work"), false));
    switch::back(&mut pc, &back.before, &mut |_| {});
    assert_eq!((pc.world().sound, pc.world().volumes, pc.world().on), (was.sound, was.volumes, was.on));
    // From then on it's as always.
    assert_eq!(switch::after(&on, "night", &before).back.unwrap().scene.as_deref(), Some("play"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_screen_that_has_just_come_on_gets_its_brightness_once_it_answers() {
    let mut kept = Kept::default();
    kept.scenes[0].bright = Some(35);
    let mut pc = Pretend::new(World { on: 1, waking: 2, ..Default::default() });
    assert_eq!(go(&mut pc, &kept, "play").0.skipped, Vec::<String>::new());
    assert_eq!(pc.world().bright, [("one".to_owned(), 35), ("two".to_owned(), 35)]);
    // One that never answers isn't waited for each time.
    let mut pc = Pretend::new(World { locked: vec!["two".into()], ..Default::default() });
    go(&mut pc, &kept, "play");
    assert_eq!(pc.world().waited, Duration::ZERO);
}

/// Discord starts by way of its updater, and versions before this one took that for the app.
#[test]
fn an_app_saved_as_its_updater_gets_its_own_file() {
    let folder = folder("updater");
    let discord = App { name: "Discord".into(), exe: "update.exe".into(), id: Some("com.squirrel.Discord.Discord".into()) };
    let mut kept = Kept::default();
    kept.scenes[0].opens = vec![discord.clone()];
    kept.scenes[1].closes = vec![discord.clone()];
    kept.scenes[2].starts = Some(discord);
    kept.save(&folder).unwrap();
    let read = Kept::load(&folder).scenes;
    assert_eq!((&*read[0].opens[0].exe, &*read[1].closes[0].exe, &*read[2].starts.as_ref().unwrap().exe), ("discord.exe", "discord.exe", "discord.exe"));
}

#[test]
fn an_app_in_the_tray_is_opened_and_not_waited_for() {
    let mut pc = Pretend::new(World { open: vec!["Discord".into(), "Steam".into()], tray: vec!["Discord".into(), "Steam".into()], ..Default::default() });
    let kept = Kept::default();
    // Steam is told to stop in its own way, wherever it is.
    assert_eq!(switch::open_ones(&mut pc, &kept.scenes[2].closes).iter().map(|a| &*a.name).collect::<Vec<_>>(), ["Steam"]);
    assert_eq!(go(&mut pc, &kept, "night").0.still, []);
    assert!(!pc.world().log.contains(&"ask Discord".into()) && pc.world().waited <= Duration::from_secs(1));
    // Its window comes back, as with a click in the Start menu.
    go(&mut pc, &kept, "play");
    assert!(pc.world().log.contains(&"open Discord".into()) && pc.world().tray.is_empty());
}

#[test]
fn an_app_whose_cross_only_hides_it_is_closed_once_its_window_is_gone() {
    let mut pc = Pretend::new(World { open: vec!["Discord".into()], hides: vec!["Discord".into()], ..Default::default() });
    let (out, ..) = go(&mut pc, &Kept::default(), "night");
    assert_eq!(out.still, []);
    assert!(pc.world().open.contains(&"Discord".into()) && pc.world().waited <= Duration::from_secs(1));
}

#[test]
fn going_back_is_not_loud_for_a_moment() {
    let volumes = vec![("game".into(), 90), ("screen".into(), 30)];
    let mut pc = Pretend::new(World { sound: Sound { main: "screen".into(), calls: "screen".into() }, volumes: volumes.clone(), ..Default::default() });
    let (_, before, _) = go(&mut pc, &Kept::default(), "night");
    pc.change(|w| w.log.clear());
    switch::back(&mut pc, &before, &mut |_| {});
    let sound: Vec<String> = pc.world().log.into_iter().filter(|l| !l.starts_with("layout")).collect();
    assert_eq!(sound, ["volume screen 30", "sound screen", "volume game 90"]);
    assert_eq!(pc.world().volumes, volumes);
}

/// The speakers of a monitor are only there while it's on, and take a moment after that.
#[test]
fn the_sound_of_a_screen_that_comes_on_is_waited_for() {
    let kept = Kept::default();
    let far = Some(("screen".to_owned(), 3));
    let mut pc = Pretend::new(World { on: 1, far: far.clone(), ..Default::default() });
    let (out, before, _) = go(&mut pc, &kept, "work");
    assert_eq!((out.skipped, pc.world().sound.main.as_str(), pc.world().on), (vec![], "screen", 2));
    assert_eq!(before.volumes, [("ear".into(), 66), ("screen".into(), 30)], "how loud it was is known before that changes");
    // And on the way back, when it was the one that played.
    pc.change(|w| w.volumes[2].1 = 35);
    let (_, before, _) = go(&mut pc, &kept, "night");
    pc.change(|w| w.far = far);
    pc.change(|w| w.volumes[2].1 = 99);
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}).skipped, Vec::<String>::new());
    assert_eq!((pc.world().sound.main.as_str(), pc.world().volumes[2].1), ("screen", 35));
    // One that isn't there either way isn't waited for each time.
    let mut pc = Pretend::new(World { outputs: Vec::new(), ..Default::default() });
    assert_eq!((go(&mut pc, &kept, "work").0.skipped.len(), pc.world().waited), (1, Duration::ZERO));
}

/// Most take some seconds before they listen.
#[test]
fn a_screen_that_wakes_slowly_is_waited_for_and_one_that_was_off_is_no_complaint() {
    let mut kept = Kept::default();
    kept.scenes[0].bright = Some(35);
    let mut pc = Pretend::new(World { on: 1, waking: 8, ..Default::default() });
    assert_eq!(go(&mut pc, &kept, "play").0.skipped, Vec::<String>::new());
    assert_eq!(pc.world().bright[1].1, 35);
    // One that's known never to answer isn't waited for.
    kept.monitors.push(scenes::glow::Known { id: "two".into(), name: "Side Display".into(), answers: false, area: None, main: false });
    let mut pc = Pretend::new(World { on: 1, locked: vec!["two".into()], ..Default::default() });
    go(&mut pc, &kept, "play");
    assert_eq!(pc.world().waited, Duration::ZERO);

    // Night turned it off and never changed how bright it is.
    kept.scenes[2].bright = Some(30);
    let mut pc = Pretend::default();
    let (_, before, _) = go(&mut pc, &kept, "night");
    pc.change(|w| w.locked = vec!["two".into()]);
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}).skipped, Vec::<String>::new());
    // One that was on all the time should have listened.
    let (_, before, _) = go(&mut pc, &kept, "night");
    pc.change(|w| w.locked = vec!["one".into()]);
    assert_eq!(switch::back(&mut pc, &before, &mut |_| {}).skipped, ["The brightness didn’t go back"]);
}

#[test]
fn a_time_that_is_chosen_later_counts_from_then() {
    let (mut pc, mut watcher) = (Pretend::default(), Watcher::default());
    let at = |pc: &Pretend, hour: u16, minute: u16| pc.change(|w| w.clock = Clock::new(2026, 1, 5, hour * 60 + minute));
    let night = |minute| Watched { scenes: vec![Scene { at: Some(At { minute, days: 0x7F, until: None }), ..Kept::default().scenes[2].clone() }], ..Default::default() };
    at(&pc, 21, 50);
    watcher.look(&mut pc, &night(23 * 60));
    // Switched off, and at five past ten on again, with ten o'clock as its time.
    watcher.look(&mut pc, &Watched::default());
    at(&pc, 22, 5);
    assert_eq!(watcher.look(&mut pc, &night(22 * 60)), None);
    // Or only another time, a moment ago.
    at(&pc, 22, 6);
    assert_eq!(watcher.look(&mut pc, &night(22 * 60 + 5)), None);
    // While a new version tries to start nothing's looked out for, but it's not forgotten.
    watcher.look(&mut pc, &night(22 * 60 + 10));
    watcher.look(&mut pc, &Watched { held: true, ..Default::default() });
    at(&pc, 22, 11);
    assert!(matches!(watcher.look(&mut pc, &night(22 * 60 + 10)), Some(Word::Came(..))));
}

#[test]
fn a_time_in_the_hour_that_is_skipped_in_spring_still_comes() {
    let (mut pc, mut watcher) = (Pretend::default(), Watcher::default());
    let at = |pc: &Pretend, minute| pc.change(|w| w.clock = Clock::new(2026, 3, 29, minute));
    let watched = Watched { scenes: vec![Scene { at: Some(At { minute: 150, days: 0x7F, until: None }), ..Kept::default().scenes[2].clone() }], ..Default::default() };
    at(&pc, 119);
    watcher.look(&mut pc, &watched);
    // Half past two isn't there on that day.
    at(&pc, 180);
    assert!(matches!(watcher.look(&mut pc, &watched), Some(Word::Came(..))));
    at(&pc, 181);
    assert_eq!(watcher.look(&mut pc, &watched), None);
}

#[test]
fn an_output_that_is_muted_is_said() {
    let muted = vec!["screen".to_owned(), "game".to_owned()];
    let mut kept = Kept::default();
    let mut pc = Pretend::new(World { muted: muted.clone(), ..Default::default() });
    assert_eq!(go(&mut pc, &kept, "work").0.skipped, ["Speakers are muted in Windows"]);
    assert_eq!(go(&mut pc, &kept, "night").0.skipped, ["Headset is muted in Windows"]);
    assert_eq!(pc.world().muted, muted, "someone wanted that");
    // At nought it's just as quiet.
    kept.scenes[1].volume = 0;
    assert_eq!(go(&mut pc, &kept, "work").0.skipped, Vec::<String>::new());
}

#[cfg(windows)]
/// A backup may hold it for longer than anyone waits at the start.
#[test]
fn a_file_that_could_not_be_read_is_not_written_over() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = folder("held");
    let mut kept = Kept::default();
    kept.scenes[0].name = "Mine".into();
    kept.save(&folder).unwrap();
    let hold = || std::fs::OpenOptions::new().read(true).share_mode(0).open(Kept::file(&folder)).unwrap();
    let held = hold();
    let mut now = Kept::load(&folder);
    assert!(scenes::disk::unread(&Kept::file(&folder)));
    now.loud = 40;
    assert!(now.save(&folder).is_err(), "still held");
    drop(held);
    now.save(&folder).unwrap();
    assert_eq!(Kept::load(&folder).loud, 40);
    let aside = std::fs::read_to_string(folder.join("scenes.unreadable-1.json")).unwrap();
    assert!(aside.contains("Mine") && !scenes::disk::unread(&Kept::file(&folder)));
    // Only once.
    now.save(&folder).unwrap();
    assert!(!folder.join("scenes.unreadable-2.json").exists());
    std::fs::remove_dir_all(folder).unwrap();
}
