//! What scenes look like: choosing, adding, moving and removing pictures. The ones here are drawn on the spot.

use super::tests::{Screen, soon};
use super::*;
use eframe::egui::Event as E;
use scenes::backdrop::{Colours, Drawing, Frame, MOST};

/// The round button on a scene's picture that opens the page.
const DRESS: Pos2 = pos2(860.0 - 28.0 - 108.0, 33.0);
const EDGE: f32 = 192.0 + 24.0;

/// The middle of a tile: `line` 0 is for one's own, and 1 for the drawings if there's one line of one's own.
fn tile(line: usize, at: usize) -> Pos2 {
    pos2(EDGE + 92.0 + 33.0 + at as f32 * 76.0, 66.0 + 202.0 + 14.0 + 15.0 + 23.0 + line as f32 * 76.0)
}

fn colour(at: usize) -> Pos2 {
    pos2(EDGE + 92.0 + 14.0 + at as f32 * 61.75, 66.0 + 202.0 + 14.0 + 2.0 * 76.0 + 28.0)
}

const PREVIEW: Pos2 = pos2(520.0, 160.0);

fn dots(seed: u32, wide: u32, high: u32) -> image::RgbImage {
    image::RgbImage::from_fn(wide, high, |x, y| image::Rgb([(x * 255 / wide) as u8, (y * 255 / high) as u8, (seed * 40 % 256) as u8]))
}

fn file(screen: &Screen, name: &str, seed: u32) -> PathBuf {
    std::fs::create_dir_all(&screen.folder).unwrap();
    let path = screen.folder.join(name);
    dots(seed, 900, 900).save(&path).unwrap();
    path
}

fn kept(screen: &Screen, id: &str) -> (Option<Backdrop>, usize) {
    let kept = Kept::load(&screen.folder);
    (kept.scene(id).unwrap().view.clone(), kept.pictures.len())
}

fn add(screen: &mut Screen, seed: u32) {
    let path = file(screen, "mine.png", seed);
    screen.pc.change(|w| w.file = Some(path));
    let was = screen.app.kept.pictures.len();
    screen.click(tile(0, 0));
    soon(screen, "adding", |s| s.app.kept.pictures.len() > was);
    screen.wait(0.5);
}

fn dressing() -> Screen {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    screen.click(DRESS);
    assert!(screen.has("Play picture") && screen.has("Drawn"));
    screen
}

#[test]
fn a_drawing_and_its_colours_are_chosen() {
    let mut screen = dressing();
    screen.click(tile(1, 5));
    assert_eq!(kept(&screen, "play").0, Some(Backdrop::Drawn(Drawing::Peaks, Colours::Violet)), "in the colours it had");
    screen.click(colour(5));
    assert_eq!(kept(&screen, "play").0, Some(Backdrop::Drawn(Drawing::Peaks, Colours::Ice)));
    assert_eq!(Kept::load(&screen.folder).scene("play").unwrap().look, Look::Forest, "for versions that don't know it");
    // The one it began with is nothing special again.
    screen.click(tile(1, 0));
    screen.click(colour(0));
    assert_eq!((kept(&screen, "play").0, Kept::load(&screen.folder).scene("play").unwrap().look), (None, Look::Play));
    screen.key(Key::Escape);
    assert!(screen.has("Switch to Play"), "back on the scene");
}

