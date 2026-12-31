//! Someone who presses anything, in any order, while the PC changes under their hands. Nothing may fall over, what's written down has to
//! be what's shown, and everything has to come to rest again. `MONKEYS=500 cargo test monkey -- --nocapture` for a long one.

use super::tests::Screen;
use super::*;
use eframe::egui::Event as E;
use settings::Section;

/// Quit is pressed as well, and would end the test itself.
pub static STAYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Small, and the same for the same start.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        (self.0 ^= self.0 << 13, self.0 ^= self.0 >> 7, self.0 ^= self.0 << 17);
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % below.max(1)
    }

    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.roll(of.len())]
    }
}

/// Says what was done if it ends badly.
struct Diary(u64, Vec<String>);

impl Drop for Diary {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("start {}: {}", self.0, self.1.join(" | "));
        }
    }
}

fn button(at: Pos2, pressed: bool) -> E {
    E::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

fn press(screen: &mut Screen, at: Pos2) {
    screen.frame(vec![E::PointerMoved(at)]);
    screen.frame(vec![E::PointerMoved(at), button(at, true)]);
    screen.frame(vec![button(at, false)]);
}

fn whole(screen: &Screen, diary: &Diary) {
    let app = &screen.app;
    let last = diary.1.last();
    assert!(!app.kept.scenes.is_empty(), "no scene left after {last:?}");
    let mut ids: Vec<&str> = app.kept.scenes.iter().map(|s| s.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), app.kept.scenes.len(), "two scenes are one after {last:?}");
    if let Some(Section::Scene(id)) = app.settings.as_ref().map(|s| &s.section) {
        assert!(app.kept.scene(id).is_some(), "the page of a scene that's gone, after {last:?}");
    }
    for scene in &app.kept.scenes {
        if let Some(dusk) = &scene.dusk {
            assert!(dusk.from != dusk.until && !dusk.except.contains(&scene.id), "after {last:?}");
        }
        assert!(scene.volume <= 100 && scene.at.is_none_or(|at| at.minute < 1440 && at.days != 0 && at.until.is_none_or(|to| to < 1440)), "after {last:?}");
        assert!(scene.opens.iter().all(|app| scene.closes.iter().all(|other| !other.same(app))), "opened and closed, after {last:?}");
    }
}

fn change(screen: &Screen, dice: &mut Dice) -> String {
    let what = dice.roll(9);
    let which = dice.roll(21);
    screen.pc.change(|w| match what {
        0 => w.on = 3 - w.on.clamp(1, 2),
        1 => {
            let at = which % w.outputs.len().max(1);
            if let Some(output) = w.outputs.get_mut(at) {
                output.off ^= true;
            }
        }
        2 => {
            let app = w.installed[which % w.installed.len()].clone();
            if w.open.contains(&app) { w.open.retain(|open| *open != app) } else { w.open.push(app) }
        }
        3 if which % 2 == 0 => {
            let game = w.games[which % w.games.len()].clone();
            if w.open.contains(&game) { w.open.retain(|open| *open != game) } else { w.open.push(game) }
        }
        3 => w.stubborn = if w.stubborn.is_empty() { vec!["Discord".into(), "Steam".into()] } else { Vec::new() },
        4 => w.refuse_sound ^= true,
        5 => w.away = if w.away.is_empty() { vec!["two".into()] } else { Vec::new() },
        6 => w.locked = if w.locked.is_empty() { vec!["one".into()] } else { Vec::new() },
        7 => {
            let later = w.clock.minute + [1, 30, 61, 400][which % 4];
            (w.clock.day, w.clock.minute) = (w.clock.day + i64::from(later / 1440), later % 1440);
            w.second = u32::from(w.clock.minute) * 60;
        }
        _ => w.bright.iter_mut().for_each(|(_, bright)| *bright = (which * 5) as u8),
    });
    format!("the PC {what} {which}")
}

