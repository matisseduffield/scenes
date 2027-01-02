//! The windows without a window: frames are run by hand on a made-up PC, and what's drawn is read back.

use super::pictures::Paper;
use super::*;
use eframe::egui::{Event as E, RawInput, Shape};
use settings::Section;

pub struct Screen {
    pub ctx: egui::Context,
    pub app: App,
    pub pc: Pretend,
    tell: mpsc::Sender<Event>,
    held: Option<mpsc::Sender<News>>,
    time: f64,
    pub texts: Vec<(String, Rect)>,
    pub paper: Paper,
    pub delay: Duration,
    pub folder: PathBuf,
    dropped: Vec<PathBuf>,
    over: bool,
}

impl Screen {
    pub fn new(scale: f32) -> Self {
        static MANY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!("scenes-app-{}-{}", std::process::id(), MANY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&folder);
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(scale);
        look::style(&ctx);
        ctx.options_mut(|o| o.warn_on_id_clash = true);
        let (tell, events) = mpsc::channel();
        let window = Window::of(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let pc = Pretend::default();
        let mut app = App::with(ctx.clone(), window, folder.clone(), Source::MadeUp(pc.clone()), events);
        app.free = || i32::MAX;
        Self { ctx, app, pc, tell, held: None, time: 0.0, texts: Vec::new(), paper: Paper::default(), delay: Duration::MAX, folder, dropped: Vec::new(), over: false }
    }

    pub fn open(&mut self, menu: bool) {
        self.tell.send(Event::Opened { menu }).unwrap();
        self.frame(Vec::new());
        self.tell.send(Event::Shown).unwrap();
        self.settle();
    }

    pub fn settings(&mut self, section: Section) {
        self.open(false);
        self.app.open_settings(section);
        self.settle();
    }

    /// Until everything that runs on the side is done.
    pub fn settle(&mut self) {
        // A busy PC may take its time.
        let since = std::time::Instant::now();
        loop {
            self.frame(Vec::new());
            if self.app.run.is_none() && !self.app.fetching && self.app.wanted.is_empty() && !(self.app.settings.is_some() && self.app.outputs.is_empty()) {
                break;
            }
            assert!(since.elapsed() < Duration::from_secs(60), "something on the side is still not done");
            std::thread::sleep(Duration::from_millis(5));
        }
        self.wait(0.6);
    }

    /// A switch that stays at this step.
    pub fn hold(&mut self, id: &str, step: Step) {
        let (send, news) = mpsc::channel();
        self.held = Some(send);
        self.app.run = Some(Run { id: Some(id.into()), step: Some(step), after: false, back: false, way: None, puts: false, over: None, news });
        self.wait(0.8);
    }

    pub fn tell(&self, event: Event) {
        self.tell.send(event).unwrap();
    }

    /// A switch that has only just begun.
    pub fn begin(&mut self, id: &str, step: Step) {
        let (send, news) = mpsc::channel();
        self.held = Some(send);
        motion::jump(&self.ctx, progress(), 0.0);
        forget_words(&self.ctx, step_words());
        self.app.run = Some(Run { id: Some(id.into()), step: Some(step), after: false, back: false, way: None, puts: false, over: None, news });
    }

    pub fn step(&mut self, step: Step) {
        self.held.as_ref().unwrap().send(News::Step(step)).unwrap();
    }

    /// Clicks there without waiting for what comes of it.
    pub fn quick(&mut self, at: Pos2) {
        self.point(at);
        self.button(at, true);
        self.button(at, false);
    }

    pub fn size(&self) -> Vec2 {
        if self.app.settings.is_some() { SETTINGS } else { self.app.whole() + vec2(0.0, self.app.extra()) }
    }

    pub fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            self.frame(Vec::new());
        }
    }

    pub fn frame(&mut self, events: Vec<E>) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size())), time: Some(self.time), events, focused: true, ..Default::default() };
        input.dropped_files = std::mem::take(&mut self.dropped).into_iter().map(|path| Arc::new(Dropped(path)) as egui::DroppedFileHandle).collect();
        if self.over {
            input.hovered_files.push(Default::default());
        }
        input.viewports.entry(input.viewport_id).or_default().focused = Some(true);
        self.app.take_events();
        let out = self.ctx.clone().run_ui(input, |ui| self.app.draw(ui));
        self.delay = out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX);
        self.texts.clear();
        fn read(shape: &Shape, clip: Rect, texts: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Vec(all) => all.iter().for_each(|s| read(s, clip, texts)),
                Shape::Text(t) if !t.galley.text().is_empty() && t.opacity_factor > 0.05 && clip.intersects(t.visual_bounding_rect()) => texts.push((t.galley.text().to_owned(), t.visual_bounding_rect().intersect(clip))),
                _ => {}
            }
        }
        for shape in &out.shapes {
            read(&shape.shape, shape.clip_rect, &mut self.texts);
        }
        self.paper.take(out.textures_delta, out.shapes);
        assert!(!self.texts.iter().any(|(t, _)| t.contains('🔥') || t.contains("use of")), "two things share an id: {:?}", self.words());
    }

    pub fn drop_files(&mut self, files: &[PathBuf]) {
        self.dropped = files.to_vec();
        self.frame(Vec::new());
    }

    pub fn hover_files(&mut self, over: bool) {
        self.over = over;
    }

    pub fn point(&mut self, at: Pos2) {
        self.frame(vec![E::PointerMoved(at)]);
        self.wait(0.4);
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![E::PointerMoved(at), E::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }

    pub fn click(&mut self, at: Pos2) {
        self.point(at);
        self.button(at, true);
        self.button(at, false);
        self.wait(0.5);
    }

    pub fn place(&self, words: &str) -> Pos2 {
        self.texts.iter().find(|(t, _)| t == words).unwrap_or_else(|| panic!("{words} isn't in {:?}", self.words())).1.center()
    }

    pub fn press(&mut self, words: &str) {
        self.click(self.place(words));
    }

    pub fn press_first(&mut self, words: &str) {
        self.press(words);
    }

    pub fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![E::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }]);
        }
        self.wait(0.4);
    }

    /// Both held down with a letter or digit.
    pub fn chord(&mut self, key: Key, modifiers: egui::Modifiers) {
        self.frame(vec![E::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.wait(0.4);
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.point(from);
        self.button(from, true);
        for step in 1..=20 {
            self.frame(vec![E::PointerMoved(from + (to - from) * step as f32 / 20.0)]);
        }
        self.wait(0.3);
        self.button(to, false);
        self.wait(0.4);
    }

    pub fn scroll_down(&mut self) {
        self.scroll(-30.0);
    }

    pub fn scroll_up(&mut self) {
        self.scroll(30.0);
    }

    fn scroll(&mut self, lines: f32) {
        self.frame(vec![E::PointerMoved(pos2(500.0, 400.0))]);
        self.frame(vec![E::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, lines), phase: egui::TouchPhase::Move, modifiers: Default::default() }]);
        self.wait(0.5);
    }

    pub fn select_all(&mut self) {
        self.chord(Key::A, egui::Modifiers::COMMAND);
    }

    pub fn log(&self) -> Vec<String> {
        self.pc.world().log
    }

    pub fn write(&mut self, text: &str) {
        self.frame(vec![E::Text(text.into())]);
        self.wait(0.4);
    }

    pub fn words(&self) -> Vec<&str> {
        self.texts.iter().map(|(t, _)| t.as_str()).collect()
    }

    pub fn has(&self, words: &str) -> bool {
        self.words().contains(&words)
    }

    pub fn scene(id: &str) -> Section {
        Section::Scene(id.into())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// The two round buttons on a scene's picture.
const COPY: Pos2 = pos2(860.0 - 28.0 - 72.0, 33.0);
const BIN: Pos2 = pos2(860.0 - 28.0 - 36.0, 33.0);

#[test]
fn a_click_switches_and_the_pill_goes_back() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.press("Play");
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
    assert!(screen.has("Go back"), "there was no scene before: {:?}", screen.words());
    screen.press("Night");
    screen.settle();
    screen.press("Close");
    screen.settle();
    assert!(screen.has("Go back to Play") && !screen.has("Go back"));
    assert_eq!((screen.pc.world().on, screen.pc.world().sound.main), (1, "game".into()));
    screen.press("Go back to Play");
    screen.settle();
    assert_eq!(screen.app.now, Now { active: Some("play".into()), back: None, timed: None });
    assert_eq!(screen.pc.world().on, 2);
    assert_eq!(screen.pc.world().volumes[1], ("game".into(), 80), "as Play had it");
    assert_eq!(Now::load(&screen.folder), screen.app.now);
}