#[test]
fn an_own_picture_is_added_moved_and_removed() {
    let mut screen = dressing();
    add(&mut screen, 1);
    let id = screen.app.kept.pictures[0].id.clone();
    assert_eq!(kept(&screen, "play"), (Some(Backdrop::Own(id.clone(), Frame::default())), 1));
    assert!(screen.has("Zoom") && screen.has("Drag to move"));
    // It's square here, so it only goes up and down.
    screen.drag(PREVIEW, PREVIEW + vec2(40.0, 80.0));
    let Some(Backdrop::Own(_, frame)) = kept(&screen, "play").0 else { panic!() };
    // 628 points wide in a place that's 205 high, so 423 are cut off.
    assert_eq!((frame.x, frame.zoom), (500, 100));
    assert!((i32::from(frame.y) - (500 - 80 * 1000 / 423)).abs() < 8, "it went with the pointer: {frame:?}");
    screen.drag(PREVIEW, PREVIEW + vec2(0.0, 300.0));
    screen.drag(PREVIEW, PREVIEW + vec2(0.0, 300.0));
    assert!(matches!(kept(&screen, "play").0, Some(Backdrop::Own(_, Frame { y: 0, .. }))), "no further than its edge");
    // The wheel makes it larger.
    screen.point(PREVIEW);
    screen.frame(vec![E::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 3.0), phase: egui::TouchPhase::Move, modifiers: Default::default() }]);
    screen.wait(0.8);
    assert!(matches!(kept(&screen, "play").0, Some(Backdrop::Own(_, Frame { zoom: 101.., .. }))), "{:?}", kept(&screen, "play"));
    // Another scene has it too, and then it goes.
    screen.press("Work");
    screen.click(DRESS);
    screen.click(tile(0, 1));
    assert_eq!(kept(&screen, "work").0, Some(Backdrop::Own(id.clone(), Frame::default())));
    let both = Kept::load(&screen.folder).scenes;
    screen.click(tile(0, 1) + vec2(30.0, -20.0));
    assert!(screen.has("Picture removed"));
    assert_eq!((kept(&screen, "play"), kept(&screen, "work")), ((None, 0), (None, 0)));
    screen.press("Undo");
    assert_eq!((Kept::load(&screen.folder).scenes, screen.app.kept.pictures.len()), (both, 1));
}

#[test]
fn pictures_are_dropped_and_pasted() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    let paths = [file(&screen, "a.png", 1), file(&screen, "b.png", 2)];
    screen.drop_files(&paths);
    soon(&mut screen, "dropping", |s| s.app.kept.pictures.len() == 2);
    let first = Own::from_file(&paths[0]).unwrap().id;
    soon(&mut screen, "showing", |s| s.app.kept.scenes[2].own().is_some());
    assert_eq!(kept(&screen, "night").0, Some(Backdrop::Own(first, Frame::default())), "the first of them");
    // The same one again isn't a second one.
    screen.drop_files(&paths[..1]);
    screen.settle();
    assert_eq!(screen.app.kept.pictures.len(), 2);
    screen.click(DRESS);
    let picture = egui::ColorImage::from_rgb([300, 200], dots(3, 300, 200).as_raw());
    screen.frame(vec![E::PasteImage(Arc::new(picture))]);
    soon(&mut screen, "pasting", |s| s.app.kept.pictures.len() == 3);
    assert_eq!(kept(&screen, "night").0.unwrap(), Backdrop::Own(screen.app.kept.pictures[0].id.clone(), Frame::default()));
}

#[test]
fn what_isnt_a_picture_says_so() {
    let mut screen = dressing();
    let path = screen.folder.join("words.png");
    std::fs::create_dir_all(&screen.folder).unwrap();
    std::fs::write(&path, "only words").unwrap();
    screen.drop_files(&[path]);
    soon(&mut screen, "refusing", |s| s.app.toast.is_some());
    screen.wait(0.5);
    assert!(screen.words().iter().any(|w| w.starts_with("That doesn’t work")), "{:?}", screen.words());
    assert!(!screen.app.settings.as_ref().unwrap().in_use());
    // Nobody chose one.
    screen.pc.change(|w| w.file = None);
    screen.click(tile(0, 0));
    soon(&mut screen, "choosing none", |s| !s.app.settings.as_ref().unwrap().in_use());
    assert_eq!(kept_or_none(&screen), 0);
}

fn kept_or_none(screen: &Screen) -> usize {
    Kept::load(&screen.folder).pictures.len()
}

#[test]
fn there_is_an_end_to_how_many() {
    let mut screen = dressing();
    for seed in 0..MOST as u32 {
        screen.app.picture_came("play", Some(Own::drawn(dots(seed, 64 + seed, 64).into())));
    }
    screen.wait(0.5);
    assert_eq!(screen.app.kept.pictures.len(), MOST);
    screen.app.picture_came("play", Some(Own::drawn(dots(9, 30, 30).into())));
    screen.wait(0.3);
    assert!(screen.app.kept.pictures.len() == MOST && screen.has("That’s all there’s room for. Remove one first"));
    assert!(screen.place("Zoom").y < SETTINGS.y - 20.0, "all of it fits on the page");
}