/// One of many things someone may do.
fn act(screen: &mut Screen, dice: &mut Dice) -> String {
    let size = screen.size();
    let anywhere = pos2(dice.roll(size.x as usize) as f32, dice.roll(size.y as usize) as f32);
    let word = if screen.texts.is_empty() { None } else { Some(dice.one(&screen.texts).clone()) };
    match dice.roll(24) {
        0..=8 => {
            let Some((word, place)) = word else { return "nothing to press".into() };
            press(screen, place.center());
            format!("press {word:?} at {:?}", place.center())
        }
        9..=11 => {
            press(screen, anywhere);
            format!("press {anywhere:?}")
        }
        12 => {
            let to = pos2(dice.roll(size.x as usize) as f32, dice.roll(size.y as usize) as f32);
            screen.frame(vec![E::PointerMoved(anywhere)]);
            screen.frame(vec![button(anywhere, true)]);
            for step in 1..=6 {
                screen.frame(vec![E::PointerMoved(anywhere + (to - anywhere) * step as f32 / 6.0)]);
            }
            screen.frame(vec![button(to, false)]);
            format!("drag {anywhere:?} to {to:?}")
        }
        13 => {
            let lines = dice.roll(61) as f32 - 30.0;
            screen.frame(vec![E::PointerMoved(anywhere)]);
            screen.frame(vec![E::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, lines), phase: egui::TouchPhase::Move, modifiers: Default::default() }]);
            format!("wheel {lines}")
        }
        14..=15 => {
            let key = *dice.one(&[Key::Tab, Key::Tab, Key::Enter, Key::Space, Key::Escape, Key::ArrowDown, Key::ArrowUp, Key::ArrowLeft, Key::Backspace, Key::Delete, Key::F]);
            let modifiers = *dice.one(&[egui::Modifiers::NONE, egui::Modifiers::NONE, egui::Modifiers::COMMAND, egui::Modifiers::SHIFT, egui::Modifiers { ctrl: true, alt: true, ..Default::default() }]);
            for pressed in [true, false] {
                screen.frame(vec![E::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
            }
            format!("key {key:?} {modifiers:?}")
        }
        16..=17 => {
            let text = *dice.one(&["22:00", "7", "99:99", "Zoë’s 夜 scene", "", " ", "-3", "a very long name that goes on and on and on"]);
            screen.frame(vec![E::Text(text.into())]);
            format!("type {text:?}")
        }
        18 => {
            let menu = dice.roll(4) == 0;
            screen.tell(Event::Opened { menu });
            screen.frame(Vec::new());
            screen.tell(Event::Shown);
            format!("open, menu {menu}")
        }
        19 => {
            let event = *dice.one(&["beside", "closed", "keys"]);
            screen.tell(match event {
                "beside" => Event::Beside,
                "closed" => Event::Closed,
                _ => Event::Keys(dice.roll(4)),
            });
            event.into()
        }
        20 => {
            let ids: Vec<String> = screen.app.kept.scenes.iter().map(|s| s.id.clone()).collect();
            let page = Section::Scene(dice.one(&ids).clone());
            let section = dice.one(&[Section::General, Section::About, page]).clone();
            screen.app.open_settings(section.clone());
            format!("settings {section:?}")
        }
        21 => {
            screen.app.watch();
            "the watcher looks".into()
        }
        _ => change(screen, dice),
    }
}