#[test]
fn the_way_back_is_still_there_after_a_restart() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.press("Night");
    screen.settle();
    let again = App::with(screen.ctx.clone(), screen.app.window, screen.folder.clone(), Source::MadeUp(screen.pc.clone()), mpsc::channel().1);
    assert_eq!(again.now, screen.app.now);
    assert!(again.now.back.is_some());
}

#[test]
fn it_says_what_it_is_doing() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.hold("night", Step::Closing("Steam".into()));
    assert!(screen.has("Closing Steam"));
    // Nothing else can be started meanwhile.
    screen.press("Play");
    assert!(screen.pc.world().log.is_empty());
}

#[test]
fn an_app_that_stays_open_can_be_left_or_asked_again() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.ask = false;
    screen.pc.change(|w| {
        w.open = vec!["Discord".into()];
        w.stubborn = vec!["Discord".into()];
    });
    screen.open(false);
    screen.press("Night");
    screen.settle();
    assert!(screen.has("Discord is still open") && screen.has("Leave it"));
    screen.press("Try again");
    screen.settle();
    assert!(screen.has("Discord is still open"), "it said no twice");
    screen.pc.change(|w| w.stubborn.clear());
    screen.press("Try again");
    screen.settle();
    assert!(!screen.has("Discord is still open"));
    assert!(!screen.pc.world().open.contains(&"Discord".into()));

    screen.pc.change(|w| {
        w.open = vec!["Discord".into()];
        w.stubborn = vec!["Discord".into()];
    });
    screen.press("Night");
    screen.settle();
    screen.press("Leave it");
    assert!(!screen.has("Discord is still open") && screen.has("Night"));
    assert!(screen.pc.world().open.contains(&"Discord".into()));
}

#[test]
fn what_is_missing_is_said_until_it_closes() {
    let mut screen = Screen::new(1.0);
    screen.pc.change(|w| w.outputs.truncate(1));
    screen.open(false);
    let before = screen.size();
    screen.press("Play");
    screen.settle();
    assert!(screen.has("No headset found"));
    assert!(screen.size().y > before.y);
    screen.key(Key::Escape);
    screen.open(false);
    assert!(!screen.has("No headset found"));
}

#[test]
fn nothing_is_drawn_again_once_it_is_still() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.wait(1.0);
    assert_eq!(screen.delay, Duration::MAX, "the popup rests");
    for section in [Screen::scene("play"), Section::General, Section::About] {
        let mut screen = Screen::new(1.0);
        screen.settings(section.clone());
        screen.wait(1.0);
        assert_eq!(screen.delay, Duration::MAX, "{section:?} rests");
    }
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.press("Play");
    screen.settle();
    screen.key(Key::Escape);
    screen.wait(0.5);
    assert_eq!(screen.delay, Duration::MAX, "closed after a switch");
}

#[test]
fn a_scene_is_changed_and_kept() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    screen.press("Speakers");
    screen.press("Screens");
    screen.press("Main only");
    screen.press("Sound and apps");
    screen.settle();
    let scene = Kept::load(&screen.folder).scene("play").unwrap().clone();
    assert_eq!((scene.speaker, scene.screens), (Speaker::Speakers, Screens::Main));
    // The middle of the slider.
    screen.click(pos2(192.0 + 24.0 + 14.0 + (620.0 - 64.0) / 2.0, 112.0 + 14.0 + 117.0));
    assert_eq!(Kept::load(&screen.folder).scene("play").unwrap().volume, 50);
    assert!(screen.pc.world().log.is_empty(), "changing a scene isn't switching to it");
}

#[test]
fn apps_are_added_and_taken_off() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    screen.press_first("Add");
    screen.settle();
    assert!(screen.has("Night opens"));
    screen.write("sla");
    assert!(screen.has("Slack") && !screen.has("Zoom"));
    screen.press("Slack");
    let opens = |screen: &Screen| Kept::load(&screen.folder).scene("night").unwrap().opens.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    assert_eq!(opens(&screen), ["Spotify", "Slack"]);
    screen.key(Key::Escape);
    let at = screen.place("Slack") + vec2(16.0, -47.0);
    screen.click(at);
    assert_eq!(opens(&screen), ["Spotify"]);
}

#[test]
fn an_app_is_never_opened_and_closed_by_one_scene() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    screen.press_first("Add");
    screen.settle();
    screen.write("disc");
    screen.press("Discord");
    let scene = screen.app.kept.scene("night").unwrap();
    assert!(scene.opens.iter().any(|a| a.name == "Discord") && scene.closes.iter().all(|a| a.name != "Discord"));
}

#[test]
fn a_new_scene_is_named_and_removed() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    screen.press("New scene");
    screen.write("Film");
    screen.key(Key::Enter);
    assert_eq!(screen.app.kept.scenes[3].name, "Film");
    assert!(screen.has("Switch to Film"));
    screen.click(BIN);
    assert!(screen.has("Remove Film?"));
    screen.press("Keep");
    assert_eq!(screen.app.kept.scenes.len(), 4);
    screen.click(BIN);
    screen.press("Remove");
    assert_eq!(Kept::load(&screen.folder).scenes.len(), 3);
    assert!(screen.has("Switch to Night") && screen.has("Film removed"));
    screen.press("Undo");
    assert_eq!(Kept::load(&screen.folder).scenes[3].name, "Film");
    // It fades first.
    std::thread::sleep(Duration::from_millis(230));
    screen.frame(Vec::new());
    assert!(!screen.has("Film removed"));
}

#[test]
fn starting_with_windows_is_only_pretended() {
    let mut screen = Screen::new(1.0);
    screen.settings(Section::General);
    screen.press("Start with Windows");
    assert!(screen.app.along);
    assert!(!platform::starts_with_windows());
}

#[test]
fn the_banner_switches() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    screen.press("Switch to Night");
    screen.settle();
    assert!(screen.has("On now"));
}

#[test]
fn on_a_low_screen_all_of_the_settings_are_smaller() {
    // As high as a usual screen at 200%, without its bar.
    const LOW: (i32, i32) = (1920, 984);
    let mut s = Screen::new(2.0);
    s.app.room = |_| Some(LOW);
    s.open(false);
    assert_eq!(s.ctx.pixels_per_point(), 2.0);
    s.settings(Section::General);
    let size = SETTINGS * s.ctx.pixels_per_point();
    assert!(size.y <= LOW.1 as f32 + 0.5 && size.y > LOW.1 as f32 - 2.0, "{size}");
    assert!(s.delay > Duration::from_secs(3600), "it settles at that");
    // On a screen with room for it they're as big as ever, and so is the popup.
    s.app.room = |_| Some((3840, 2064));
    s.wait(0.1);
    assert_eq!(s.ctx.pixels_per_point(), 2.0);
    s.app.room = |_| Some(LOW);
    s.wait(0.1);
    assert!(s.ctx.pixels_per_point() < 2.0);
    s.app.close();
    s.open(false);
    assert_eq!(s.ctx.pixels_per_point(), 2.0);
}

#[cfg(windows)]
/// A backup may hold them for longer than anyone waits at the start.
#[test]
fn files_that_were_held_at_the_start_come_back_and_are_never_written_over() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut s = Screen::new(1.0);
    let mut mine = Kept::default();
    mine.scenes.truncate(2);
    mine.scenes[0].name = "Mine".into();
    mine.save(&s.folder).unwrap();
    let on = Now { active: Some("work".into()), back: Some(Back { scene: Some("play".into()), before: Default::default() }), timed: None };
    on.save(&s.folder).unwrap();
    let hold = |file| std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap();
    let held = [hold(Kept::file(&s.folder)), hold(Now::file(&s.folder))];
    (s.app.kept, s.app.now) = (Kept::load(&s.folder), Now::load(&s.folder));
    s.app.wait_for_files();
    s.open(false);
    assert!(s.has("Night") && !s.has("Mine"));
    s.app.kept.loud = 40;
    s.app.keep();
    s.frame(Vec::new());
    assert!(s.app.toast.as_ref().unwrap().words.starts_with("Not saved"));
    drop(held);
    // Also with nobody touching it.
    soon(&mut s, "they're read", |s| s.app.kept.scenes[0].name == "Mine");
    s.settle();
    assert!(s.has("Mine") && s.has("Your scenes are back"));
    assert_eq!((&s.app.kept, &s.app.now), (&mine, &on));
    assert_eq!(Kept::load(&s.folder), mine);
    s.app.kept.loud = 30;
    s.app.keep();
    assert_eq!(Kept::load(&s.folder).loud, 30);
}

