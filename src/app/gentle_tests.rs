//! What someone new gets, and that nobody else notices.

use super::tests::{Screen, soon};
use super::*;
use scenes::{pretend::World, scene::Screens};

/// The way the app starts, on a PC with these.
fn started(screen: &mut Screen, installed: &[&str]) {
    screen.pc.change(|w| w.installed = installed.iter().map(|name| (*name).into()).collect());
    screen.app.begin_gently();
}

fn opens(scenes: &[Scene]) -> Vec<Vec<&str>> {
    scenes.iter().map(|s| s.opens.iter().map(|app| app.name.as_str()).collect()).collect()
}

#[test]
fn someone_new_only_gets_what_is_on_the_pc() {
    let mut screen = Screen::new(1.0);
    started(&mut screen, &["Firefox", "Steam", "Spotify", "Zoom"]);
    let kept = Kept::load(&screen.folder);
    assert!(kept.gentle && kept == screen.app.kept, "it's written down at once");
    assert_eq!(opens(&kept.scenes), [vec!["Steam", "Spotify"], vec!["Firefox"], vec!["Spotify"]]);
    assert!(kept.scenes.iter().all(|s| s.closes.is_empty() && !s.sound && !s.display));
    // What was thought of for them is there once they're switched on.
    assert_eq!((kept.scenes[2].volume, kept.scenes[2].screens), (25, Screens::Main));
    // Something else is installed later, and the scenes stay.
    screen.pc.change(|w| w.installed.push("Discord".into()));
    screen.app.begin_gently();
    assert_eq!(Kept::load(&screen.folder), kept);
}

#[test]
fn the_first_click_of_someone_new_leaves_the_pc_alone() {
    let mut screen = Screen::new(1.0);
    // One screen, no headset and no sound in the monitor: that gave up to four warnings before.
    screen.pc.change(|w| {
        (w.on, w.connected, w.away) = (1, 1, vec!["two".into()]);
        w.outputs.retain(|o| o.id == "mic");
        w.open = vec!["Steam".into(), "Discord".into()];
    });
    started(&mut screen, &["Chrome", "Steam", "Discord", "Spotify"]);
    let was = screen.pc.world();
    screen.open(false);
    for name in ["Work", "Night", "Play"] {
        screen.press(name);
        screen.settle();
        assert!(screen.app.skipped.is_empty() && screen.app.question.is_none() && screen.app.toast.is_none(), "{name}: {:?}", screen.app.skipped);
    }
    let World { sound, volumes, bright, on, .. } = screen.pc.world();
    assert_eq!((sound, volumes, bright, on), (was.sound, was.volumes, was.bright, was.on));
    let log = screen.log();
    assert!(!log.is_empty() && log.iter().all(|l| l.starts_with("open")), "{log:?}");
}

#[test]
fn a_scene_with_nothing_in_it_opens_its_page() {
    let mut screen = Screen::new(1.0);
    started(&mut screen, &["Chrome"]);
    screen.open(false);
    assert_eq!(screen.words().iter().filter(|w| **w == "Choose what it does").count(), 2, "Play and Night");
    screen.press("Night");
    screen.settle();
    assert!(screen.app.settings.as_ref().is_some_and(|s| s.section == Screen::scene("night")));
    assert!(screen.app.now.active.is_none() && screen.log().is_empty());
    // With something in it, it's a scene like any other.
    screen.app.close();
    screen.app.kept.scenes[2].sound = true;
    screen.open(false);
    screen.press("Night");
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("night"));
}

#[test]
fn whoever_was_here_before_keeps_everything() {
    // Any one of the files says so, also one that can't be read.
    for (at, text) in [(0, "{\"scenes\": []}"), (0, "broken"), (1, "{\"active\": \"play\"}"), (2, "{}")] {
        let mut screen = Screen::new(1.0);
        let file = screen.app.files()[at].clone();
        std::fs::create_dir_all(&screen.folder).unwrap();
        std::fs::write(&file, text).unwrap();
        screen.app.kept = Kept::load(&screen.folder);
        started(&mut screen, &["Chrome"]);
        assert_eq!(screen.app.kept, Kept::default(), "{text}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text, "not touched");
    }
    // The way 0.5.0 writes it, without a word about this.
    let mut screen = Screen::new(1.0);
    let mut mine = Kept::default();
    (mine.scenes[0].volume, mine.anchor) = (77, Some((5, 6)));
    mine.save(&screen.folder).unwrap();
    let path = Kept::file(&screen.folder);
    let mut old: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("gentle").unwrap();
    let old = serde_json::to_vec_pretty(&old).unwrap();
    std::fs::write(&path, &old).unwrap();
    screen.app.kept = Kept::load(&screen.folder);
    started(&mut screen, &[]);
    assert_eq!(screen.app.kept, mine);
    assert_eq!(std::fs::read(&path).unwrap(), old);
}

#[test]
fn original_scenes_are_the_ones_someone_began_with() {
    let mut screen = Screen::new(1.0);
    started(&mut screen, &["Chrome", "Discord"]);
    let first = screen.app.kept.scenes.clone();
    screen.app.kept.scenes[0].name = "Games".into();
    screen.app.kept.scenes[1].opens.clear();
    screen.settings(settings::Section::General);
    screen.press("Advanced options");
    screen.press("Original scenes");
    screen.press("Replace");
    soon(&mut screen, "the original ones", |s| s.app.kept.scenes == first);
    screen.settle();
    assert!(screen.has(ORIGINAL) && Kept::load(&screen.folder).scenes == first);
    screen.press("Undo");
    assert_eq!(screen.app.kept.scenes[0].name, "Games");
}

#[test]
fn what_was_changed_before_windows_answered_stays() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.scenes = Kept::gentle(&[]);
    screen.app.kept.scenes[0].name = "Games".into();
    let full = Kept::gentle(&[scene::App::new("Chrome", "chrome.exe"), scene::App::new("Steam", "steam.exe")]);
    screen.app.finder.0.send(Found::Gentle(full)).unwrap();
    screen.settle();
    assert_eq!(screen.app.kept.scenes[0].name, "Games");
    assert_eq!(opens(&screen.app.kept.scenes), [vec![], vec!["Chrome"], Vec::<&str>::new()]);
}

/// `SCENES_PICTURES=<folder> cargo test newcomer -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn newcomer() {
    let folder = PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    let save = |name: &str, screen: &Screen| screen.paper.draw(&screen.ctx, screen.size(), 2.0, Color32::from_rgb(0x4A, 0x45, 0x66)).save(folder.join(format!("{name}.png"))).unwrap();
    for (name, installed) in [("n1 some", &["Chrome", "Steam", "Discord", "Spotify"][..]), ("n2 few", &["Microsoft Edge"][..])] {
        let mut screen = Screen::new(2.0);
        started(&mut screen, installed);
        screen.open(false);
        save(name, &screen);
        screen.press("Night");
        screen.settle();
        save(&format!("{name}, Night pressed"), &screen);
    }
}