#[test]
fn a_broken_or_missing_own_picture_leaves_its_drawing() {
    let mut screen = Screen::new(1.0);
    std::fs::create_dir_all(&screen.folder).unwrap();
    let mut kept = Kept::default();
    kept.scenes[0].view = Some(Backdrop::Own("gone".into(), Frame::default()));
    kept.scenes[1].view = Some(Backdrop::Own("bad".into(), Frame::default()));
    kept.save(&screen.folder).unwrap();
    let path = Kept::file(&screen.folder);
    let text = std::fs::read_to_string(&path).unwrap().replace("\"pictures\": []", "\"pictures\": [{\"id\": \"bad\", \"picture\": \"aGVsbG8=\"}, 5, {\"id\": \"worse\", \"picture\": \"***\"}]");
    std::fs::write(&path, text).unwrap();
    screen.app.kept = Kept::load(&screen.folder);
    assert_eq!((screen.app.kept.scenes.len(), screen.app.kept.pictures.len()), (3, 1));
    screen.open(false);
    screen.wait(0.2);
    let app = &screen.app;
    assert_eq!([0, 1].map(|at| app.backdrop(&app.kept.scenes[at])), [Look::Play.into(), Look::Work.into()]);
}

#[test]
fn a_view_from_a_later_version_is_no_reason_to_lose_a_scene() {
    let screen = Screen::new(1.0);
    Kept::default().save(&screen.folder).unwrap();
    let path = Kept::file(&screen.folder);
    let text = std::fs::read_to_string(&path).unwrap().replacen("\"look\": \"Play\"", "\"look\": \"Play\", \"view\": {\"Hologram\": 4}", 1);
    std::fs::write(&path, text).unwrap();
    assert_eq!(Kept::load(&screen.folder).scenes, Kept::default().scenes);
}

#[test]
fn own_pictures_go_along_in_a_file() {
    let mut screen = dressing();
    add(&mut screen, 4);
    screen.app.kept.pictures.push(Own::drawn(dots(5, 40, 40).into()).unwrap());
    let bytes = screen.app.kept.export();
    let along = Kept::import_pictures(&bytes);
    assert_eq!(along, screen.app.kept.pictures[..1], "only what a scene shows");
    let file = screen.folder.join("mine.json");
    std::fs::write(&file, bytes).unwrap();
    let mut other = Screen::new(1.0);
    other.pc.change(|w| w.file = Some(file));
    other.settings(settings::Section::General);
    other.press("Load scenes from a file");
    soon(&mut other, "loading", |s| !s.app.kept.pictures.is_empty());
    other.settle();
    assert_eq!(Kept::load(&other.folder).scenes[0].own(), Some(along[0].id.as_str()));
}

#[test]
fn a_new_scene_is_two_clicks_away_from_the_menu() {
    let mut screen = Screen::new(1.0);
    screen.open(true);
    screen.press("Settings");
    screen.wait(0.5);
    screen.press("New scene");
    screen.wait(0.5);
    screen.write("Film");
    screen.key(Key::Enter);
    let kept = Kept::load(&screen.folder);
    assert_eq!((kept.scenes.len(), kept.scenes[3].name.as_str()), (4, "Film"));
}

/// Every new scene looks different for as long as there are others.
#[test]
fn new_scenes_look_different() {
    let mut kept = Kept::default();
    for _ in 0..7 {
        kept.add();
    }
    let views: HashSet<Backdrop> = kept.scenes.iter().map(Scene::backdrop).collect();
    assert_eq!(views.len(), 10);
}

#[test]
fn it_moves_only_while_its_looked_at() {
    let mut screen = dressing();
    add(&mut screen, 1);
    screen.point(pos2(300.0, 560.0));
    screen.wait(1.5);
    assert!(screen.delay > Duration::from_millis(500), "the page rests too: {:?}", screen.delay);
    screen.key(Key::Escape);
    screen.key(Key::Escape);
    screen.open(false);
    screen.point(pos2(2.0, 2.0));
    screen.wait(1.5);
    assert!(screen.delay > Duration::from_millis(500), "still at rest: {:?}", screen.delay);
    screen.point(screen.place("Play"));
    assert!(screen.delay < Duration::from_millis(100));
    screen.wait(25.0);
    assert!(screen.delay < Duration::from_millis(100), "still being looked at");
    // The mouse was left there. It comes to rest, until someone's back.
    screen.wait(8.0);
    assert!(screen.delay > Duration::from_millis(500) && screen.app.lives.is_empty(), "{:?}", screen.delay);
    screen.point(screen.place("Play") + vec2(3.0, 0.0));
    assert!(screen.delay < Duration::from_millis(100));
}