#[cfg(windows)]
#[test]
fn a_change_made_while_the_file_was_held_gives_way_to_what_is_in_it() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut s = Screen::new(1.0);
    let mut mine = Kept::default();
    mine.scenes[0].name = "Mine".into();
    mine.save(&s.folder).unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(Kept::file(&s.folder)).unwrap();
    s.app.kept = Kept::load(&s.folder);
    drop(held);
    // It doesn't go to a scene that only stood in for the real one, either.
    s.app.switch_to("play");
    assert!(s.app.run.is_none() && s.pc.world().log.is_empty());
    assert_eq!(s.app.kept, mine);
}

#[test]
fn many_scenes_scroll() {
    let mut screen = Screen::new(1.0);
    for _ in 0..12 {
        screen.app.kept.add();
    }
    screen.open(false);
    assert!(screen.size().y < 620.0);
    screen.app.open_settings(Section::General);
    screen.settle();
    assert!(screen.has("About") && !screen.has("Quit"), "leaving is in the icon's own menu");
}

/// What a bar like Windows' own leaves on usual laptops: 1920 x 1080 at 200%, 1366 x 768 at 150% and at 125%.
#[test]
fn on_a_low_screen_all_of_the_popup_can_be_reached() {
    let screens: [(f32, fn() -> i32, usize); 4] = [(2.0, || 1080 - 96 - 32, 4), (1.5, || 768 - 72 - 24, 4), (1.25, || 768 - 60 - 20, 5), (1.0, || 1080 - 48 - 16, 5)];
    for (scale, free, seen) in screens {
        let mut s = Screen::new(scale);
        while s.app.kept.scenes.len() < 5 {
            s.app.kept.add();
        }
        s.app.kept.scenes[4].name = "Lowest".into();
        s.app.free = free;
        s.open(false);
        let fits = |s: &Screen| (s.app.whole().y - 2.0 * ROOM) * scale <= free() as f32 + 0.5;
        assert!(fits(&s), "{} at {scale}", s.app.whole());
        assert_eq!(s.app.in_view(), seen, "at {scale}");
        // The last one is there after scrolling, and can be pressed.
        s.frame(vec![E::PointerMoved(pos2(ROOM + 60.0, ROOM + 90.0))]);
        s.frame(vec![E::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -30.0), phase: egui::TouchPhase::Move, modifiers: Default::default() }]);
        s.settle();
        s.press("Lowest");
        s.settle();
        s.app.close();
        // With something to say under them there's less room still.
        s.app.skipped = vec!["Discord didn’t want to close, so it’s still open".into(), "The second monitor isn’t there".into()];
        s.wait(0.1);
        assert!(fits(&s), "{} at {scale}", s.app.whole());
    }
}

#[test]
fn a_choice_of_output_is_kept_and_a_guess_is_not() {
    let mut screen = Screen::new(1.0);
    screen.settings(Section::General);
    assert!(screen.has("Sonar - Gaming") && screen.has("Studio Display"));
    screen.press("Sounds");
    assert_eq!(Kept::load(&screen.folder).headset, None, "what it goes by isn't written down as chosen");
    screen.press("Speakers");
    screen.press("Desk Mic");
    let kept = Kept::load(&screen.folder);
    assert_eq!((kept.headset, kept.speakers.as_deref()), (None, Some("mic")));
    screen.key(Key::Escape);
    assert!(screen.has("General") && screen.has("Desk Mic") && !screen.has("Studio Display"));
    screen.settle();
    assert_eq!(screen.log(), ["play Done 50"], "choosing changes nothing yet");
}

#[test]
fn an_output_that_is_off_or_missing_says_so() {
    let mut screen = Screen::new(1.0);
    screen.pc.change(|w| w.outputs[2].off = true);
    screen.settings(Section::General);
    assert!(screen.has("Studio Display") && screen.has("Switched off"));
    screen.press("Speakers");
    assert!(screen.has("Switched off"));
    screen.pc.change(|w| drop(w.outputs.remove(2)));
    screen.key(Key::Escape);
    screen.press("Speakers");
    screen.settle();
    screen.key(Key::Escape);
    assert!(screen.has("Not found"));
    screen.press("Work");
    screen.press("Switch to Work");
    screen.settle();
    assert!(screen.has("No speakers found"));
}

#[test]
fn it_asks_before_it_closes_anything() {
    let mut screen = Screen::new(1.0);
    screen.pc.change(|w| w.open = vec!["Steam".into(), "Discord".into()]);
    screen.open(false);
    screen.press("Night");
    screen.settle();
    assert!(screen.has("Close Steam and Discord?"));
    assert!(screen.log().is_empty(), "nothing has changed yet");
    // Going away is a no to all of it.
    screen.key(Key::Escape);
    screen.open(false);
    assert!(!screen.has("Close Steam and Discord?") && screen.app.now.active.is_none());
    screen.press("Night");
    screen.settle();
    screen.press("Leave open");
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("night"));
    assert!(!screen.log().iter().any(|l| l.starts_with("ask")) && !screen.has("Close"));
    // Yes closes them.
    screen.press("Work");
    screen.settle();
    assert!(screen.has("Close Steam?"));
    screen.press("Close");
    screen.settle();
    assert!(screen.log().contains(&"ask Steam".into()) && screen.pc.world().open.contains(&"Discord".into()));
}

#[test]
fn the_question_is_also_asked_in_the_settings() {
    let mut screen = Screen::new(1.0);
    screen.pc.change(|w| w.open = vec!["Steam".into()]);
    screen.settings(Screen::scene("night"));
    screen.press("Switch to Night");
    screen.settle();
    assert!(screen.has("Close Steam?") && screen.log().is_empty());
    screen.press("Close");
    screen.settle();
    assert!(screen.has("On now") && screen.log()[0] == "ask Steam");
}

#[test]
fn a_scene_that_comes_by_itself_closes_nothing_and_asks_afterwards() {
    let mut screen = Screen::new(1.0);
    // Even if it needn't ask when a card is pressed.
    screen.app.kept.ask = false;
    screen.app.kept.scenes[2].at = Some(scene::At { minute: 0, days: 1, until: None });
    screen.pc.change(|w| w.open = vec!["Steam".into()]);
    screen.app.came("night", Some(0));
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("night"));
    assert!(screen.pc.world().open.contains(&"Steam".into()) && !screen.log().contains(&"ask Steam".into()));
    assert_eq!(screen.log().last().unwrap(), "message Night is on: Steam is still open");
    screen.open(false);
    assert!(screen.has("Steam is still open") && screen.has("Leave open"));
    screen.press("Close");
    screen.settle();
    assert!(!screen.pc.world().open.contains(&"Steam".into()));
}

#[test]
fn the_message_is_only_there_if_it_was_asked_for() {
    for tell in [false, true] {
        let mut screen = Screen::new(1.0);
        screen.app.kept.tell = tell;
        screen.app.kept.scenes[0].at = Some(scene::At { minute: 0, days: 1, until: None });
        screen.app.came("play", Some(0));
        screen.settle();
        assert_eq!(screen.log().contains(&"message Play is on: Switched by itself".into()), tell);
        let many = screen.log().len();
        screen.app.came("play", Some(0));
        screen.settle();
        assert_eq!(screen.log().len(), many, "it's on already");
    }
}

#[test]
fn an_app_that_a_scene_has_just_opened_does_not_bring_another_one() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.scenes[1].starts = Some(scene::App::new("Steam", "steam.exe"));
    screen.open(false);
    screen.press("Play");
    screen.settle();
    screen.app.came("work", None);
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
}

#[test]
fn the_watcher_runs_and_the_time_brings_the_scene() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.scenes[0].at = Some(scene::At { minute: 12 * 60 + 1, days: 0x7F, until: None });
    screen.app.keep();
    std::thread::sleep(Duration::from_millis(60));
    screen.pc.change(|w| w.clock.minute += 1);
    // Any change makes it look right away.
    screen.app.keep();
    soon(&mut screen, "the scene", |s| s.app.now.active.as_deref() == Some("play"));
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
}