fn run(start: u64, long: usize) {
    let mut dice = Dice(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut diary = Diary(start, Vec::new());
    let mut screen = Screen::new(*dice.one(&[1.0, 1.25, 1.5, 2.0]));
    let picture = screen.folder.join("mine.png");
    std::fs::create_dir_all(&screen.folder).unwrap();
    image::RgbImage::from_pixel(90, 60, image::Rgb([90, 40, 160])).save(&picture).unwrap();
    screen.pc.change(|w| w.file = Some(picture));
    screen.open(false);
    for _ in 0..long {
        let did = act(&mut screen, &mut dice);
        diary.1.push(did);
        // Sometimes the next one comes before the last has settled.
        if dice.roll(3) == 0 { screen.settle() } else { screen.wait(dice.roll(20) as f32 / 60.0) }
        whole(&screen, &diary);
    }
    diary.1.push("the end".into());
    screen.settle();
    // Whatever was being typed counts once it's left.
    for _ in 0..6 {
        press(&mut screen, pos2(2.0, 2.0));
        screen.frame(vec![E::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        screen.settle();
    }
    screen.frame(vec![E::PointerGone]);
    std::thread::sleep(Duration::from_millis(60));
    screen.settle();
    whole(&screen, &diary);
    screen.wait(6.0);
    // One more look, for when a message goes, isn't unrest.
    if screen.delay < Duration::from_secs(1) {
        let page = screen.app.settings.as_ref().map(|s| &s.section);
        diary.1.push(format!("open {}, settings {page:?}, shows {:?}, again because of {:?}", screen.app.open, screen.words(), screen.ctx.repaint_causes()));
        panic!("it never rests");
    }
    let saved = Kept::load(&screen.folder);
    assert_eq!(saved.scenes, screen.app.kept.scenes, "what's written down is what's shown");
    assert_eq!(Now::load(&screen.folder), screen.app.now);
}

#[test]
fn a_monkey_breaks_nothing() {
    STAYS.store(true, std::sync::atomic::Ordering::Relaxed);
    let many = std::env::var("MONKEYS").ok().and_then(|n| n.parse().ok()).unwrap_or(4u64);
    let first = std::env::var("MONKEY").ok().and_then(|n| n.parse().ok()).unwrap_or(1u64);
    let next = std::sync::atomic::AtomicU64::new(first);
    let fell = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|all| {
        for _ in 0..4 {
            all.spawn(|| {
                loop {
                    let start = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if start >= first + many {
                        return;
                    }
                    if std::panic::catch_unwind(|| run(start, 80)).is_err() {
                        fell.lock().unwrap().push(start);
                    }
                }
            });
        }
    });
    assert!(fell.lock().unwrap().is_empty(), "these fell, try each with MONKEY=<start> MONKEYS=1: {fell:?}");
}

/// Any place in it, somewhere deep.
fn spoil(value: &mut serde_json::Value, dice: &mut Dice) {
    use serde_json::{Value, json};
    let deeper = dice.roll(5) > 0;
    match value {
        Value::Array(all) if deeper && !all.is_empty() => {
            let at = dice.roll(all.len());
            spoil(&mut all[at], dice);
        }
        Value::Object(all) if deeper && !all.is_empty() => {
            let at = dice.roll(all.len());
            spoil(all.values_mut().nth(at).unwrap(), dice);
        }
        _ => *value = dice.one(&[json!(null), json!(-1), json!(1e300), json!(65535), json!(255), json!(1440), json!(0), json!("x"), json!(""), json!([]), json!({}), json!(true), json!([1, 2]), json!("one"), json!(i64::MAX), json!("\u{0}/..\\:*")]).clone(),
    }
}

/// Someone wrote in the files, or half of one is from another version.
#[test]
fn files_with_nonsense_in_them_never_stop_it() {
    use scenes::{dim::Dusk, ending::Timed, scene::{At, Back}, switch::Before};
    let mut kept = Kept::default();
    kept.scenes[2].at = Some(At { minute: 22 * 60, days: 127, until: Some(7 * 60) });
    (kept.scenes[2].bright, kept.scenes[2].dusk, kept.scenes[2].levels) = (Some(30), Some(Dusk::default()), vec![("two".into(), 20)]);
    (kept.scenes[0].starts, kept.scenes[0].leaves) = (Some(scenes::steam::app(3, "Star Drift")), true);
    kept.scenes[0].keys = Some(Keys { with: 3, key: b'P' });
    let mut pc = Pretend::for_show();
    let windows = pc.world().windows;
    pc.change(|w| w.windows = windows);
    kept.scenes[0].places = places::save(&mut pc, &[]).0;
    kept.scenes[0].puts = true;
    let before = Before { sound: Some(pc.world().sound), volumes: pc.world().volumes, bright: pc.world().bright, windows: kept.scenes[0].places.clone(), ..Before::default() };
    let back = Back { scene: Some("play".into()), before: before.clone() };
    let timed = Timed { since: 100, until: Some(400), back: back.clone(), left: before, with: Some(scene::App::new("Star Drift", "")), leaves: true, under: None };
    let now = Now { active: Some("night".into()), back: Some(back), timed: Some(timed) };
    let written = std::env::temp_dir().join(format!("scenes-nonsense-{}", std::process::id()));
    kept.save(&written).unwrap();
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(Kept::file(&written)).unwrap()).unwrap();
    let now = serde_json::to_value(&now).unwrap();
    std::fs::remove_dir_all(&written).unwrap();
    STAYS.store(true, std::sync::atomic::Ordering::Relaxed);
    let many = std::env::var("MONKEYS").ok().and_then(|n| n.parse().ok()).unwrap_or(60u64);
    for start in 1..=many {
        let dice = &mut Dice(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut kept, mut now) = (kept.clone(), now.clone());
        for _ in 0..=dice.roll(4) {
            spoil(&mut kept, dice);
            spoil(&mut now, dice);
        }
        let mut screen = Screen::new(1.0);
        std::fs::create_dir_all(&screen.folder).unwrap();
        std::fs::write(Kept::file(&screen.folder), kept.to_string()).unwrap();
        std::fs::write(Now::file(&screen.folder), now.to_string()).unwrap();
        let _diary = Diary(start, vec![format!("{kept}"), format!("{now}")]);
        screen.app = App::with(screen.ctx.clone(), screen.app.window, screen.folder.clone(), Source::MadeUp(screen.pc.clone()), mpsc::channel().1);
        screen.app.watch();
        screen.wait(0.1);
        let ids: Vec<String> = screen.app.kept.scenes.iter().map(|s| s.id.clone()).collect();
        assert!(!ids.is_empty());
        for id in &ids {
            screen.app.open_settings(Section::Scene(id.clone()));
            screen.wait(0.1);
            if screen.has("Screens") {
                let at = screen.place("Screens");
                press(&mut screen, at);
                screen.wait(0.1);
            }
        }
        screen.app.open_settings(Section::General);
        screen.wait(0.1);
        // What's written then can be read, and is the same.
        screen.app.keep();
        assert_eq!(Kept::load(&screen.folder).scenes, screen.app.kept.scenes);
        let id = dice.one(&ids).clone();
        screen.app.quietly_to(&id, Closing::Yes);
        screen.settle();
    }
}