/// `SCENES_PICTURES=<folder> SCENES_PHOTOS=<folder> cargo test dressed -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn dressed() {
    let folder = PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    let photos = PathBuf::from(std::env::var_os("SCENES_PHOTOS").expect("SCENES_PHOTOS says where they are"));
    let save = |name: &str, screen: &Screen| screen.paper.draw(&screen.ctx, screen.size(), 2.0, Color32::from_rgb(0x4A, 0x45, 0x66)).save(folder.join(format!("{name}.png"))).unwrap();
    let mut screen = Screen::new(2.0);
    screen.settings(Screen::scene("play"));
    save("p0 scene", &screen);
    screen.click(DRESS);
    screen.point(pos2(300.0, 28.0));
    save("p1 empty", &screen);
    screen.click(tile(1, 5));
    screen.click(colour(5));
    screen.point(pos2(300.0, 28.0));
    save("p2 peaks", &screen);
    for name in ["lights", "beach", "ridges"] {
        screen.app.picture_came("play", Some(Own::from_file(&photos.join(format!("{name}.jpg")))));
    }
    screen.wait(0.6);
    save("p3 own", &screen);
    screen.point(tile(0, 2));
    save("p4 pointed at", &screen);
    let own: Vec<String> = screen.app.kept.pictures.iter().map(|own| own.id.clone()).collect();
    screen.app.kept.scenes[1].wear(Backdrop::Own(own[1].clone(), Frame::default()));
    let id = screen.app.kept.add();
    screen.app.kept.scenes[3].name = "Film".into();
    screen.app.kept.scenes[3].wear(Backdrop::Drawn(Drawing::Sea, Colours::Ember));
    let two = screen.app.kept.add();
    screen.app.kept.scenes[4].name = "Stream".into();
    screen.app.kept.scenes[4].wear(Backdrop::Own(own[2].clone(), Frame::default()));
    screen.hover_files(true);
    screen.wait(0.3);
    save("p5 dropping", &screen);
    screen.hover_files(false);
    screen.key(Key::Escape);
    save("p6 back", &screen);
    screen.key(Key::Escape);
    screen.app.now.active = Some(two);
    screen.open(false);
    save("p7 popup", &screen);
    screen.open(true);
    save("p8 menu", &screen);
    let _ = id;
}

/// A dot of the sky, away from anything written or pressed.
fn sky(screen: &Screen, at: Pos2) -> [u8; 3] {
    let dot = screen.paper.draw(&screen.ctx, vec2(SETTINGS.x, at.y + 1.0), 1.0, Color32::BLACK).get_pixel(at.x as u32, at.y as u32).0;
    [dot[0], dot[1], dot[2]]
}

/// Clicks there, and looks at one dot in every frame until all is still. How far it ever was from what it came to be.
fn strayed(screen: &mut Screen, click: Pos2, at: Pos2) -> u8 {
    screen.quick(click);
    let mut seen = Vec::new();
    for _ in 0..24 {
        screen.frame(Vec::new());
        seen.push(sky(screen, at));
    }
    screen.wait(0.5);
    let last = sky(screen, at);
    seen.iter().flat_map(|dot| dot.iter().zip(last).map(|(a, b)| a.abs_diff(b))).max().unwrap()
}