#[test]
fn a_shortcut_is_chosen_checked_and_works() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    let both = egui::Modifiers { ctrl: true, alt: true, ..Default::default() };
    let kept = |screen: &Screen| Kept::load(&screen.folder).scene("play").unwrap().keys;
    screen.press("Shortcut");
    assert!(screen.has("Press the keys"));
    screen.chord(Key::P, egui::Modifiers { ctrl: true, ..Default::default() });
    assert!(screen.has("Hold two of Ctrl, Alt and Shift"));
    screen.chord(Key::T, both);
    assert!(screen.has("Ctrl Alt T is taken") && screen.app.kept.scenes[0].keys.is_none());
    screen.chord(Key::P, both);
    assert!(screen.has("Alt"));
    assert_eq!(kept(&screen), Some(Keys { with: 3, key: b'P' }));
    // The same ones aren't given to another scene.
    screen.press("Work");
    screen.press("Shortcut");
    screen.chord(Key::P, both);
    assert!(screen.has("Play has Ctrl Alt P"));
    screen.key(Key::Escape);
    assert!(!screen.has("Play has Ctrl Alt P") && screen.app.settings.is_some());
    // Pressed anywhere, it switches.
    screen.tell.send(Event::Keys(0)).unwrap();
    screen.frame(Vec::new());
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
    screen.press("Play");
    screen.press("Shortcut");
    screen.key(Key::Backspace);
    assert_eq!(kept(&screen), None);
}

#[test]
fn a_shortcut_that_was_taken_since_says_so() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.scenes[0].keys = Some(Keys { with: 3, key: b'T' });
    screen.app.listen();
    screen.settings(Screen::scene("play"));
    assert!(screen.has("Something else has these"));
}

#[test]
fn sound_and_screens_can_be_left_alone() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    let both: Vec<Pos2> = screen.texts.iter().filter(|(t, _)| t == "Leave alone").map(|(_, r)| r.center()).collect();
    assert_eq!(both.len(), 2, "sound and the microphone");
    screen.click(both[0]);
    screen.press("Screens");
    screen.press("Leave alone");
    let scene = Kept::load(&screen.folder).scene("play").unwrap().clone();
    assert_eq!((scene.sound, scene.display), (false, false));
    screen.press("Sound and apps");
    screen.press("Headset");
    assert!(screen.app.kept.scenes[0].sound);
}

#[test]
fn the_rarer_options_of_a_scene_are_kept() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    screen.press("Microphone");
    assert!(screen.has("Switched off"));
    screen.press("Studio Headset");
    screen.key(Key::Escape);
    let night = |screen: &Screen| Kept::load(&screen.folder).scene("night").unwrap().clone();
    assert_eq!(night(&screen).mic.as_deref(), Some("boom"));
    screen.wait(0.5);
    screen.scroll_down();
    screen.press("At a set time");
    assert_eq!(night(&screen).at, Some(scene::At { minute: 1320, days: 0x7F, until: None }));
    screen.press("22:00");
    screen.select_all();
    screen.write("7:15 pm");
    screen.key(Key::Enter);
    assert!(screen.has("19:15"));
    // Without its Monday, and not a time leaves the old one.
    screen.press("M");
    assert_eq!(night(&screen).at, Some(scene::At { minute: 1155, days: 0x7E, until: None }));
    screen.press("19:15");
    screen.select_all();
    screen.write("soon");
    screen.key(Key::Enter);
    assert_eq!(night(&screen).at.unwrap().minute, 1155);
    screen.scroll_down();
    screen.press("When an app starts");
    screen.settle();
    screen.write("netf");
    screen.press("Netflix");
    screen.key(Key::Escape);
    assert_eq!(night(&screen).starts.unwrap().name, "Netflix");
}

#[test]
fn brightness_is_only_offered_if_a_screen_has_it() {
    let mut screen = Screen::new(1.0);
    screen.pc.change(|w| w.bright.clear());
    screen.settings(Screen::scene("night"));
    screen.press("Screens");
    assert!(screen.has("Can’t be dimmed"));
    screen.press("Brightness");
    assert_eq!(screen.app.kept.scenes[2].bright, None);
}

#[test]
fn scenes_and_apps_are_dragged_into_order() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    let names = |screen: &Screen| Kept::load(&screen.folder).scenes.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    screen.drag(pos2(60.0, 70.0), pos2(60.0, 152.0));
    assert_eq!(names(&screen), ["Work", "Night", "Play"]);
    let steam = screen.place("Steam") - vec2(0.0, 31.0);
    screen.drag(steam, steam + vec2(115.0, 0.0));
    let opens: Vec<_> = Kept::load(&screen.folder).scene("play").unwrap().opens.iter().map(|a| a.name.clone()).collect();
    assert_eq!(opens, ["Discord", "Spotify", "Steam"]);
}

#[test]
fn a_scene_is_duplicated() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    screen.click(COPY);
    assert!(screen.has("Switch to Play 2"));
    assert_eq!(Kept::load(&screen.folder).scenes.len(), 4);
}

#[test]
fn the_general_options_are_kept_and_do_something() {
    let mut screen = Screen::new(1.0);
    screen.settings(Section::General);
    screen.press("Ask before closing apps");
    screen.press("Sounds");
    for words in ["15 s", "Details on cards", "Say when one starts by itself", "Animations"] {
        screen.press(words);
    }
    motion::settle(false);
    let kept = Kept::load(&screen.folder);
    assert_eq!((kept.ask, kept.sounds, kept.patience, kept.details, kept.tell, kept.still), (false, true, 15, false, true, true));
}

#[test]
fn scenes_are_saved_loaded_and_reset() {
    let mut screen = Screen::new(1.0);
    let file = screen.folder.join("mine.json");
    screen.pc.change(|w| w.file = Some(file.clone()));
    screen.app.kept.scenes[0].name = "Games".into();
    screen.settings(Section::General);
    screen.press("Save scenes to a file");
    soon(&mut screen, "saving", |s| s.has("Saved"));
    screen.settle();
    assert!(screen.has("Saved"));
    screen.press("Bring back the first scenes");
    assert!(screen.has("Replace all your scenes?"));
    screen.press("Keep");
    assert_eq!(screen.app.kept.scenes[0].name, "Games");
    screen.press("Bring back the first scenes");
    screen.press("Replace");
    assert!(screen.has("Original scenes are back") && screen.app.kept == Kept { scenes: Kept::default().scenes, ..screen.app.kept.clone() });
    screen.press("Undo");
    assert_eq!(screen.app.kept.scenes[0].name, "Games");
    screen.app.kept.scenes[0].name = "Other".into();
    screen.press("Load scenes from a file");
    soon(&mut screen, "loading", |s| s.app.kept.scenes[0].name == "Games");
    screen.settle();
    assert_eq!(Kept::load(&screen.folder).scenes[0].name, "Games");
    std::fs::write(&file, "not it").unwrap();
    screen.press("Load scenes from a file");
    soon(&mut screen, "saying no", |s| s.has("That isn’t a Scenes file"));
    screen.settle();
    assert!(screen.has("That isn’t a Scenes file") && screen.app.kept.scenes[0].name == "Games");
}

/// Until this is so, as it happens on another thread. Saving can take a second there, as it waits for a file that a virus scanner has open.
pub fn soon(screen: &mut Screen, what: &str, so: impl Fn(&Screen) -> bool) {
    // By the clock, as a busy PC may take its time.
    let since = std::time::Instant::now();
    while since.elapsed() < Duration::from_secs(60) {
        screen.frame(Vec::new());
        if so(screen) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("{what} never happened");
}

fn played(screen: &Screen) -> Vec<String> {
    // Those are played on the side.
    std::thread::sleep(Duration::from_millis(40));
    screen.log().into_iter().filter(|l| l.starts_with("play")).collect()
}

#[test]
fn nothing_is_heard_unless_sounds_are_on() {
    let mut screen = Screen::new(1.0);
    assert!(!screen.app.kept.sounds);
    screen.pc.change(|w| w.open = vec!["Steam".into()]);
    screen.open(false);
    screen.press("Night");
    screen.settle();
    screen.press("Close");
    screen.settle();
    screen.press("Go back");
    screen.settle();
    screen.app.kept.scenes[0].at = Some(scene::At { minute: 0, days: 1, until: None });
    screen.app.came("play", Some(0));
    screen.settle();
    assert_eq!(played(&screen), Vec::<String>::new());
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
}

#[test]
fn every_moment_has_its_sound() {
    let mut screen = Screen::new(1.0);
    (screen.app.kept.sounds, screen.app.kept.loud) = (true, 30);
    let heard = |screen: &mut Screen, what: &[&str]| {
        let all = played(screen);
        assert_eq!(all, what.iter().map(|w| format!("play {w} 30")).collect::<Vec<_>>());
        screen.pc.change(|w| w.log.clear());
    };
    screen.open(false);
    heard(&mut screen, &["Open"]);
    screen.press("Play");
    screen.settle();
    heard(&mut screen, &["Switch", "Done"]);
    screen.press("Night");
    screen.settle();
    heard(&mut screen, &["Look"]);
    screen.press("Leave open");
    screen.settle();
    heard(&mut screen, &["Switch", "Done"]);
    screen.press("Go back to Play");
    screen.settle();
    heard(&mut screen, &["Back"]);
    // Something that didn't work is said, not celebrated.
    screen.pc.change(|w| w.outputs[2].off = true);
    screen.app.kept.ask = false;
    screen.press("Work");
    screen.settle();
    heard(&mut screen, &["Switch", "Look"]);
    // By itself it's the same, and turned right down there's nothing.
    screen.app.kept.loud = 0;
    screen.app.kept.scenes[0].at = Some(scene::At { minute: 0, days: 1, until: None });
    screen.app.came("play", Some(0));
    screen.settle();
    heard(&mut screen, &[]);
}

#[test]
fn the_sounds_have_a_volume_and_can_be_heard() {
    let mut screen = Screen::new(1.0);
    screen.settings(Section::General);
    assert!(!screen.has("Volume"));
    screen.press("Sounds");
    let row = screen.place("Volume");
    let play = pos2(216.0 + 304.0 - 26.0, row.y);
    let bar = pos2(216.0 + (110.0 + 304.0 - 48.0) / 2.0, row.y);
    assert_eq!(played(&screen), ["play Done 50"]);
    screen.click(play);
    assert_eq!(played(&screen).last().unwrap(), "play All 50");
    screen.click(bar + vec2(37.0, 0.0));
    let kept = Kept::load(&screen.folder);
    assert!(kept.sounds && (74..82).contains(&kept.loud), "{}", kept.loud);
    assert_eq!(played(&screen).last().unwrap(), &format!("play Done {}", kept.loud));
    screen.press("Sounds");
    assert!(!Kept::load(&screen.folder).sounds && !screen.has("Volume"));
}

/// Leaves everything alone until it has come to rest. Gives back how many frames that took.
pub fn rests(screen: &mut Screen, what: &str) -> usize {
    for frames in 0..180 {
        if screen.delay == Duration::MAX {
            // It's really there: the next one is the same, and asks for nothing either.
            let was = screen.paper.count();
            screen.frame(Vec::new());
            assert_eq!((screen.delay, screen.paper.count()), (Duration::MAX, was), "{what}");
            return frames;
        }
        screen.frame(Vec::new());
    }
    panic!("{what} never rests");
}

#[test]
fn everything_that_moves_comes_to_rest() {
    let away = pos2(2.0, 2.0);
    let mut screen = Screen::new(1.0);
    screen.open(false);
    rests(&mut screen, "opened");
    // Pointed at, the picture lives. Left alone it's the still one again.
    screen.point(screen.place("Play"));
    screen.wait(2.0);
    assert!(screen.delay < Duration::from_millis(20) && screen.app.lives.len() == 1);
    screen.frame(vec![E::PointerMoved(away)]);
    let long = rests(&mut screen, "pointed away");
    assert!(long <= 36 && screen.app.lives.is_empty(), "{long}");
    screen.press("Play");
    screen.settle();
    screen.frame(vec![E::PointerMoved(away)]);
    // The popup goes by itself after a while, and that's the only thing it waits for.
    screen.app.linger = None;
    rests(&mut screen, "switched");
    screen.app.open_settings(Section::Scene("play".into()));
    screen.settle();
    screen.frame(vec![E::PointerMoved(away)]);
    rests(&mut screen, "settings");
    let quiet = |screen: &mut Screen, what: &str| {
        screen.frame(vec![E::PointerMoved(pos2(200.0, 575.0))]);
        screen.app.toast = None;
        rests(screen, what);
    };
    for words in ["At a set time", "Screens", "Brightness", "Dim at a set time", "Main only", "Save how they are now", "Sound and apps", "Work", "Speakers", "New scene"] {
        screen.press(words);
        if words == "New scene" {
            screen.key(Key::Escape);
        }
        quiet(&mut screen, words);
    }
    screen.press("Play");
    screen.click(COPY);
    quiet(&mut screen, "duplicated");
    screen.click(BIN);
    screen.press("Remove");
    quiet(&mut screen, "removed");
    screen.press("General");
    screen.press("Sounds");
    quiet(&mut screen, "general");
}

#[test]
fn it_fades_before_it_goes() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    screen.frame(vec![E::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert!(screen.app.leaving.is_some() && !screen.app.open);
    let play = screen.place("Play");
    screen.wait(0.05);
    assert!(screen.has("Play"), "still on its way out");
    // It can't be pressed any more.
    screen.button(play, true);
    screen.button(play, false);
    assert!(screen.app.run.is_none());
    screen.wait(0.2);
    assert!(screen.app.leaving.is_none() && screen.app.unseen && !screen.has("Play"));
    rests(&mut screen, "gone");
    // Opened again halfway, it's simply there.
    screen.open(false);
    screen.tell.send(Event::Closed).unwrap();
    screen.wait(0.05);
    assert!(screen.app.leaving.is_some());
    screen.open(false);
    screen.wait(0.5);
    assert!(screen.app.open && screen.has("Play"));
}

#[test]
fn without_animations_nothing_moves() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.still = true;
    screen.tell.send(Event::Opened { menu: false }).unwrap();
    screen.frame(Vec::new());
    screen.tell.send(Event::Shown).unwrap();
    screen.frame(Vec::new());
    screen.frame(Vec::new());
    assert!(screen.has("Play"));
    screen.frame(vec![E::PointerMoved(screen.place("Work"))]);
    screen.frame(Vec::new());
    assert!(screen.app.lives.is_empty());
    rests(&mut screen, "pointed at");
    screen.tell.send(Event::Closed).unwrap();
    screen.frame(Vec::new());
    assert!(screen.app.leaving.is_none() && !screen.app.open, "gone at once");
    motion::settle(false);
}

#[test]
fn the_demo_goes_by_its_own_name() {
    let read = |words: &str| Start::read(words.split_whitespace().map(str::to_owned));
    assert_eq!(read("").name(), "Scenes");
    assert_eq!(read("--demo").name(), "Scenes demo");
    assert_eq!(read("--demo --quit"), Start { demo: true, quit: true, ..Default::default() });
    assert_eq!(read("--demo --quit").name(), "Scenes demo", "so the real one isn't the one that's stopped");
    assert_eq!(read("--demo --sounds"), Start { demo: true, sounds: true, ..Default::default() });
    assert_eq!(read("--sounds"), Start { sounds: true, ..Default::default() }, "which does nothing without --demo");
    assert_ne!(demo_folder(), platform::data_folder());
    assert!(!demo_folder().starts_with(platform::data_folder()) && demo_folder().starts_with(std::env::temp_dir()));
}

/// The real saved scenes, and whether it starts with Windows. It only reads.
fn real_things() -> (Vec<Option<Vec<u8>>>, bool) {
    #[cfg(windows)]
    let folder = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("Scenes");
    #[cfg(not(windows))]
    let folder = popup::around::data().join("Scenes");
    ([Kept::file(&folder), Now::file(&folder)].map(|file| std::fs::read(file).ok()).to_vec(), platform::starts_with_windows())
}

#[test]
fn a_made_up_pc_changes_nothing_real() {
    let mut pc = scenes::windows_system::Pc::new();
    let real = |pc: &mut scenes::windows_system::Pc| (real_things(), pc.sound(), pc.outputs(), pc.mic());
    let was = real(&mut pc);
    let mut screen = Screen::new(1.0);
    let scene = &mut screen.app.kept.scenes[2];
    (scene.mic, scene.bright, scene.keys) = (Some("boom".into()), Some(20), Some(Keys { with: 3, key: b'N' }));
    screen.app.kept.ask = false;
    screen.app.keep();
    screen.open(false);
    for words in ["Play", "Night", "Go back to Play"] {
        screen.press(words);
        screen.settle();
    }
    screen.settings(Section::General);
    screen.press("Start with Windows");
    assert!(screen.app.along && !screen.log().is_empty());
    assert_eq!(real(&mut pc), was);
}

#[test]
fn escape_only_stops_the_typing() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    screen.press("New scene");
    screen.write("Film");
    screen.key(Key::Escape);
    assert!(screen.app.settings.is_some() && screen.app.kept.scenes[3].name == "Scene 4");
    screen.press("At a set time");
    screen.scroll_down();
    screen.press("22:00");
    screen.select_all();
    screen.write("7:15");
    screen.key(Key::Escape);
    assert!(screen.app.settings.is_some() && screen.has("22:00"));
    assert_eq!(screen.app.kept.scenes[3].at.unwrap().minute, 1320);
}