#[test]
fn no_other_picture_flashes_by() {
    const BACK: Pos2 = pos2(EDGE + 6.0, 33.0);
    const BANNER: Pos2 = pos2(480.0, 8.0);
    const LARGE: Pos2 = pos2(480.0, 70.0);
    let mut screen = Screen::new(1.0);
    // From a bright scene to a dark one, so that a wrong one shows.
    screen.settings(Screen::scene("work"));
    screen.press("Night");
    // Back from the page for its picture, with another picture and with the same.
    screen.click(DRESS);
    screen.click(tile(1, 5));
    let far = strayed(&mut screen, BACK, BANNER);
    assert!(far < 12, "back from another picture: {far}");
    screen.click(DRESS);
    let far = strayed(&mut screen, BACK, BANNER);
    assert!(far < 12, "back from the same one: {far}");
    // Back from a list of apps.
    let add = screen.place("Add");
    screen.click(add - vec2(0.0, 30.0));
    assert!(screen.has("Night opens"));
    let far = strayed(&mut screen, BACK, BANNER);
    assert!(far < 12, "back from a list: {far}");
    // The large picture doesn't begin with that of the scene it was last open for. It fades in over what was there, so only
    // from near black, or near what it is.
    screen.press("Work");
    screen.click(DRESS);
    screen.click(BACK);
    screen.press("Night");
    screen.quick(DRESS);
    let mut brightest = 0;
    for _ in 0..24 {
        screen.frame(Vec::new());
        brightest = brightest.max(sky(&screen, LARGE)[2]);
    }
    screen.wait(0.5);
    let last = sky(&screen, LARGE)[2];
    assert!(brightest <= last + 12, "the last scene's: {brightest}, and then {last}");
    // From there to another scene, whose page never had the first one's picture on it.
    let work = screen.place("Work");
    let far = strayed(&mut screen, work, BANNER);
    assert!(far < 12, "from the page of one to another scene: {far}");
}

/// Clicks there, and gives back what this box looks like in every frame until all is still.
fn film(screen: &mut Screen, click: Pos2, area: Rect) -> Vec<image::RgbaImage> {
    screen.quick(click);
    let frame = |screen: &mut Screen| {
        screen.frame(Vec::new());
        let whole = screen.paper.draw(&screen.ctx, screen.size(), 1.0, Color32::BLACK);
        image::imageops::crop_imm(&whole, area.left() as u32, area.top() as u32, area.width() as u32, area.height() as u32).to_image()
    };
    (0..20).map(|_| frame(screen)).collect()
}

fn apart(a: &[image::RgbaImage], b: &[image::RgbaImage]) -> u8 {
    a.iter().zip(b).flat_map(|(a, b)| a.iter().zip(b.iter()).map(|(a, b)| a.abs_diff(*b))).max().unwrap()
}

#[test]
fn no_other_choice_shows_for_a_moment() {
    const BELOW: Rect = Rect::from_min_max(pos2(EDGE, 125.0), pos2(850.0, 500.0));
    let start = |section| {
        let mut screen = Screen::new(1.0);
        // Everything that can be chosen is another for Night, its sound and its screens too.
        (screen.app.kept.scenes[0].sound, screen.app.kept.scenes[0].bright) = (false, Some(20));
        screen.settings(section);
        screen
    };
    let night = |screen: &Screen| screen.place("Night");
    // The way it comes when nothing was seen before it.
    let mut plain = start(settings::Section::General);
    let to = night(&plain);
    let page = film(&mut plain, to, BELOW);
    plain.wait(0.5);
    let dress = film(&mut plain, DRESS, BELOW);

    let mut screen = start(Screen::scene("play"));
    screen.click(DRESS);
    let to = night(&screen);
    let far = apart(&film(&mut screen, to, BELOW), &page);
    assert!(far < 3, "from another scene's picture page: {far}");
    screen.press("Play");
    let far = apart(&film(&mut screen, to, BELOW), &page);
    assert!(far < 3, "what another scene does: {far}");
    screen.wait(0.5);
    let far = apart(&film(&mut screen, DRESS, BELOW), &dress);
    assert!(far < 3, "the ring of another scene's picture: {far}");
    // Closed in between, too.
    screen.app.close();
    screen.settings(Screen::scene("play"));
    screen.click(DRESS);
    screen.app.close();
    screen.settings(Screen::scene("night"));
    let far = apart(&film(&mut screen, DRESS, BELOW), &dress);
    assert!(far < 3, "after closing: {far}");
}

#[test]
fn what_only_the_settings_show_is_let_go_with_them() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    let popup = (screen.app.views.len(), screen.app.faces.len(), screen.paper.many());
    assert!(popup.0 == 3 && popup.1 > 0, "{popup:?}");
    screen.settings(Screen::scene("play"));
    screen.click(DRESS);
    assert!(screen.app.views.len() > popup.0 && screen.paper.many() > popup.2 + 8);
    screen.app.close();
    screen.open(false);
    // Nothing of the popup has to be made again.
    assert_eq!((screen.app.views.len(), screen.app.faces.len(), screen.paper.many()), popup);
}