#[test]
fn apps_are_in_place_when_a_page_comes_in() {
    let mut screen = Screen::new(1.0);
    // Third on one page, first on the next.
    screen.settings(Screen::scene("play"));
    screen.quick(screen.place("Night"));
    screen.frame(Vec::new());
    let early = screen.place("Spotify").x;
    screen.settle();
    assert!((screen.place("Spotify").x - early).abs() < 1.0, "it doesn't slide over");
}

#[test]
fn going_back_from_a_list_leaves_the_page_where_it_was() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("night"));
    screen.settle();
    for words in ["Microphone", "When an app starts"] {
        let at = screen.place(words);
        screen.press(words);
        screen.settle();
        assert!(!screen.has("Shortcut"));
        screen.key(Key::Escape);
        screen.settle();
        assert_eq!(screen.place(words), at);
    }
    // Another page starts at its top.
    screen.press("Play");
    screen.settle();
    assert!(screen.has("Sound") && screen.place("Sound").y < 260.0);
}

#[test]
fn a_popup_without_the_focus_goes_when_someone_clicks_beside_it() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    // Not while there's a switch to watch.
    screen.hold("play", Step::Sound);
    screen.tell(Event::Beside);
    screen.wait(0.5);
    assert!(screen.app.open);
    screen.app.run = None;
    screen.tell(Event::Beside);
    screen.wait(0.5);
    assert!(!screen.app.open);
    // The settings are an ordinary window, and stay.
    screen.settings(Section::General);
    screen.tell(Event::Beside);
    screen.wait(0.5);
    assert!(screen.app.settings.is_some());
}

#[test]
fn a_time_that_is_being_typed_is_for_its_own_scene() {
    for to in ["Work", "General"] {
        let mut screen = Screen::new(1.0);
        for (at, minute) in [(1, 1260), (2, 1320)] {
            screen.app.kept.scenes[at].at = Some(scene::At { minute, days: 0x7F, until: None });
        }
        screen.settings(Screen::scene("night"));
        screen.scroll_down();
        screen.press("22:00");
        screen.select_all();
        screen.write("7:15");
        screen.press(to);
        screen.press("Work");
        screen.settle();
        let minute = |id: &str| Kept::load(&screen.folder).scene(id).unwrap().at.unwrap().minute;
        assert_eq!((minute("work"), minute("night")), (1260, 435), "{to}");
    }
}

#[test]
fn undoing_a_removal_also_returns_where_going_back_leads() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.ask = false;
    screen.open(false);
    for words in ["Play", "Night"] {
        screen.press(words);
        screen.settle();
    }
    let was = screen.app.now.clone();
    screen.app.open_settings(Screen::scene("play"));
    screen.settle();
    screen.click(BIN);
    screen.press("Remove");
    assert_eq!(screen.app.now.back.as_ref().unwrap().scene, None);
    screen.press("Undo");
    assert_eq!((&screen.app.now, &Now::load(&screen.folder)), (&was, &was));
}

#[test]
fn a_scene_whose_time_comes_during_a_switch_comes_after_it() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.scenes[2].at = Some(scene::At { minute: 0, days: 1, until: None });
    screen.app.kept.scenes[1].starts = Some(scene::App::new("Steam", "steam.exe"));
    screen.open(false);
    screen.app.switch_to("play");
    // Steam is only there because of Play.
    screen.app.came("work", None);
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
    screen.app.switch_to("work");
    screen.app.came("night", Some(0));
    screen.settle();
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("night"));
}

#[test]
fn a_scene_with_a_time_is_not_brought_by_what_another_one_opened() {
    let mut screen = Screen::new(1.0);
    let work = &mut screen.app.kept.scenes[1];
    (work.starts, work.at) = (Some(scene::App::new("Steam", "steam.exe")), Some(scene::At { minute: 540, days: 1, until: None }));
    screen.open(false);
    screen.press("Play");
    screen.settle();
    screen.app.came("work", None);
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("play"));
    screen.app.came("work", Some(540));
    screen.settle();
    assert_eq!(screen.app.now.active.as_deref(), Some("work"));
}

#[test]
fn a_slider_moved_while_an_app_is_asked_again_can_still_be_undone() {
    let mut screen = Screen::new(1.0);
    let before = |bright: u8| switch::Before { bright: vec![("one".into(), bright)], ..Default::default() };
    screen.app.now = Now { active: Some("play".into()), back: Some(Back { scene: None, before: Default::default() }), timed: None };
    screen.app.kept.patience = 1;
    screen.pc.change(|w| (w.open, w.stubborn, w.pace) = (vec!["Discord".into()], vec!["Discord".into()], Duration::from_millis(1)));
    screen.app.start(Job::Close(vec![scene::App::new("Discord", "discord.exe")]));
    screen.app.finder.0.send(Found::Was(Some("play".into()), before(80))).unwrap();
    screen.frame(Vec::new());
    assert!(screen.app.run.is_some());
    screen.settle();
    assert!(screen.app.run.is_none());
    assert_eq!(screen.app.now.back.as_ref().unwrap().before, before(80));
    assert_eq!(Now::load(&screen.folder), screen.app.now);
}

#[test]
fn a_new_scene_has_nothing_of_a_removed_one() {
    let mut screen = Screen::new(1.0);
    let id = screen.app.kept.add();
    screen.app.kept.scenes[2].dusk = Some(scenes::dim::Dusk { except: vec!["play".into(), id.clone()], ..Default::default() });
    let left = screen.app.kept.scenes[..3].to_vec();
    screen.app.replace(left, "removed");
    assert_eq!(screen.app.kept.add(), id, "its name is free again");
    assert_eq!(screen.app.kept.scenes[2].dusk.as_ref().unwrap().except, ["play"]);
}

#[test]
fn as_many_scenes_as_a_file_may_have_can_be_shown() {
    let mut screen = Screen::new(1.0);
    while screen.app.kept.scenes.len() < 50 {
        screen.app.kept.add();
    }
    screen.settings(Screen::scene("play"));
    screen.press("Screens");
    screen.press("Dim at a set time");
    screen.settle();
    assert!(screen.has("Not during"));
}

fn popup_open() -> Screen {
    let mut s = Screen::new(1.0);
    s.open(false);
    s
}

/// A new version, as if it had been found.
pub fn found(s: &Screen, stage: renew::Stage) {
    s.app.updates.pretend("9.8.7", &["Switches quicker", "Longer names"], stage);
}

#[test]
fn a_new_version_is_told_about_on_the_corner() {
    let mut s = popup_open();
    let (words, size, rests) = (s.words().len(), s.size(), s.delay);
    found(&s, renew::Stage::Found);
    s.wait(0.5);
    // Only the badge: the popup keeps its size and its words.
    assert_eq!((s.words().len(), s.size()), (words, size));
    assert!(!s.delay.is_zero(), "it rests: {:?}, before {rests:?}", s.delay);
    // The half of it that's outside the popup counts as well, and doesn't close it.
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    s.click(sheet.right_top() + vec2(2.0, -2.0));
    s.wait(0.5);
    assert_eq!(s.words(), ["Scenes 9.8.7", "Switches quicker", "Longer names", "Later", "Update"]);
    s.press("Update");
    assert_eq!(s.app.updates.stage(), renew::Stage::Getting(0));
    for (stage, words) in [
        (renew::Stage::Getting(62), &["Getting 9.8.7", "62%", "Stop"][..]),
        (renew::Stage::Ready, &["Got 9.8.7", "Waits until it’s free", "Stop"]),
        (renew::Stage::Starting, &["Starting 9.8.7", "One moment"]),
        (renew::Stage::Trouble("It didn’t start. The old one is back".into()), &["Didn’t update", "It didn’t start. The old one is back", "Later", "Again"]),
        (renew::Stage::Done, &["Scenes is up to date", "This is the new version", "OK"]),
    ] {
        found(&s, stage.clone());
        s.wait(0.5);
        assert_eq!(s.words(), words);
        assert!(!s.delay.is_zero(), "{stage:?} wants another frame");
        let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 7.0);
        assert!(s.texts.iter().all(|(_, rect)| sheet.contains_rect(*rect)), "{stage:?} sticks out");
    }
    // Once it's been read that it's up to date, that goes.
    s.press("OK");
    s.wait(0.5);
    assert_ne!(s.app.updates.stage(), renew::Stage::Done);
    assert_eq!((s.app.page, s.size()), (Page::Main, size));
}

/// The badge goes, and it can still be had from the menu and from the About page.
#[test]
fn later_leaves_it_one_press_away() {
    let mut s = popup_open();
    let size = s.size();
    found(&s, renew::Stage::Found);
    s.wait(0.5);
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    s.click(sheet.right_top() + vec2(2.0, -2.0));
    s.wait(0.5);
    s.press("Later");
    s.wait(0.5);
    assert_eq!((s.app.updates.stage(), s.app.page, s.size()), (renew::Stage::Quiet, Page::Main, size));
    assert!(!s.app.updates.dot());
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    assert!(!notice::on_badge(&s.app.updates, sheet, sheet.right_top()));
    s.open(true);
    assert_eq!(s.words()[0], "Update to 9.8.7");
    s.press("Update to 9.8.7");
    s.wait(0.5);
    assert_eq!((s.app.updates.stage(), s.app.page), (renew::Stage::Getting(0), Page::News));
    // Stopped, it's as left alone as before.
    s.press("Stop");
    found(&s, renew::Stage::Quiet);
    s.wait(0.5);
    assert!(s.words().contains(&"Update") && s.words().contains(&"Later"));
    s.settings(Section::About);
    assert!(s.words().contains(&"Scenes 9.8.7") && s.words().contains(&"Update"), "{:?}", s.words());
    // Escape goes back to the popup first.
    s.app.close();
    s.open(false);
    s.app.page = Page::News;
    s.wait(0.3);
    s.key(Key::Escape);
    assert_eq!(s.app.page, Page::Main);
}

/// The bar and Alt + F4 can ask for it, also when nothing is drawn.
#[test]
fn closing_a_window_leaves_scenes_running() {
    let mut s = popup_open();
    for big in [false, true] {
        if big {
            s.settings(Section::General);
        }
        let mut input = RawInput::default();
        input.viewports.entry(input.viewport_id).or_default().events.push(egui::ViewportEvent::Close);
        let out = s.ctx.clone().run_logic(&input, |ctx| s.app.asked_to_close(ctx));
        assert!(out.viewport_commands.values().flatten().any(|command| *command == egui::ViewportCommand::CancelClose), "all of Scenes would end");
        assert!(s.app.settings.is_none());
        // In a frame that's drawn too, `logic` goes first and answers.
        let mut out = s.ctx.clone().run_ui(input, |ui| eframe::App::logic(&mut s.app, ui.ctx(), &mut eframe::Frame::_new_kittest()));
        // There's no graphics card here to tell what the settings let go of.
        out.textures_delta.clear();
        assert!(out.viewport_output.values().flat_map(|v| &v.commands).any(|command| *command == egui::ViewportCommand::CancelClose));
    }
}

/// Every time it opens until there's an answer, and never after.
#[test]
fn it_asks_once_how_someone_wants_new_versions() {
    const ASKS: &str = "Keep Scenes up to date?";
    for (answer, on, auto) in [("Automatically", true, true), ("Just tell me", true, false), ("No", false, false)] {
        let mut s = Screen::new(1.0);
        s.open(false);
        let (small, page) = (s.size(), s.app.page);
        assert!(!s.words().contains(&ASKS));
        s.app.updates.pretend_new();
        for _ in 0..2 {
            s.app.close();
            s.open(false);
            assert_eq!(s.size() - small, vec2(0.0, 114.0));
            assert!(s.words().contains(&ASKS) && s.app.page == page);
            assert!(!s.app.updates.on() && !s.app.folder.join("updates.json").exists(), "nothing goes online before that");
        }
        // Beside its buttons nothing happens, and the popup stays.
        s.press(ASKS);
        assert!(s.app.updates.asks() && s.words().contains(&ASKS) && s.app.page == page);
        s.press(answer);
        s.wait(0.5);
        assert_eq!((s.app.updates.on(), s.app.updates.auto()), (on, auto));
        assert!(!s.words().contains(&ASKS) && s.app.page == page);
        s.app.close();
        s.open(false);
        assert!(!s.words().contains(&ASKS) && s.size() == small);
        s.settings(Section::About);
        s.press("Update automatically");
        assert_eq!((s.app.updates.on(), s.app.updates.auto()), (on, !auto));
    }
}

#[test]
fn looking_for_versions_is_off_until_its_switched_on() {
    let mut s = Screen::new(1.0);
    s.settings(Section::About);
    let said = s.app.folder.join("updates.json");
    assert!(!s.app.updates.on() && !said.exists());
    s.press("Tell me about new versions");
    assert!(s.app.updates.on() && std::fs::read_to_string(&said).unwrap().contains("\"on\": true"));
    found(&s, renew::Stage::Found);
    s.wait(0.5);
    assert!(s.words().contains(&"Longer names") && s.words().contains(&"Show its files"));
    s.press("Tell me about new versions");
    assert!(!s.app.updates.on());
}

/// Not in the middle of anything. It lets go of the keys, the scenes that come by themselves and the monitors before the new one starts,
/// and takes them back if that one didn't.
#[test]
fn a_new_version_waits_and_gets_everything() {
    let mut s = popup_open();
    assert!(s.app.is_free());
    s.hold("play", Step::Opening("Steam".into()));
    found(&s, renew::Stage::Ready);
    s.app.lend();
    assert!(!s.app.is_free() && !s.app.lent, "it's switching");
    s.app.run = None;
    s.app.ours = Some((vec![scene::App::new("Steam", "steam.exe")], Instant::now()));
    assert!(!s.app.is_free(), "its window has a place to go to");
    s.app.ours = None;
    s.settings(Screen::scene("play"));
    assert!(s.app.is_free());
    s.press("Shortcut");
    assert!(!s.app.is_free(), "keys are being chosen");
    s.app.close();
    s.open(false);

    // Night dims, and keeps an eye on the clock.
    s.app.kept.scenes[2].bright = Some(30);
    s.app.kept.scenes[2].dusk = Some(scenes::dim::Dusk::default());
    s.app.kept.scenes[2].at = Some(scene::At { minute: 22 * 60, days: 0b111_1111, until: None });
    let days = s.pc.world().bright;
    s.pc.change(|w| w.clock.minute = 21 * 60);
    s.app.now.active = Some("night".into());
    s.app.keep();
    let owes = |s: &Screen| s.app.night().is_some_and(|(owes, _)| owes);
    (0..200).take_while(|_| !owes(&s)).for_each(|_| std::thread::sleep(Duration::from_millis(10)));
    assert!(owes(&s) && s.app.keeper.is_some());
    let before = std::fs::read(Kept::file(&s.folder)).unwrap();
    s.app.lend();
    assert!(s.app.lent && s.app.keeper.is_none() && !owes(&s), "the day is back first");
    assert_eq!(s.pc.world().bright, days);
    // Whatever comes now is for the new one.
    s.app.came("play", Some(0));
    s.app.switch_to("play");
    assert!(s.app.run.is_none() && s.app.waiting.is_some());
    s.app.kept.scenes[0].name = "Games".into();
    s.app.kept.scenes[0].at = Some(scene::At { minute: 60, days: 0b111_1111, until: None });
    s.app.keep();
    assert_eq!(std::fs::read(Kept::file(&s.folder)).unwrap(), before, "the files are the new one's");
    found(&s, renew::Stage::Starting);
    s.app.lend();
    assert!(s.app.lent);
    found(&s, renew::Stage::Trouble("It didn’t start. The old one is back".into()));
    s.app.lend();
    assert!(!s.app.lent && s.app.keeper.is_some());
    assert_eq!(Kept::load(&s.folder).scenes[0].name, "Games");
    // What came in the meantime comes now.
    s.settle();
    assert_eq!(s.app.now.active.as_deref(), Some("play"));
}

/// No card says that it's on, so none has the way back on it.
#[test]
fn the_way_back_is_shown_without_a_scene_that_is_on() {
    // The very first switch was cut short, and the program started again.
    let mut screen = Screen::new(1.0);
    let before = switch::Before { half: true, volumes: vec![("ear".into(), 20)], ..Default::default() };
    screen.app.now = Now { active: None, back: Some(Back { scene: None, before }), timed: None };
    screen.open(false);
    let high = screen.app.whole().y;
    screen.press("Go back to how it was");
    screen.settle();
    assert_eq!((screen.pc.world().volumes[0].1, &screen.app.now), (20, &Now::default()));
    assert!(!screen.has("Go back to how it was") && screen.app.whole().y < high);
    // The scene that's on was removed.
    screen.app.kept.ask = false;
    screen.press("Night");
    screen.settle();
    assert!(screen.has("Go back") && !screen.has("Go back to how it was"));
    screen.app.open_settings(Screen::scene("night"));
    screen.settle();
    screen.click(BIN);
    screen.press("Remove");
    screen.app.close();
    screen.open(false);
    assert!(screen.has("Go back to how it was"));
}

#[test]
fn what_was_left_out_can_be_read_to_its_end() {
    let mut screen = Screen::new(1.0);
    screen.open(false);
    let (one, two) = ("No headset found", "A monitor isn’t on, so its windows went to the main one");
    screen.app.skipped = vec![one.into()];
    let high = screen.app.whole().y;
    screen.app.skipped = vec![two.into(), one.into()];
    screen.wait(0.5);
    let rects: Vec<Rect> = [two, one].iter().map(|words| screen.texts.iter().find(|(t, _)| t == words).unwrap().1).collect();
    assert!(rects[0].height() > 1.5 * rects[1].height(), "{rects:?}");
    assert!(rects[1].top() > rects[0].bottom() + 10.0 && screen.app.whole().y > high + 45.0);
}

#[test]
fn undoing_a_removal_keeps_what_was_changed_since() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.scenes[2].dusk = Some(scenes::dim::Dusk { except: vec!["play".into()], ..Default::default() });
    screen.settings(Screen::scene("play"));
    let was = screen.app.kept.scenes.clone();
    screen.click(BIN);
    screen.press("Remove");
    // The page of the next one is there now.
    screen.press("Headset");
    let new = screen.app.kept.add();
    screen.app.kept.scenes[1].volume = 33;
    screen.app.keep();
    screen.press("Undo");
    let now = &screen.app.kept.scenes;
    assert_eq!(now.iter().map(|s| &*s.id).collect::<Vec<_>>(), ["play", "work", "night", &*new]);
    assert_eq!((&now[0], now[1].speaker, now[2].volume, &now[2].dusk), (&was[0], Speaker::Headset, 33, &was[2].dusk));
}

#[test]
fn undoing_a_reset_is_only_offered_until_something_is_changed() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("work"));
    screen.app.kept.scenes[1].volume = 11;
    screen.app.replace(Kept::default().scenes, "Original scenes are back");
    screen.wait(0.3);
    assert!(screen.has("Undo"));
    screen.press("Headset");
    assert!(!screen.has("Undo") && screen.app.kept.scenes[1].speaker == Speaker::Headset);
}

#[test]
fn a_way_back_that_ended_early_can_be_tried_again() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.ask = false;
    screen.open(false);
    let was = screen.pc.world().sound.main.clone();
    screen.press("Night");
    screen.settle();
    assert_ne!(screen.pc.world().sound.main, was);
    // What played before is switched off while going back.
    let outputs = screen.pc.world().outputs.clone();
    screen.pc.change(|w| w.outputs.retain(|o| o.id != was));
    screen.press("Go back");
    screen.settle();
    assert!(screen.app.now.back.is_none() && screen.app.again.is_some());
    assert!(screen.has("Try going back again") && screen.has("The old sound output isn’t there"), "{:?}", screen.words());
    screen.pc.change(|w| w.outputs = outputs);
    screen.press("Try going back again");
    screen.settle();
    assert_eq!(screen.pc.world().sound.main, was);
    assert!(screen.app.again.is_none() && !screen.has("Try going back again"));
    // Once something else is chosen, nobody wants that any more.
    screen.app.again = Some(Back { scene: None, before: Default::default() });
    screen.press("Play");
    screen.settle();
    assert!(screen.app.again.is_none() && screen.has("Go back"));
}

#[test]
fn scenes_from_a_file_wait_for_the_switch_that_goes_on() {
    let mut screen = Screen::new(1.0);
    screen.app.kept.ask = false;
    screen.settings(Section::General);
    let one = vec![scene::Scene { name: "Reading".into(), ..screen.app.kept.scenes[2].clone() }];
    let (send, news) = mpsc::channel();
    screen.app.run = Some(Run { id: Some("night".into()), step: Some(Step::Sound), after: false, back: false, way: None, puts: false, over: None, news });
    screen.app.finder.0.send(Found::Loaded(Ok((one, Vec::new())))).unwrap();
    screen.wait(0.2);
    assert_eq!(screen.app.kept.scenes.len(), 3);
    screen.app.replace(Vec::new(), "");
    screen.wait(0.2);
    assert!(screen.has("Not while it’s switching"));
    send.send(News::Done(Ok((Default::default(), None)))).unwrap();
    screen.settle();
    assert_eq!(screen.app.kept.scenes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Reading"]);
}

#[test]
fn the_popup_doesnt_wait_for_a_save() {
    let mut screen = Screen::new(1.0);
    let place = || platform::anchor();
    screen.app.kept.anchor = Some((7, 9));
    screen.app.keep();
    screen.open(false);
    assert_eq!((Kept::load(&screen.folder).anchor, screen.app.kept.anchor), (Some((7, 9)), place()));
    screen.app.close();
    screen.wait(0.5);
    assert_eq!(Kept::load(&screen.folder).anchor, place(), "it's written down once it's closed");
    // The settings, which are opened from it, do the same.
    screen.app.kept.anchor = Some((7, 9));
    screen.app.keep();
    screen.settings(Section::General);
    screen.app.close();
    assert_eq!(Kept::load(&screen.folder).anchor, place());
    // Something else that's saved meanwhile takes it along.
    screen.app.kept.anchor = Some((7, 9));
    screen.app.keep();
    screen.open(false);
    screen.app.keep();
    assert!(!screen.app.elsewhere && Kept::load(&screen.folder).anchor == place());
}

#[test]
fn the_menu_can_be_had_while_the_settings_are_open() {
    let mut screen = Screen::new(1.0);
    screen.settings(Screen::scene("play"));
    let title = screen.texts.iter().rfind(|(words, _)| words == "Play").unwrap().1.center();
    screen.click(title);
    screen.select_all();
    screen.write("Games");
    // What was being typed counts.
    screen.open(true);
    assert!(screen.app.settings.is_none());
    assert_eq!(screen.words(), ["Settings", "Quit"]);
    assert_eq!(Kept::load(&screen.folder).scenes[0].name, "Games");
    screen.press("Settings");
    assert!(screen.app.settings.is_some() && screen.has("General"));
    screen.key(Key::Escape);
    screen.open(false);
    assert!(screen.has("Games") && screen.has("Work") && !screen.has("Quit"));
}

#[test]
fn about_leads_to_the_site_the_source_and_someone_to_write_to() {
    let mut s = Screen::new(1.0);
    s.settings(Section::About);
    let new = &*format!("New in {VERSION}");
    for link in ["Website", "Source code", new, "Contact"] {
        s.press(link);
    }
    s.wait(0.5);
    // A PC without anything to write mail with still says where to.
    assert!(s.words().contains(&popup::links::CONTACT) && !s.words().contains(&"Contact"), "{:?}", s.words());
}

/// The log is written before a version goes out, and its first line has to fit into its row.
#[test]
fn the_log_starts_with_this_version() {
    let (version, line) = popup::links::newest(CHANGELOG).expect("CHANGELOG.md has no newest version");
    assert_eq!(version, VERSION, "CHANGELOG.md doesn't have this version yet");
    assert!(line.chars().count() <= 60 && !line.contains(['*', '`', '[', '#']), "{line}");
}

#[test]
fn the_wheel_opens_the_settings_wherever_it_was() {
    // While it's closed, over the popup, over its menu, and over the popup as it's going.
    for before in 0..4 {
        let mut s = Screen::new(1.0);
        if before > 0 {
            s.open(before == 2);
        }
        if before == 3 {
            s.app.close();
        }
        s.tell.send(Event::Middle).unwrap();
        s.frame(Vec::new());
        assert!(s.app.settings.is_some(), "{before}");
        s.tell.send(Event::Shown).unwrap();
        s.settle();
        assert!(s.app.settings.is_some() && matches!(s.app.settings.as_ref().unwrap().section, Section::Scene(_)), "{before}");
        // Once more, and they stay on the page they're on.
        s.app.settings.as_mut().unwrap().section = Section::About;
        s.tell.send(Event::Middle).unwrap();
        s.settle();
        assert!(s.app.settings.is_some() && !(matches!(s.app.settings.as_ref().unwrap().section, Section::Scene(_))), "{before}");
    }
}
