//! The popup and the settings: what they know, and what happens when something is pressed. How it looks is in the files below.

use eframe::egui::{self, Color32, Id, Key, Painter, PointerButton, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};
use popup::{
    look::{self, BLUE, QUIET, ROOM, TEXT, WIDTH, bold, medium, white},
    menu::{self, Choice},
    motion, notice, paint,
    platform::{self, Event, Window},
    pull,
};
use scenes::{
    backdrop::{self, Backdrop, Own},
    cues::Cue,
    disk,
    NAME,
    dim::Night,
    glow::Monitor,
    keeper::{Heard, Keeper, Say, Shared, hold},
    places::{self, Desk, Place},
    icons::Icon,
    ending::Timed,
    logos,
    pretend::Pretend,
    scene::{self, Back, Kept, Keys, Look, Now, Scene, Screens, Speaker},
    scenery, signed_in,
    switch::{self, Outcome, Step},
    system::{Output, System},
    watch::{Watched, Watcher, Word},
    windows_system::Pc,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[cfg(test)]
mod beginning_tests;
#[cfg(test)]
mod ending_tests;
#[cfg(test)]
mod leaving_tests;
mod parts;
#[cfg(test)]
mod picture_tests;
#[cfg(test)]
mod gentle_tests;
#[cfg(test)]
mod pictures;
mod popup_page;
mod settings;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod desk_tests;
#[cfg(test)]
mod monkey_tests;

use parts::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What each version brought. The newest is on the About page.
const CHANGELOG: &str = include_str!("../CHANGELOG.md");
/// How long an app has to be closed until a scene that came with it goes.
const CLOSED: Duration = Duration::from_secs(8);
/// How long Windows gets to bring up sound, screens and whatever else starts along, before a scene comes on top of that.
const SETTLED: Duration = Duration::from_secs(8);
/// How often a file that couldn't be read is tried again.
const FREE: Duration = Duration::from_secs(3);
pub const SETTINGS: Vec2 = vec2(860.0, 580.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Main,
    Menu,
    /// What the new version brings.
    News,
}

/// Where sound, screens and apps come from.
#[derive(Clone)]
pub enum Source {
    Real,
    MadeUp(Pretend),
}

impl Source {
    /// For the thread it's asked on.
    fn system(&self) -> Box<dyn System> {
        match self {
            Self::Real => Box::new(Pc::new()),
            Self::MadeUp(pc) => Box::new(pc.clone()),
        }
    }
}

/// What a switch does about the apps it closes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Closing {
    /// Asks before anything changes, if there's something to close.
    AskFirst,
    Yes,
    No,
    /// Leaves them open and asks once the rest is done, as nobody may be looking.
    AskAfter,
}

/// Why a scene comes by itself.
#[derive(Clone)]
enum By {
    /// This was its time.
    Time(i64),
    /// This has started.
    App(scene::App),
}

enum Job {
    Scene(Scene, Closing),
    Back(Back),
    /// The scene with this name is over.
    Over(Box<Timed>, String),
    /// Asks these to close once more.
    Close(Vec<scene::App>),
}

/// A switch that's going on.
struct Run {
    /// The card it's shown on.
    id: Option<String>,
    step: Option<Step>,
    /// It leaves the question about closing for the end.
    after: bool,
    back: bool,
    /// The way back it goes, if that was pressed.
    way: Option<scene::Back>,
    /// It puts windows in their places.
    puts: bool,
    /// The name of the scene that's over.
    over: Option<String>,
    news: mpsc::Receiver<News>,
}

enum News {
    Step(Step),
    /// These would be closed. Nothing has changed yet.
    Asks(Vec<scene::App>),
    /// With what's on and what the way back is from now on, if that has changed.
    Done(Result<(Outcome, Option<Now>), String>),
}

const ORIGINAL: &str = "Original scenes are back";

/// What Windows was asked for the settings.
enum Found {
    Outputs(Vec<Output>),
    Mics(Vec<Output>),
    /// The monitors that are on, where they are, and how many are connected.
    Monitors(Vec<Monitor>, Vec<Desk>, usize),
    /// How the windows are now, for this scene, and what was left out.
    Places(String, Vec<Place>, Vec<String>),
    /// What didn't work with the windows of apps that this scene opened.
    Late(String, Vec<String>),
    /// This scene has begun to dim the monitors.
    Dims(String),
    /// How a monitor was before a slider changed it, while this scene is on.
    Was(Option<String>, switch::Before),
    /// This scene comes by itself, and when its time was if that's why.
    Came(String, Option<i64>),
    /// The scene that's on is over by now.
    Over(i64),
    /// These were closed, and a scene goes with them.
    Closed(Vec<scene::App>, i64),
    /// Windows has started, and had its time to settle.
    Begun,
    /// Files that couldn't be read at the start may be free by now.
    Free,
    Saved(Result<(), String>),
    Loaded(Result<(Vec<Scene>, Vec<Own>), String>),
    /// For this scene. None if nobody picked one.
    Picture(String, Option<Result<Own, String>>),
    /// And the games Steam has.
    Apps(Vec<scene::App>, Vec<scene::App>),
    /// The scenes for someone new, now that it's known what's on this PC, and the same ones when they're asked for again.
    Gentle(Vec<Scene>),
    Original(Vec<Scene>),
    Icon(String, Option<image::RgbaImage>),
    /// That was all of them.
    Icons,
}

struct Toast {
    words: String,
    since: Instant,
    /// Its button was pressed then, so it's going.
    over: Option<Instant>,
    undo: Option<Undo>,
    /// It has a button that stops the dimming for now.
    not_now: bool,
    /// Nothing to worry about.
    good: bool,
}

/// A picture that's moving.
struct Moving {
    texture: TextureHandle,
    picture: scenery::Moving,
    of: (Backdrop, [usize; 2]),
    drawn: f64,
}

impl Toast {
    /// How long it takes to go.
    const OUT: f32 = 0.2;

    fn new(words: impl Into<String>) -> Self {
        Self { words: words.into(), since: Instant::now(), over: None, undo: None, not_now: false, good: false }
    }

    fn good(words: impl Into<String>) -> Self {
        Self { good: true, ..Self::new(words) }
    }

    fn with(self, undo: Undo) -> Self {
        Self { undo: Some(undo), ..self }
    }
}

/// How it was before.
enum Undo {
    /// All of the scenes, as some of them went.
    All(Box<Gone>),
    /// Only this one.
    One(Box<Scene>),
    /// An own picture, where it was, and which scenes showed it how.
    Picture(usize, Own, Vec<(String, Backdrop)>),
}

struct Gone {
    was: Vec<Scene>,
    now: Now,
    /// How the scenes were right after that.
    left: Vec<Scene>,
    /// Others came in their place, and it wasn't just that one was removed.
    others: bool,
}

impl Gone {
    /// Whether these scenes have changed so much since then that the old ones can't come back beside them.
    fn late(&self, scenes: &[Scene]) -> bool {
        let known = |all: &[Scene], scene: &Scene| all.iter().any(|s| s.id == scene.id);
        if self.others { self.left != scenes } else { scenes.iter().any(|s| known(&self.was, s) && !known(&self.left, s)) }
    }

    /// The old scenes, with whatever was changed or added since.
    fn with(&self, mut scenes: Vec<Scene>) -> Vec<Scene> {
        if self.others {
            return self.was.clone();
        }
        let find = |all: &[Scene], id: &str| all.iter().find(|s| s.id == id).cloned();
        for scene in &mut scenes {
            let (Some(was), Some(left)) = (find(&self.was, &scene.id), find(&self.left, &scene.id)) else { continue };
            if *scene == left {
                *scene = was;
            } else if let (Some(dusk), Some(was)) = (&mut scene.dusk, was.dusk) {
                dusk.except.extend(was.except.into_iter().filter(|id| find(&self.left, id).is_none()));
            }
        }
        let first = scenes.iter().find(|s| s.begins).map(|s| s.id.clone());
        for (at, was) in self.was.iter().enumerate().filter(|(_, was)| find(&self.left, &was.id).is_none()) {
            // Another one may begin with Windows by now, and then that's the one.
            scenes.insert(at.min(scenes.len()), Scene { begins: was.begins && first.is_none(), ..was.clone() });
        }
        scenes
    }
}

/// Apps that a scene would close, before anything has changed.
struct Question {
    id: String,
    apps: Vec<scene::App>,
}

pub struct App {
    ctx: egui::Context,
    window: Window,
    folder: PathBuf,
    source: Source,
    events: mpsc::Receiver<Event>,
    kept: Kept,
    now: Now,

    page: Page,
    settings: Option<settings::Settings>,
    run: Option<Run>,
    /// What the last switch left out, until the popup closes.
    skipped: Vec<String>,
    /// A way back that couldn't be gone to its end, such as with a headset that's off. It can be tried again until something else is
    /// switched, or until the program ends.
    again: Option<scene::Back>,
    /// From a file, for once the switch that's going on is over.
    loaded: Option<Vec<Scene>>,
    /// Those that wouldn't close, until someone says what to do about it.
    still: Vec<scene::App>,
    /// They haven't been asked to close yet, as the scene came by itself.
    unasked: bool,
    question: Option<Question>,
    /// Nobody pressed a card for what's going on now.
    quietly: bool,
    /// What the last scene opened. That it starts isn't news.
    ours: Option<(Vec<scene::App>, Instant)>,

    outputs: Vec<Output>,
    mics: Vec<Output>,
    /// The monitors that are on and how many are connected, once they've been asked.
    here: Option<(Vec<Monitor>, usize)>,
    /// The colour of each app's logo.
    tints: HashMap<String, Color32>,
    night: Shared,
    /// Talks to the monitors outside of a switch. Only there once there's something to do.
    keeper: Option<Keeper>,
    /// Counts the switches, so that the windows of an earlier one stop being waited for.
    turn: Arc<AtomicUsize>,
    /// The scene that comes now does so by itself, and may take its time.
    slowly: bool,
    /// A scene that wanted to come by itself during a switch, until that's done.
    waiting: Option<(String, Option<i64>)>,
    /// Windows has just started, and the scene for that hasn't come yet. Any other one that comes before it is instead of it.
    begins: bool,
    /// Why the scene comes that comes now, if it does so by itself.
    by: Option<By>,
    /// The scene that has begun to dim, until someone has seen it.
    dims: Option<String>,
    /// The scenes behind the keys that are listened for, and those whose keys another program has.
    keyed: Vec<String>,
    taken: HashSet<String>,
    /// Looks out for scenes that come by themselves. Only there once one does.
    watcher: Option<mpsc::Sender<Watched>>,
    apps: Option<Vec<scene::App>>,
    games: Vec<scene::App>,
    finder: (mpsc::Sender<Found>, mpsc::Receiver<Found>),
    icons: HashMap<String, Option<image::RgbaImage>>,
    asked: HashSet<String>,
    /// Icons to ask Windows for, all in one go.
    wanted: Vec<scene::App>,
    fetching: bool,
    /// With the frame it was last used in.
    views: HashMap<(Backdrop, u32, u32, bool), (TextureHandle, u64)>,
    /// Own pictures as dots, while they're needed. One that can't be read is None.
    photos: HashMap<String, Option<Arc<image::RgbImage>>>,
    /// The pictures that are moving now, and when each was last drawn.
    lives: HashMap<Id, Moving>,
    faces: HashMap<(String, u32), TextureHandle>,

    toast: Option<Toast>,
    along: bool,

    unseen: bool,
    hushed: bool,
    /// The icon was pressed somewhere else than what's written down.
    elsewhere: bool,
    open: bool,
    opened: Instant,
    had_focus: bool,
    /// Apps that open take the focus. The popup stays until then, so that there's time to see how it went.
    linger: Option<Instant>,
    /// It's fading, and then it's hidden.
    leaving: Option<Instant>,
    size: Vec2,
    /// How much smaller everything is than it should be, as the settings wouldn't fit otherwise. Usually 1.
    fitted: f32,
    /// Tests have a screen of their own.
    room: fn(Window) -> Option<(i32, i32)>,
    free: fn() -> i32,
    /// How high the popup can be there, in the screen's own dots.
    high: i32,
    updates: renew::Updates,
    /// It has let go of the keys and the monitors for a new version that's starting.
    lent: bool,
}

/// What it was started with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Start {
    /// A made-up PC, with its own name and files, so that it's never mixed up with the real one.
    pub demo: bool,
    /// Only for the demo: with its sounds on from the start.
    pub sounds: bool,
    /// Only for the demo: Night has just begun to dim.
    pub dims: bool,
    /// Only for the demo: the second monitor has been here before, but isn't now.
    pub missing: bool,
    /// Only for the demo: the way it is for someone new.
    pub new: bool,
    pub quietly: bool,
    /// Asks the copy that's running to stop. With `--demo` that's the demo, and never the real one.
    pub quit: bool,
}

impl Start {
    pub fn read(words: impl Iterator<Item = String>) -> Self {
        let mut how = Self::default();
        for word in words {
            match word.as_str() {
                "--demo" => how.demo = true,
                "--sounds" => how.sounds = true,
                "--dims" => how.dims = true,
                "--missing" => how.missing = true,
                "--new" => how.new = true,
                "--minimized" => how.quietly = true,
                "--quit" => how.quit = true,
                _ => {}
            }
        }
        how
    }

    /// Everything that Windows could take for the same app goes by this: the icon, the one copy that may run, the start-up entry.
    pub fn name(self) -> &'static str {
        if self.demo { "Scenes demo" } else { NAME }
    }
}

/// The demo's own files. It starts afresh every time, so the last one's are thrown away.
fn demo_folder() -> PathBuf {
    let folder = std::env::temp_dir().join("scenes-demo");
    for file in [Kept::file(&folder), Now::file(&folder), folder.join("night.json")] {
        let _ = std::fs::remove_file(file);
    }
    folder
}

/// The three squares on their own, for the bar.
fn tray_picture() -> platform::Picture {
    let size = platform::icon_size();
    let outside = |x: f32, y: f32, half: f32, round: f32| {
        let (dx, dy) = (x.abs() - half + round, y.abs() - half + round);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round
    };
    let three = [([0x7D, 0x62, 0xF2], 3.1f32), ([0x4C, 0x9B, 0xFF], 0.0), ([0xFF, 0xC7, 0x5C], -3.1)];
    let dots = (0..size * size).flat_map(|i| {
        let mut sum = [0u32; 4];
        for part in 0..64 {
            let at = |whole: usize, part: usize| (whole as f32 + (part as f32 + 0.5) / 8.0) / size as f32 * 16.0 - 8.0;
            let (x, y) = (at(i % size, part % 8), at(i / size, part / 8));
            // Whichever is in front, with a gap round it.
            let front = three.iter().rev().map(|(ink, off)| (ink, outside(x - off, y + off, 4.1, 1.5))).find(|(_, far)| *far <= 0.8);
            if let Some((ink, _)) = front.filter(|(_, far)| *far <= 0.0) {
                (0..3).for_each(|c| sum[c] += ink[c]);
                sum[3] += 1;
            }
        }
        let whole = |c: usize| (sum[c] / sum[3].max(1)) as u8;
        [whole(0), whole(1), whole(2), (sum[3] * 255 / 64) as u8]
    });
    platform::Picture { size, dots: dots.collect() }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, how: Start) -> Self {
        let Start { quietly, demo, sounds, dims, missing, new, .. } = how;
        look::style(&cc.egui_ctx);
        let window = Window::of(cc);
        let (tell, events) = mpsc::channel();
        let (folder, source) = if demo {
            let pc = Pretend::for_show();
            pc.change(|w| {
                w.aloud = Some(scenes::windows_system::play);
                w.picks = Some(scenes::windows_system::pick);
            });
            (demo_folder(), Source::MadeUp(pc))
        } else {
            (platform::data_folder(), Source::Real)
        };
        let mut app = Self::with(cc.egui_ctx.clone(), window, folder, source, events);
        if !demo || new {
            app.begin_gently();
        }
        if !demo {
            app.updates = notice::begin(&cc.egui_ctx, NAME, VERSION, &["scenes.json", "now.json", "night.json"]);
        }
        if demo && sounds {
            (app.kept.sounds, app.kept.still) = (true, false);
        }
        if demo && dims && let Some(night) = app.kept.scenes.iter_mut().find(|s| s.id == "night") {
            // It's always noon there.
            (night.bright, night.dusk) = (Some(30), Some(scenes::dim::Dusk { from: 12 * 60, until: 13 * 60, except: Vec::new() }));
        }
        if demo && missing {
            let desk = scenes::pretend::World::default().desks.remove(1);
            app.kept.monitors.push(scenes::glow::Known { id: desk.id, name: "Side Display".into(), answers: true, area: Some(desk.whole), main: false });
        }
        pull::remember(&platform::data_folder());
        platform::set_anchor(app.kept.anchor);
        platform::set_icon(tray_picture(), if demo { "Scenes demo" } else { NAME }.into());
        // What's typed is kept before it stops, should another start of it or Windows ask for that.
        let (tell_quit, quit_waker) = (tell.clone(), cc.egui_ctx.clone());
        popup::ending::before_leaving(move || {
            let _ = tell_quit.send(Event::Quit);
            quit_waker.request_repaint();
            // Should the app not get to it, it still stops.
            std::thread::sleep(Duration::from_secs(3));
        });
        let waker = cc.egui_ctx.clone();
        platform::start_shell(window, move |event| {
            let _ = tell.send(event);
            waker.request_repaint();
        });
        if !demo && disk::unread(&Kept::file(&app.folder)) {
            app.notify("Your scenes can’t be read yet".into(), "Another program has their file open. They’re back as soon as it lets go.".into());
        }
        app.wait_for_files();
        if quietly {
            app.hushed = true;
            window.hide_once_drawn();
        } else {
            motion::settle(app.kept.still);
            (app.unseen, app.open, app.high) = (false, true, platform::free_height());
            app.look_along();
            app.asks_again();
            motion::begin(&cc.egui_ctx, opening());
            // Windows may have given the focus to nobody.
            platform::watch();
            app.cue(Cue::Open);
        }
        app.listen();
        // It's written down either way, so that no later start is taken for the one with Windows.
        if !demo && signed_in::first_start() && quietly {
            app.begin_in(SETTLED);
        }
        app
    }

    fn with(ctx: egui::Context, window: Window, folder: PathBuf, source: Source, events: mpsc::Receiver<Event>) -> Self {
        Self {
            updates: notice::asleep(NAME, VERSION, &folder),
            lent: false,
            ctx,
            window,
            kept: Kept::load(&folder),
            now: Now::load(&folder),
            night: Arc::new(Mutex::new(Night::load(&folder))),
            folder,
            source,
            events,
            page: Page::Main,
            settings: None,
            run: None,
            skipped: Vec::new(),
            again: None,
            loaded: None,
            still: Vec::new(),
            unasked: false,
            question: None,
            quietly: false,
            ours: None,
            outputs: Vec::new(),
            mics: Vec::new(),
            here: None,
            tints: HashMap::new(),
            keeper: None,
            turn: Arc::default(),
            slowly: false,
            waiting: None,
            begins: false,
            by: None,
            dims: None,
            keyed: Vec::new(),
            taken: HashSet::new(),
            watcher: None,
            apps: None,
            games: Vec::new(),
            finder: mpsc::channel(),
            icons: HashMap::new(),
            asked: HashSet::new(),
            wanted: Vec::new(),
            fetching: false,
            views: HashMap::new(),
            photos: HashMap::new(),
            lives: HashMap::new(),
            faces: HashMap::new(),
            toast: None,
            along: false,
            unseen: true,
            hushed: false,
            elsewhere: false,
            open: false,
            opened: Instant::now(),
            had_focus: false,
            linger: None,
            leaving: None,
            size: Vec2::ZERO,
            fitted: 1.0,
            room: Window::room,
            free: platform::free_height,
            high: i32::MAX,
        }
    }

    /// Someone new gets scenes that suit this PC. Whoever has been here before has a file that says so, and keeps everything.
    fn begin_gently(&mut self) {
        if !self.files().iter().all(|file| matches!(file.try_exists(), Ok(false))) {
            return;
        }
        (self.kept.gentle, self.kept.scenes) = (true, Kept::gentle(&[]));
        self.ask(|pc, tell| tell(Found::Gentle(Kept::gentle(&pc.apps()))));
        // Usually there before anything is seen. If Windows takes longer, they fill in a moment later.
        if let Ok(Found::Gentle(scenes)) = self.finder.1.recv_timeout(Duration::from_secs(2)) {
            self.fill(&scenes);
        }
    }

    /// Whatever was changed meanwhile stays.
    fn fill(&mut self, scenes: &[Scene]) {
        for (bare, full) in Kept::gentle(&[]).iter().zip(scenes) {
            if let Some(scene) = self.kept.scenes.iter_mut().find(|scene| *scene == bare) {
                *scene = full.clone();
            }
        }
        // From now on they stay, whatever comes onto this PC or goes from it.
        self.keep();
    }

    fn real(&self) -> bool {
        matches!(self.source, Source::Real)
    }

    // ------------------------------------------------------------ what comes in from outside

    /// Whether the card that asks about new versions is there this time.
    fn asks_again(&self) {
        notice::opened(&self.ctx, &self.updates, (!cfg!(test)).then(platform::room));
    }

    /// How much higher the window is for it.
    fn extra(&self) -> f32 {
        if self.page == Page::Main { notice::extra(&self.ctx, self.whole().y - 2.0 * ROOM) } else { 0.0 }
    }

    fn take_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            // The wheel leads to the settings as the menu does, without showing that.
            let wheel = event == Event::Middle;
            if wheel && self.settings.is_some() {
                continue;
            }
            let event = if wheel { Event::Opened { menu: true } } else { event };
            match event {
                Event::Opened { menu } => {
                    self.read_late();
                    // The menu was asked for while they were open.
                    self.close_settings();
                    if self.leaving.take().is_some() {
                        self.put_away();
                    }
                    self.cue(Cue::Open);
                    motion::settle(self.kept.still);
                    self.page = if menu { Page::Menu } else { Page::Main };
                    // If it closed with a button held down, nobody heard it being let go.
                    self.ctx.input_mut(|i| i.pointer = Default::default());
                    (self.hushed, self.unseen, self.open, self.toast, self.linger) = (false, true, true, None, None);
                    (self.opened, self.had_focus) = (Instant::now(), false);
                    self.high = (self.free)();
                    self.look_along();
                    self.show_dims();
                    self.asks_again();
                    // Written down once it's closed: saving takes a moment, and the popup would come that much later.
                    let here = platform::anchor();
                    self.elsewhere |= self.kept.anchor != here;
                    self.kept.anchor = here;
                }
                Event::Shown => {
                    self.unseen = false;
                    motion::begin(&self.ctx, opening());
                }
                Event::Beside if self.settings.is_some() => {}
                // There's something to watch here. Whoever clicks beside it after that still closes it.
                Event::Beside if self.run.is_some() => platform::watch(),
                Event::Beside => self.close(),
                Event::Closed if self.settings.is_none() => self.close(),
                Event::Closed => {}
                Event::Keys(at) => {
                    if let Some(id) = self.keyed.get(at).cloned() {
                        self.quietly_to(&id, if self.kept.ask { Closing::AskAfter } else { Closing::Yes });
                    }
                }
                Event::Quit => self.quit(),
                Event::Middle | Event::Due => {}
            }
            if wheel {
                self.to_settings();
            }
        }
        // Should it not be drawn any more, it still has to go.
        if self.leaving.is_some_and(|since| since.elapsed() > Duration::from_millis(500)) {
            self.gone();
        }
        self.take_news();
        if self.run.is_none() && !self.lent && let Some((id, when)) = self.waiting.take() {
            self.came(&id, when);
        }
        while let Ok(found) = self.finder.1.try_recv() {
            match found {
                Found::Outputs(outputs) => self.outputs = outputs,
                Found::Apps(apps, games) => (self.apps, self.games) = (Some(apps), games),
                Found::Gentle(scenes) => self.fill(&scenes),
                Found::Original(scenes) => self.replace(scenes, ORIGINAL),
                Found::Icon(name, icon) => drop(self.icons.insert(name, icon)),
                Found::Icons => self.fetching = false,
                Found::Mics(mics) => self.mics = mics,
                Found::Monitors(here, desks, connected) => {
                    if self.kept.meet(&here) | self.kept.seat(&desks) {
                        self.keep();
                    }
                    self.here = Some((here, connected));
                }
                Found::Places(id, places, left_out) => self.placed(&id, places, &left_out),
                Found::Late(id, words) => {
                    let (words, name) = (words.join(". "), self.kept.scene(&id).map(|s| s.name.clone()).unwrap_or_default());
                    if self.open { self.say(words) } else { self.notify(format!("{name} is on"), words) }
                }
                Found::Dims(id) => self.dimming(id),
                Found::Was(scene, before) => {
                    if scene == self.now.active && let Some(back) = &mut self.now.back {
                        let was = back.before.clone();
                        back.before.fill(&before);
                        if back.before != was {
                            self.keep_now();
                        }
                    }
                }
                Found::Came(id, when) => self.came(&id, when),
                Found::Over(now) => self.ended(now),
                Found::Closed(apps, now) => self.closed(&apps, now),
                Found::Begun => self.begin(),
                Found::Free => {
                    self.read_late();
                }
                Found::Saved(Ok(())) => self.toast = Some(Toast::good("Saved")),
                Found::Saved(Err(why)) | Found::Loaded(Err(why)) => self.say(why),
                Found::Loaded(Ok((scenes, pictures))) => {
                    self.kept.pictures.splice(0..0, pictures.into_iter().filter(|new| !self.kept.pictures.iter().any(|own| own.id == new.id)).collect::<Vec<_>>());
                    if self.run.is_some() { self.loaded = Some(scenes) } else { self.replace(scenes, "Scenes loaded") }
                }
                Found::Picture(scene, own) => self.picture_came(&scene, own),
            }
        }
    }

    /// Only if sounds are wanted.
    fn cue(&self, cue: Cue) {
        if self.kept.sounds && self.kept.loud > 0 {
            let loud = self.kept.loud;
            self.ask(move |pc, _| pc.play(cue, loud));
        }
    }

    /// Asks Windows something on another thread.
    fn ask(&self, what: impl FnOnce(&mut dyn System, &dyn Fn(Found)) + Send + 'static) {
        let (source, send, ctx) = (self.source.clone(), self.finder.0.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            what(&mut *source.system(), &|found| {
                let _ = send.send(found);
                ctx.request_repaint();
            });
        });
    }

    fn fetch_icons(&mut self) {
        if self.fetching || self.wanted.is_empty() {
            return;
        }
        self.fetching = true;
        let wanted = std::mem::take(&mut self.wanted);
        self.ask(move |pc, tell| {
            for app in wanted {
                tell(Found::Icon(app.name.clone(), pc.picture(&app)));
            }
            tell(Found::Icons);
        });
    }

    fn files(&self) -> [PathBuf; 3] {
        [Kept::file(&self.folder), Now::file(&self.folder), Night::file(&self.folder)]
    }

    /// Looks now and then whether what couldn't be read at the start can be, until it can. Usually there's nothing to wait for.
    fn wait_for_files(&self) {
        let files = self.files();
        if !files.iter().any(|file| disk::unread(file)) {
            return;
        }
        self.ask(move |_, tell| {
            while files.iter().any(|file| disk::unread(file)) {
                std::thread::sleep(FREE);
                tell(Found::Free);
            }
        });
    }

    /// Takes over what couldn't be read at the start, if it can be by now. What was in the files counts, and not what stood in for it.
    /// True if the scenes are others now.
    fn read_late(&mut self) -> bool {
        // What's going on now writes things down itself.
        if self.run.is_some() || self.lent {
            return false;
        }
        let [scenes, now, night] = self.files().map(|file| disk::back(&file));
        if now {
            self.now = Now::load(&self.folder);
        }
        if night {
            let mut night = hold(&self.night);
            let active = night.active.take();
            *night = Night::load(&self.folder);
            night.active = active;
        }
        if scenes {
            self.kept = Kept::load(&self.folder);
            if !self.open {
                platform::set_anchor(self.kept.anchor);
            }
            self.question = None;
            self.toast = Some(Toast::good("Your scenes are back"));
        }
        if scenes || now || night {
            self.listen();
        }
        scenes
    }

    fn keep(&mut self) {
        // A new version that's starting has the files to itself.
        if self.lent || self.read_late() {
            return;
        }
        self.elsewhere = false;
        self.toast.take_if(|toast| matches!(&toast.undo, Some(Undo::All(gone)) if gone.late(&self.kept.scenes)));
        if let Err(why) = self.kept.save(&self.folder) {
            self.say(format!("Not saved. {why}"));
        }
        self.listen();
    }

    // ------------------------------------------------------------ scenes that come without a click

    /// Listens for the scenes' keys, and looks out for those that come by themselves.
    fn listen(&mut self) {
        if self.lent {
            return;
        }
        let keys: Vec<(String, Keys)> = self.kept.scenes.iter().filter_map(|s| Some((s.id.clone(), s.keys?))).collect();
        let refused = self.set_keys(&keys.iter().map(|(_, keys)| *keys).collect::<Vec<_>>());
        self.keyed = keys.into_iter().map(|(id, _)| id).collect();
        self.taken = refused.into_iter().map(|at| self.keyed[at].clone()).collect();
        self.tend();
        self.watch();
    }

    /// Tells the one who looks out for them which scenes come by themselves, and when the one that's on is over.
    fn watch(&mut self) {
        if self.lent {
            return;
        }
        let source = &self.source;
        // A switch that's going on writes down its own.
        if self.run.is_none() && self.now.follow(&self.kept, || source.system().clock().whole()) {
            self.keep_now();
        }
        let scenes: Vec<Scene> = self.kept.scenes.iter().filter(|s| s.watches()).cloned().collect();
        let watched = Watched { scenes, end: self.now.timed.as_ref().filter(|t| t.ends()).cloned(), patience: if self.real() { CLOSED } else { Duration::ZERO }, held: false };
        if self.watcher.is_none() {
            if watched.scenes.is_empty() {
                return;
            }
            let (send, orders) = mpsc::channel::<Watched>();
            self.watcher = Some(send);
            self.ask(move |pc, tell| {
                let mut watcher = Watcher::default();
                let mut watched = Watched::default();
                loop {
                    // With nothing to look out for it sleeps until there is.
                    let news = match watched.rest() {
                        Some(long) => orders.recv_timeout(long),
                        None => orders.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
                    };
                    match news {
                        Ok(now) => watched = now,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                    match watcher.look(pc, &watched) {
                        Some(Word::Came(id, when)) => tell(Found::Came(id, when)),
                        Some(Word::Over(now)) => tell(Found::Over(now)),
                        Some(Word::Closed(apps, now)) => tell(Found::Closed(apps, now)),
                        None => {}
                    }
                }
            });
        }
        if let Some(watcher) = &self.watcher {
            let _ = watcher.send(watched);
        }
    }

    /// Gives back which of them another program has.
    fn set_keys(&self, keys: &[Keys]) -> Vec<usize> {
        match &self.source {
            Source::Real => platform::set_keys(keys.iter().map(|k| (u32::from(k.with), u32::from(k.key))).collect()),
            Source::MadeUp(pc) => {
                let taken = pc.world().taken;
                keys.iter().enumerate().filter(|(_, k)| taken.contains(k)).map(|(at, _)| at).collect()
            }
        }
    }

    fn came(&mut self, id: &str, when: Option<i64>) {
        // It's said only once, so it isn't lost.
        if self.run.is_some() || self.lent {
            self.waiting = Some((id.to_owned(), when));
            return;
        }
        let Some(scene) = self.kept.scene(id) else { return };
        // It may have been told off while the word was on its way. And an app that a scene has just opened isn't a reason to leave it.
        let ours = |app: &scene::App| self.ours.as_ref().is_some_and(|(apps, when)| when.elapsed() < Duration::from_secs(60) && apps.iter().any(|one| one.same(app)));
        let by = match when {
            Some(when) => scene.at.map(|_| By::Time(when)),
            None => scene.starts.clone().filter(|app| !ours(app)).map(By::App),
        };
        let Some(by) = by else { return };
        if self.now.active.as_deref() != Some(id) {
            (self.slowly, self.by) = (true, Some(by));
            self.quietly_to(id, Closing::AskAfter);
            (self.slowly, self.by) = (false, None);
        } else if let (By::Time(since), Some(at), Some(timed)) = (by, scene.at, self.now.timed.as_mut().filter(|timed| timed.with.is_some())) {
            // It's on because of its app, and would have come now anyway.
            timed.at_its_time(at, since);
            self.keep_now();
            self.watch();
        }
    }

    fn begin_in(&mut self, long: Duration) {
        self.begins = true;
        self.ask(move |_, tell| {
            std::thread::sleep(long);
            tell(Found::Begun);
        });
    }

    /// Windows has started. The scene for that comes also if it was on before: its apps aren't open any more.
    fn begin(&mut self) {
        if !self.begins {
            return;
        }
        if self.run.is_some() || self.lent {
            return self.begin_in(Duration::from_secs(1));
        }
        self.read_late();
        self.begins = false;
        let Some(id) = self.kept.first().map(|scene| scene.id.clone()) else { return };
        // One that's on until a time which hasn't come yet stays until then.
        if let Some(timed) = self.now.timed.as_ref().filter(|timed| timed.with.is_none() && timed.until.is_some() && !timed.over(self.source.system().clock().whole())) {
            if self.now.active.as_ref() != Some(&id) {
                return;
            }
            self.by = Some(By::Time(timed.since));
        }
        self.slowly = true;
        self.quietly_to(&id, if self.kept.ask { Closing::AskAfter } else { Closing::Yes });
        (self.slowly, self.by) = (false, None);
    }

    /// The scene that's on may be over. While something else is going on that waits, as it's said again after that.
    fn ended(&mut self, now: i64) {
        if self.run.is_some() || self.lent {
            return;
        }
        let Some(scene) = self.now.active.as_ref().and_then(|id| self.kept.scene(id)).cloned() else { return };
        let Some(timed) = self.now.timed.as_mut().filter(|timed| timed.over(now)) else { return };
        // The PC was off or asleep until its time came once more.
        if let Some(again) = scene.at.and_then(|at| at.within(now)).filter(|start| *start > timed.since) {
            timed.since = again;
            self.keep_now();
            return self.watch();
        }
        let mut timed = timed.clone();
        timed.fold(&self.kept, &|under| under.over(now));
        self.start(Job::Over(Box::new(timed), scene.name));
        self.quietly = true;
    }

    /// The app that the scene came with is closed. If another scene came over that one since, it's only left out of the way back.
    fn closed(&mut self, apps: &[scene::App], now: i64) {
        if self.run.is_some() || self.lent {
            return;
        }
        let Some(scene) = self.now.active.as_ref().and_then(|id| self.kept.scene(id)).cloned() else { return };
        let Some(timed) = self.now.timed.as_mut() else { return };
        let gone = |timed: &Timed| timed.waits_for().is_some_and(|app| apps.contains(app));
        if !gone(timed) {
            let was = timed.clone();
            timed.fold(&self.kept, &gone);
            // Said about how things were a moment ago, there's nothing to do.
            if *timed != was {
                self.keep_now();
                self.watch();
            }
            return;
        }
        // It's its time as well, so it would be on without the app.
        if let Some((at, since)) = scene.at.and_then(|at| Some((at, at.within(now)?))) {
            timed.at_its_time(at, since);
            self.keep_now();
            return self.watch();
        }
        let mut timed = timed.clone();
        timed.fold(&self.kept, &|under| under.over(now) || gone(under));
        self.start(Job::Over(Box::new(timed), scene.name));
        self.quietly = true;
    }

    // ------------------------------------------------------------ brightness outside of a switch

    /// Never waits for a switch that's going on.
    fn night(&self) -> Option<(bool, bool)> {
        self.night.try_lock().ok().map(|night| (night.owes(), night.paused()))
    }

    fn keeper(&mut self) -> &Keeper {
        let (source, send, ctx) = (self.source.clone(), self.finder.0.clone(), self.ctx.clone());
        let night = self.night.clone();
        self.keeper.get_or_insert_with(|| {
            Keeper::start(move || source.system(), night, move |heard| {
                let _ = send.send(match heard {
                    Heard::Dims(scene) => Found::Dims(scene),
                    Heard::Was(scene, before) => Found::Was(scene, before),
                });
                ctx.request_repaint();
            })
        })
    }

    /// Tells the one who looks after the monitors what's on and which scenes dim by themselves. While switching that's not known yet.
    fn tend(&mut self) {
        if self.run.is_some() || self.lent {
            return;
        }
        let (timers, active) = (self.kept.timers(), self.now.active.clone());
        if self.keeper.is_some() || !timers.is_empty() || self.night().is_none_or(|(owes, _)| owes) {
            self.keeper().say(Say::Look(timers, active));
        }
    }

    fn dimming(&mut self, id: String) {
        let Some(name) = self.kept.scene(&id).map(|s| s.name.clone()) else { return };
        self.dims = Some(id);
        self.cue(Cue::Dim);
        if self.open {
            self.show_dims();
        } else if self.kept.tell {
            self.notify("Dimming".into(), format!("{name} dims your screens now. Open Scenes to stop it."));
        }
    }

    /// Said once, with a way to stop it.
    fn show_dims(&mut self) {
        let Some(name) = self.dims.take().and_then(|id| self.kept.scene(&id).map(|s| s.name.clone())) else { return };
        if self.night().is_some_and(|(owes, paused)| owes && !paused) {
            self.toast = Some(Toast { not_now: true, ..Toast::good(format!("Dimming for {name}")) });
        }
    }

    /// Which monitors there are takes them a moment to say.
    fn look_around(&self) {
        self.ask(|pc, tell| {
            let (desks, connected) = (pc.desks(), pc.connected());
            tell(Found::Monitors(pc.monitors(), desks, connected));
        });
    }

    /// Without the popup. What it has to say comes as a message.
    fn quietly_to(&mut self, id: &str, closing: Closing) {
        if self.run.is_none()
            && let Some(scene) = self.kept.scene(id).cloned()
        {
            self.start(Job::Scene(scene, closing));
            self.quietly = true;
        }
    }

    // ------------------------------------------------------------ scenes that go

    /// Other scenes in place of all of these, with a way back.
    fn replace(&mut self, scenes: Vec<Scene>, words: &str) {
        if self.run.is_some() {
            return self.say("Not while it’s switching");
        }
        if scenes.is_empty() {
            return;
        }
        self.again = None;
        self.arrive(&scenes);
        let others = !scenes.iter().all(|s| self.kept.scenes.contains(s));
        let (was, now) = (std::mem::replace(&mut self.kept.scenes, scenes), self.now.clone());
        // A new scene may get the id of one that went, and isn't left out of anything.
        let ids: Vec<String> = self.kept.scenes.iter().map(|s| s.id.clone()).collect();
        self.kept.scenes.iter_mut().filter_map(|s| s.dusk.as_mut()).for_each(|dusk| dusk.except.retain(|id| ids.contains(id)));
        if self.now.active.as_ref().is_some_and(|id| self.kept.scene(id).is_none()) {
            self.now.active = None;
            self.still.clear();
        }
        if let Some(back) = &mut self.now.back
            && back.scene.as_ref().is_some_and(|id| self.kept.scene(id).is_none())
        {
            back.scene = None;
        }
        if let Some(timed) = &mut self.now.timed {
            timed.fold(&self.kept, &|_| false);
            timed.back.scene.take_if(|id| self.kept.scene(id).is_none());
        }
        self.keep_now();
        let left = self.kept.scenes.clone();
        self.toast = Some(Toast::new(words).with(Undo::All(Box::new(Gone { was, now, left, others }))));
        self.keep();
    }

    /// Those that aren't there yet will fade in.
    fn arrive(&self, scenes: &[Scene]) {
        for scene in scenes.iter().filter(|s| self.kept.scene(&s.id).is_none()) {
            motion::begin(&self.ctx, settings::side_id(&scene.id).with("new"));
        }
    }

    fn undo(&mut self) {
        let Some(toast) = &mut self.toast else { return };
        toast.over = Some(Instant::now());
        match toast.undo.take() {
            None => return,
            Some(Undo::One(was)) => return self.put_back(*was),
            Some(Undo::Picture(at, own, wore)) => return self.picture_back(at, own, wore),
            Some(Undo::All(gone)) => {
                let scenes = gone.with(self.kept.scenes.clone());
                let now = gone.now;
                // A scene that was switched to since then is still the one that's on.
                if self.now.active.is_none() {
                    self.now = now;
                    self.keep_now();
                } else if self.now.active == now.active {
                    if let (Some(back), Some(was)) = (&mut self.now.back, now.back) && back.scene.is_none() {
                        back.scene = was.scene;
                    }
                    if self.now.timed.is_some() && now.timed.is_some() {
                        self.now.timed = now.timed;
                    }
                    self.keep_now();
                }
                self.arrive(&scenes);
                self.kept.scenes = scenes;
            }
        }
        self.keep();
    }

    fn keep_now(&mut self) {
        if self.lent {
            return;
        }
        if let Err(why) = self.now.save(&self.folder) {
            self.say(format!("Not saved. {why}"));
        }
    }

    fn say(&mut self, words: impl Into<String>) {
        self.toast = Some(Toast::new(words));
    }

    // ------------------------------------------------------------ starting with Windows

    fn look_along(&mut self) {
        if self.real() {
            self.along = platform::starts_with_windows();
        }
    }

    /// The made-up PC only remembers it.
    fn flip_along(&mut self) {
        if !self.real() {
            self.along ^= true;
            return;
        }
        if let Err(why) = platform::set_starts_with_windows(!self.along) {
            self.say(if popup::store::from_store() { &why } else { popup::here("Windows refused that", "That couldn’t be changed") });
        }
        self.look_along();
    }

    // ------------------------------------------------------------ switching

    fn start(&mut self, job: Job) {
        // What this was about may not be there any more.
        if self.run.is_some() || self.lent || self.read_late() {
            return;
        }
        if !matches!(job, Job::Over(..)) {
            self.begins = false;
        }
        let id = match &job {
            Job::Scene(scene, _) => Some(scene.id.clone()),
            Job::Back(back) => back.scene.clone().or_else(|| self.now.active.clone()),
            Job::Over(timed, _) => timed.back.scene.clone().or_else(|| self.now.active.clone()),
            Job::Close(_) => self.now.active.clone(),
        };
        let after = matches!(&job, Job::Scene(_, Closing::AskAfter));
        let back = matches!(&job, Job::Back(_) | Job::Over(..));
        let way = if let Job::Back(back) = &job { Some(back.clone()) } else { None };
        let over = if let Job::Over(_, name) = &job { Some(name.clone()) } else { None };
        let puts = matches!(&job, Job::Scene(scene, _) if scene.puts && !scene.windows().is_empty());
        // The last one may have left these where it ended.
        motion::jump(&self.ctx, progress(), 0.0);
        forget_words(&self.ctx, step_words());
        let (send, news) = mpsc::channel();
        let (ctx, source, kept, now, folder) = (self.ctx.clone(), self.source.clone(), self.kept.clone(), self.now.clone(), self.folder.clone());
        let (night, slowly, by, finder) = (self.night.clone(), self.slowly, self.by.clone(), self.finder.0.clone());
        let turn = self.turn.clone();
        let mine = turn.fetch_add(1, Ordering::Relaxed) + 1;
        std::thread::spawn(move || {
            let tell = |news| {
                let _ = send.send(news);
                ctx.request_repaint();
            };
            let mut say = |step| tell(News::Step(step));
            let mut pc = source.system();
            let cue = |pc: &mut dyn System, cue| {
                if kept.sounds && kept.loud > 0 {
                    pc.play(cue, kept.loud);
                }
            };
            let mut late = None;
            let end = match job {
                Job::Scene(scene, closing) => {
                    let open = if matches!(closing, Closing::AskFirst | Closing::AskAfter) { switch::open_ones(&mut *pc, &scene.closes) } else { Vec::new() };
                    if closing == Closing::AskFirst && !open.is_empty() {
                        return tell(News::Asks(open));
                    }
                    cue(&mut *pc, Cue::Switch);
                    let mut next = now.clone();
                    let mut keep = |before: &switch::Before| {
                        next = switch::after(&now, &scene.id, before);
                        switch::begun(&now, &next).save(&folder)
                    };
                    let out = hold(&night).to_scene(&mut *pc, &scene, &kept, slowly, closing == Closing::Yes, &mut keep, &mut say);
                    late = out.as_ref().ok().map(|out| (scene.clone(), out.late.clone()));
                    if let (Some(by), Ok(_)) = (by, &out) {
                        let (when, with) = match by {
                            By::Time(when) => (when, None),
                            By::App(app) => (pc.clock().whole(), Some(app)),
                        };
                        let before = next.back.as_ref().map(|back| back.before.clone()).unwrap_or_default();
                        let left = hold(&night).left(&mut *pc, &scene, &before);
                        next = next.time(&now, &scene, &kept, when, with, left);
                    }
                    out.map(|out| (Outcome { still: if closing == Closing::AskAfter { open } else { out.still }, ..out }, Some(next)))
                }
                Job::Back(back) => {
                    cue(&mut *pc, Cue::Back);
                    Ok((hold(&night).back(&mut *pc, back.scene.as_deref(), &back.before, &kept, &mut say), Some(Now { active: back.scene, back: None, timed: None })))
                }
                Job::Over(timed, _) => {
                    cue(&mut *pc, Cue::Back);
                    let next = Now::ended(&timed, &kept);
                    Ok((hold(&night).over(&mut *pc, next.active.as_deref(), &timed.back.before, &timed.left, &kept, &mut say), Some(next)))
                }
                Job::Close(apps) => Ok((switch::close(&mut *pc, &apps, kept.patience, &mut say), None)),
            };
            tell(News::Done(end));
            if let Some((scene, apps)) = late.filter(|(_, apps)| !apps.is_empty()) {
                let words = switch::late(&mut *pc, &scene, &apps, &|| turn.load(Ordering::Relaxed) == mine);
                if !words.is_empty() {
                    let _ = finder.send(Found::Late(scene.id, words));
                    ctx.request_repaint();
                }
            }
        });
        (self.skipped, self.still, self.unasked, self.question, self.quietly) = (Vec::new(), Vec::new(), false, None, false);
        self.again = None;
        self.run = Some(Run { id, step: None, after, back, way, puts, over, news });
    }

    fn switch_to(&mut self, id: &str) {
        self.switch_with(id, if self.kept.ask { Closing::AskFirst } else { Closing::Yes });
    }

    fn switch_with(&mut self, id: &str, closing: Closing) {
        if let Some(scene) = self.kept.scene(id).cloned() {
            self.start(Job::Scene(scene, closing));
        }
    }

    fn go_back(&mut self) {
        if let Some(back) = self.now.back.clone().or_else(|| self.again.clone()) {
            self.start(Job::Back(back));
        }
    }

    fn take_news(&mut self) {
        let Some(run) = &mut self.run else { return };
        let mut end = None;
        loop {
            match run.news.try_recv() {
                Ok(News::Step(step)) => run.step = Some(step),
                Ok(News::Done(what)) => end = Some(what),
                Ok(News::Asks(apps)) => {
                    self.question = run.id.clone().map(|id| Question { id, apps });
                    self.run = None;
                    self.cue(Cue::Look);
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                // It never got to say how it ended.
                Err(mpsc::TryRecvError::Disconnected) => {
                    end = end.or(Some(Err("Something went wrong".into())));
                    break;
                }
            }
        }
        let Some(end) = end else { return };
        let after = self.run.as_ref().is_some_and(|run| run.after);
        let back = self.run.as_ref().is_some_and(|run| run.back);
        let puts = self.run.as_ref().is_some_and(|run| run.puts);
        let (over, way) = self.run.as_mut().map_or((None, None), |run| (run.over.take(), run.way.take()));
        let went_to = self.run.take().and_then(|run| run.id).filter(|_| self.quietly);
        match end {
            Ok((outcome, now)) => {
                if let Some(now) = now {
                    self.now = now;
                    self.keep_now();
                }
                (self.skipped, self.still) = (outcome.skipped, outcome.still);
                self.again = way.filter(|_| !self.skipped.is_empty());
                self.unasked = after && !self.still.is_empty();
                self.ours = self.now.active.as_ref().and_then(|id| self.kept.scene(id)).map(|s| (s.opens.clone(), Instant::now()));
            }
            Err(why) => self.skipped = vec![why],
        }
        self.tend();
        self.watch();
        if let Some(scenes) = self.loaded.take() {
            let again = self.again.take();
            self.replace(scenes, "Scenes loaded");
            // The way back may lead to a scene that's still there.
            self.again = again.filter(|back| back.scene.as_ref().is_none_or(|id| self.kept.scene(id).is_some()));
        }
        if self.settings.is_some() {
            self.look_around();
        }
        motion::begin(&self.ctx, notes());
        if !self.skipped.is_empty() || !self.still.is_empty() {
            self.cue(Cue::Look);
        } else if !back {
            self.cue(if puts { Cue::Placed } else { Cue::Done });
        }
        let long = if self.skipped.is_empty() && self.still.is_empty() { 5 } else { 20 };
        (self.linger, self.had_focus) = (Some(Instant::now() + Duration::from_secs(long)), false);
        if self.settings.is_some() {
            // The cards that say so are on the popup.
            if let Some(words) = self.still_words().into_iter().chain(self.skipped.drain(..)).reduce(|all, one| format!("{all}. {one}")) {
                self.say(words);
            }
        } else if !self.open && let Some(words) = self.still_words().or_else(|| self.skipped.first().cloned()) {
            let title = match over {
                Some(name) => format!("{name} is over"),
                None => went_to.and_then(|id| self.kept.scene(&id)).map_or_else(|| NAME.into(), |scene| format!("{} is on", scene.name)),
            };
            self.notify(title, words);
        } else if !self.open && self.kept.tell && let Some(name) = over {
            let to = self.now.active.as_ref().and_then(|id| self.kept.scene(id)).map_or_else(|| "Back to how it was".into(), |scene| format!("Back to {}", scene.name));
            self.notify(format!("{name} is over"), to);
        } else if !self.open && self.kept.tell && let Some(scene) = went_to.and_then(|id| self.kept.scene(&id)) {
            self.notify(format!("{} is on", scene.name), "Switched by itself".into());
        }
    }

    /// The made-up PC only writes it down.
    fn notify(&self, title: String, words: String) {
        match &self.source {
            Source::Real => platform::notify(tray_picture(), title, words),
            Source::MadeUp(pc) => pc.change(|w| w.log.push(format!("message {title}: {words}"))),
        }
    }

    fn still_words(&self) -> Option<String> {
        let one = self.still.len() == 1;
        (!self.still.is_empty()).then(|| format!("{} {} still open", named(&self.still), if one { "is" } else { "are" }))
    }

    /// What the button that undoes the last switch says.
    fn back_says(&self) -> Option<String> {
        let Some(back) = self.now.back.as_ref() else { return self.again.is_some().then(|| "Try again".into()) };
        let scene = back.scene.as_ref().filter(|id| self.now.active.as_ref() != Some(id)).and_then(|id| self.kept.scene(id));
        Some(scene.map_or_else(|| "Go back".into(), |scene| format!("Go back to {}", scene.name)))
    }

    // ------------------------------------------------------------ a new version

    /// Whether a new version can take over: not during a switch or while its apps are still coming up, as their windows are waited for,
    /// nor while something's asked, typed or chosen that would be lost.
    fn is_free(&self) -> bool {
        let coming = self.ours.as_ref().is_some_and(|(apps, when)| !apps.is_empty() && when.elapsed() < Duration::from_secs(60));
        let asks = self.question.is_some() || !self.still.is_empty() || self.waiting.is_some() || self.begins || self.toast.as_ref().is_some_and(|toast| toast.undo.is_some());
        self.run.is_none() && !coming && !asks && !self.settings.as_ref().is_some_and(settings::Settings::in_use)
    }

    /// The new version gets the keys, the scenes that come by themselves and the monitors, so this one lets go of them before it starts.
    /// The day comes back first, as when it's quit: the new one dims again if it's still time to. If it didn't start, this one goes on.
    fn lend(&mut self) {
        let starts = match self.updates.stage() {
            renew::Stage::Starting => true,
            renew::Stage::Ready => self.lent || self.is_free(),
            _ => false,
        };
        if starts == self.lent {
            return;
        }
        if starts {
            self.set_keys(&[]);
            if let Some(watcher) = &self.watcher {
                let _ = watcher.send(Watched { held: true, ..Default::default() });
            }
            self.bring_day();
            self.keeper = None;
        }
        self.lent = starts;
        if !starts {
            // With what was changed in the meantime, if anything. It listens again as well.
            self.keep();
            self.keep_now();
        }
    }

    /// Nothing would do that until the next start.
    fn bring_day(&self) {
        if self.night().is_none_or(|(owes, _)| owes) && let Some(keeper) = &self.keeper {
            keeper.end(Duration::from_secs(1));
        }
    }

    // ------------------------------------------------------------ pictures

    /// What a scene looks like: its drawing, if its own picture isn't there or can't be read.
    fn backdrop(&self, scene: &Scene) -> Backdrop {
        match scene.own() {
            Some(id) if !self.kept.pictures.iter().any(|own| own.id == id) || matches!(self.photos.get(id), Some(None)) => scene.look.into(),
            _ => scene.backdrop(),
        }
    }

    fn photo(&mut self, id: &str) -> Option<Arc<image::RgbImage>> {
        let pictures = &self.kept.pictures;
        self.photos.entry(id.to_owned()).or_insert_with(|| pictures.iter().find(|own| own.id == id).and_then(Own::pixels).map(Arc::new)).clone()
    }

    /// The same, moving gently while `on`. At rest it's just that picture again, and nothing is drawn for it.
    #[allow(clippy::too_many_arguments)]
    fn living(&mut self, painter: &Painter, rect: Rect, size: Vec2, radius: f32, view: &Backdrop, id: Id, on: bool) {
        let ctx = painter.ctx().clone();
        let much = motion::turn(&ctx, id.with("life"), on && !motion::calm(), 0.5);
        if much <= 0.0 || motion::calm() {
            self.lives.remove(&id);
            return self.view_of(painter, rect, size, radius, view, true);
        }
        ctx.request_repaint_after(motion::BEAT);
        let now = ctx.input(|i| i.time);
        let life = scenery::Life { much, at: (now % scenery::ROUND) as f32 };
        let Backdrop::Drawn(drawing, colours) = *view else {
            // An own picture comes a little closer, and drifts.
            let closer = 1.0 - 0.045 * motion::ease(much);
            let off = vec2(life.sway(5.0, 0.0), life.sway(4.0, 1.0)) * 0.016;
            let texture = self.texture(&ctx, size, view, true);
            return cover_part(painter, rect, round(radius), &texture, closer, off, Color32::WHITE);
        };
        let size = (size * ctx.pixels_per_point()).round();
        let size = [size.x as usize, size.y as usize];
        match self.lives.get_mut(&id).filter(|moving| moving.of.0 == *view && moving.of.1 == size) {
            // A fast screen asks more often than anyone can see.
            Some(moving) if (now - moving.drawn).abs() > 0.012 => {
                // Only what may have moved is sent to the graphics card again.
                let [left, top, right, bottom] = moving.picture.stir(life);
                let dots = |line: usize| moving.picture.dots[(line * size[0] + left) * 3..(line * size[0] + right) * 3].chunks_exact(3);
                let part = (top..bottom).flat_map(|line| dots(line).map(|dot| Color32::from_rgb(dot[0], dot[1], dot[2]))).collect();
                moving.texture.set_partial([left, top], egui::ColorImage::new([right - left, bottom - top], part), egui::TextureOptions::LINEAR);
                moving.drawn = now;
            }
            Some(_) => {}
            None => {
                let picture = scenery::Moving::new((drawing, colours), size[0], size[1], 0.62, life);
                let texture = ctx.load_texture("life", egui::ColorImage::from_rgb(size, &picture.dots), egui::TextureOptions::LINEAR);
                self.lives.insert(id, Moving { texture, picture, of: (view.clone(), size), drawn: now });
            }
        }
        cover(painter, rect, round(radius), &self.lives[&id].texture, Color32::WHITE);
    }

    /// A scene's picture in this box, made once for each size.
    fn view(&mut self, painter: &Painter, rect: Rect, radius: f32, view: &Backdrop, dark: bool) {
        self.view_of(painter, rect, rect.size(), radius, view, dark);
    }

    /// `size` is what it's made for, if the box is a little more or less just now.
    fn view_of(&mut self, painter: &Painter, rect: Rect, size: Vec2, radius: f32, view: &Backdrop, dark: bool) {
        let texture = self.texture(painter.ctx(), size, view, dark);
        cover(painter, rect, round(radius), &texture, Color32::WHITE);
    }

    fn texture(&mut self, ctx: &egui::Context, size: Vec2, view: &Backdrop, dark: bool) -> TextureHandle {
        /// More than are ever in sight at once. While an own picture is moved there's a new one every frame.
        const MANY: usize = 60;
        let size = (size * ctx.pixels_per_point()).round();
        let (wide, high) = (size.x.max(1.0) as usize, size.y.max(1.0) as usize);
        let key = (view.clone(), wide as u32, high as u32, dark);
        let frame = ctx.cumulative_frame_nr();
        if let Some((texture, used)) = self.views.get_mut(&key) {
            *used = frame;
            return texture.clone();
        }
        let dots = match view {
            Backdrop::Drawn(drawing, colours) => scenery::picture((*drawing, *colours), wide, high, if dark { 0.62 } else { 0.0 }, scenery::Life::default()),
            Backdrop::Own(id, frame) => match self.photo(id) {
                Some(photo) => backdrop::photo(&photo, *frame, wide, high, dark),
                // From the next frame on there's a drawing.
                None => {
                    ctx.request_repaint();
                    return ctx.load_texture("view", egui::ColorImage::filled([1, 1], CARD), egui::TextureOptions::LINEAR);
                }
            },
        };
        let texture = ctx.load_texture("view", egui::ColorImage::from_rgb([wide, high], &dots), egui::TextureOptions::LINEAR);
        if self.views.len() >= MANY {
            self.views.retain(|_, (_, used)| *used + 2 >= frame);
        }
        self.views.insert(key, (texture.clone(), frame));
        texture
    }

    /// An app's logo, its own icon, or its first letter.
    fn logo(&mut self, painter: &Painter, middle: Pos2, size: f32, app: &scene::App, ink: f32) {
        let ctx = painter.ctx().clone();
        let across = (size * ctx.pixels_per_point()).round() as u32;
        let rect = Rect::from_center_size(middle, Vec2::splat(size));
        let key = (app.name.clone(), across);
        if !self.faces.contains_key(&key) {
            let plain = app.name.to_lowercase().replace(' ', "");
            let known = logos::find(&app.exe).or_else(|| logos::find(&plain)).and_then(logos::pixels);
            let picture = known.or_else(|| self.icons.get(&app.name).cloned().flatten());
            let Some(picture) = picture else {
                if self.asked.insert(app.name.clone()) {
                    self.wanted.push(app.clone());
                    ctx.request_repaint();
                }
                let mut painter = painter.clone();
                painter.multiply_opacity(ink);
                return letter(&painter, rect, size * 0.27, &app.name, own_colour(&app.name));
            };
            let small = image::imageops::resize(&premultiplied(picture), across, across, image::imageops::FilterType::CatmullRom);
            let dots = egui::ColorImage::from_rgba_premultiplied([across as usize; 2], small.as_raw());
            self.faces.insert(key.clone(), ctx.load_texture(&app.name, dots, egui::TextureOptions::LINEAR));
        }
        cover(painter, rect, round(0.0), &self.faces[&key], Color32::WHITE.gamma_multiply(ink));
    }

    // ------------------------------------------------------------ a frame

    /// The bar and Alt + F4 can ask any window to close. That's for the window: the program goes on. Drawing may be held back, and
    /// unanswered this would end it.
    fn asked_to_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.close();
        }
    }

    /// On a low screen all of the settings are drawn smaller, or their lower part would be out of reach. False if this frame is still
    /// the size it was.
    fn fit(&mut self, ctx: &egui::Context) -> bool {
        let dots = SETTINGS * ctx.pixels_per_point() / self.fitted;
        let room = if self.settings.is_some() { (self.room)(self.window) } else { None };
        let fitted = room.map_or(1.0, |(wide, high)| (wide as f32 / dots.x).min(high as f32 / dots.y).min(1.0));
        if (fitted - self.fitted).abs() < 0.001 {
            return true;
        }
        ctx.set_zoom_factor(ctx.zoom_factor() / self.fitted * fitted);
        self.fitted = fitted;
        false
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        notice::drawn(&ctx);
        pull::begin(&ctx, popup_page::WIDEST);
        if !self.is_pulled() {
            pull::plain();
        }
        self.fetch_icons();
        let fits = self.fit(&ctx);
        if self.settings.is_some() {
            self.draw_settings(ui);
            if self.settings.is_some() && fits {
                let size = (SETTINGS * ctx.pixels_per_point()).round();
                self.window.centre((size.x as i32, size.y as i32));
            }
            return;
        }
        let whole = self.whole();
        let extra = self.extra();
        let window = whole + vec2(0.0, extra);
        let all = Rect::from_min_size(pull::corner(&ctx, window).unwrap_or(pos2(menu::across(&ctx, whole.x), 0.0)), window).shrink(ROOM);
        let sheet = notice::beside(&ctx, all, extra);
        let asks = notice::card_at(&ctx, all);
        // Before the input is looked at, as this may ask the context something too.
        let pulls = self.limits().is_some();
        let (focused, escape, beside) = ctx.input(|i| {
            let beside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !sheet.contains(at) && !(self.page == Page::Main && (notice::on_badge(&self.updates, sheet, at) || pulls && pull::holds(i, sheet, at))) && !asks.is_some_and(|card| card.contains(at)));
            (i.viewport().focused == Some(true), i.key_pressed(Key::Escape), beside)
        });
        let left = !focused && self.had_focus && self.opened.elapsed() > Duration::from_millis(250);
        if focused && !self.had_focus {
            self.had_focus = true;
            platform::has_focus();
        }
        let back = escape && self.page == Page::News;
        if back {
            self.page = Page::Main;
        }
        let mut gone = escape && !back || beside || left && self.run.is_none();
        if let Some(until) = self.linger.filter(|_| self.open && !focused && self.run.is_none()) {
            let rest = until.saturating_duration_since(Instant::now());
            gone |= rest.is_zero();
            ctx.request_repaint_after(rest);
        }
        gone &= self.leaving.is_none();
        if gone {
            self.close();
        } else if !focused && self.had_focus && self.run.is_none() {
            ctx.request_repaint_after(Duration::from_millis(260).saturating_sub(self.opened.elapsed()));
        }
        let open = if self.unseen { 0.0 } else { motion::run(&ctx, opening(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH)) };
        let mut there = open;
        if self.leaving.is_some() {
            let Some(gone) = motion::run(&ctx, leaving(), motion::QUICK) else { return self.gone() };
            there *= 1.0 - motion::ease(gone / motion::QUICK);
        }
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let up = vec2(0.0, motion::near(ui.ctx(), 8.0 * (1.0 - open) + 4.0 * (open - there)));
            let (sheet, all) = (sheet.translate(up), all.translate(up));
            ui.multiply_opacity(there);
            look::sheet(ui.painter(), sheet);
            let page = self.page;
            match page {
                Page::Menu => self.menu(ui, sheet),
                Page::Main => self.main(ui, sheet),
                Page::News => {
                    if !notice::page(ui, sheet, &self.updates, NAME, own_logo) {
                        self.page = Page::Main;
                    }
                }
            }
            self.draw_toast(ui, sheet, false);
            if page == Page::Main && self.settings.is_none() && notice::badge(ui, sheet, &self.updates) {
                self.page = Page::News;
            }
            if page == Page::Main && self.page == Page::Main && self.settings.is_none()
                && let Some(limits) = self.limits()
            {
                pull::edges(ui, sheet, limits, |at| notice::on_badge(&self.updates, sheet, at));
            }
            if page == Page::Main && self.page == Page::Main && self.settings.is_none()
                && let Some(answer) = notice::ask(ui, all, NAME, own_logo)
            {
                self.updates.answer(answer);
            }
            if self.leaving.is_some() {
                // Nothing on it can be pressed any more.
                ui.interact(all, Id::unique("leaving"), Sense::click_and_drag());
            }
        });
        if self.settings.is_some() {
            // It becomes another window from the next frame on.
            return;
        }
        let size = (if gone { whole } else { self.whole() }) + vec2(0.0, self.extra());
        let size = (size * ctx.pixels_per_point()).round();
        if size != self.size {
            self.size = size;
            ctx.request_repaint();
        }
        if !self.hushed && fits {
            pull::place(self.window, (size.x as i32, size.y as i32));
        }
    }

    /// At the bottom of the popup, and beside the title of the settings: the rows there reach down to its edge.
    fn draw_toast(&mut self, ui: &egui::Ui, area: Rect, up: bool) {
        let Some(toast) = &self.toast else { return };
        #[allow(non_snake_case)]
        let LONG: f32 = if toast.undo.is_some() || toast.not_now { 9.0 } else { 5.0 };
        let gone = toast.since.elapsed().as_secs_f32();
        let left = toast.over.map_or(LONG - gone, |over| if motion::calm() { 0.0 } else { Toast::OUT - over.elapsed().as_secs_f32() });
        if left <= 0.0 {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_secs_f32((left - Toast::OUT).max(0.016)));
        let there = if motion::calm() { 1.0 } else { motion::ease(gone / 0.14).min(left / Toast::OUT).clamp(0.0, 1.0) };
        let over = toast.over.is_some();
        let away = 4.0 * (1.0 - there);
        let middle = |high: f32| pos2(area.center().x, if up { area.top() + 33.0 - away } else { area.bottom() - 14.0 - high / 2.0 + away });
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(there);
        // What's undone is gone by now, but it still says so on its way out.
        if toast.undo.is_some() || toast.not_now || over {
            let says = if toast.not_now { "Not now" } else { "Undo" };
            let words = layout(&painter, &toast.words, bold(13.0), 260.0, TEXT);
            let wide = button_width(ui, says, false);
            let size = vec2(words.size().x + wide + 34.0, 42.0);
            let rect = Rect::from_center_size(middle(size.y), size);
            painter.add(look::SHADOW.as_shape(rect, round(13.0)));
            painter.rect(rect, round(13.0), RAISED, Stroke::new(1.0, white(26)), egui::StrokeKind::Inside);
            painter.galley(pos2(rect.left() + 16.0, rect.center().y - words.size().y / 2.0), words, TEXT);
            let place = Rect::from_min_size(pos2(rect.right() - 7.0 - wide, rect.center().y - 14.0), vec2(wide, 28.0));
            // So that a click between the words and the button doesn't reach what's below.
            ui.interact(rect, Id::unique("toast"), Sense::click_and_drag());
            if button(&fade(ui, there), place, Id::unique("undo"), says, None, Kind::Main, true) && !over {
                if says == "Undo" {
                    self.undo();
                } else {
                    if let Some(toast) = &mut self.toast {
                        toast.over = Some(Instant::now());
                    }
                    self.keeper().say(Say::NotNow);
                }
            }
            return;
        }
        let ink = if toast.good { TEXT } else { WARM };
        let mut job = egui::text::LayoutJob::simple(toast.words.clone(), bold(13.0), ink, if up { 340.0 } else { area.width() - 56.0 });
        job.halign = egui::Align::Center;
        let galley = painter.layout_job(job);
        let size = galley.size() + vec2(30.0, 17.0);
        let rect = Rect::from_center_size(middle(size.y), size);
        painter.add(look::SHADOW.as_shape(rect, round(12.0)));
        painter.rect(rect, round(12.0), RAISED, Stroke::new(1.0, white(26)), egui::StrokeKind::Inside);
        painter.galley(pos2(rect.center().x, rect.center().y - galley.size().y / 2.0), galley, ink);
    }

    /// True if they were open.
    fn close_settings(&mut self) -> bool {
        self.keep_typed();
        // Keys that were being chosen when it closed are let go of.
        if self.settings.as_ref().is_some_and(settings::Settings::recording) {
            self.listen();
        }
        let were = self.settings.take().is_some();
        if were {
            self.lighten();
            self.put_away();
            self.page = Page::Main;
            self.keep_place();
        }
        were
    }

    fn close(&mut self) {
        pull::let_go();
        if self.close_settings() {
            self.window.gather();
        } else if self.open && !motion::calm() {
            if self.leaving.is_none() {
                self.leaving = Some(Instant::now());
                motion::begin(&self.ctx, leaving());
            }
            // Whatever happens from now on, nobody's looking at it.
            (self.had_focus, self.open, self.linger) = (false, false, None);
        } else if self.leaving.is_none() {
            self.gone();
        }
    }

    /// It has faded.
    fn gone(&mut self) {
        (self.leaving, self.unseen) = (None, true);
        self.put_away();
        self.window.hide();
        self.keep_place();
    }

    /// Writes down where the icon is now, if that's somewhere else than before.
    fn keep_place(&mut self) {
        if self.elsewhere {
            self.keep();
        }
    }

    /// Lets go of what only the settings showed. What's on the popup stays, so that it opens at once.
    fn lighten(&mut self) {
        // The app's own logo, which only these pages show.
        self.ctx.data_mut(|d| d.remove_by_type::<TextureHandle>());
        // The settings may have been drawn smaller, and the popup isn't.
        let scale = self.ctx.pixels_per_point() / self.fitted;
        let card = (self.card_made() * scale).round();
        self.views.retain(|(_, wide, high, _), _| (*wide as f32, *high as f32) == (card.x, card.y));
        self.lives.clear();
        let worn: HashSet<&str> = self.kept.scenes.iter().flat_map(|s| s.opens.iter().chain(&s.closes).chain(&s.starts)).map(|app| app.name.as_str()).collect();
        self.icons.retain(|name, _| worn.contains(name.as_str()));
        self.asked.retain(|name| worn.contains(name.as_str()));
        let logo = (popup_page::LOGO * scale).round() as u32;
        self.faces.retain(|(name, across), _| *across == logo && worn.contains(name.as_str()));
    }

    fn put_away(&mut self) {
        (self.had_focus, self.open, self.linger) = (false, false, None);
        // What was left out was there to be read. What's still open stays a question.
        self.skipped.clear();
        self.question = None;
        self.updates.seen();
        // What's drawn stays, so they're only needed again for another size.
        self.photos.retain(|_, photo| photo.is_none());
    }

    fn open_settings(&mut self, section: settings::Section) {
        self.settings = Some(settings::Settings::at(section));
        (self.page, self.open, self.toast, self.linger) = (Page::Main, true, None, None);
        self.look_along();
        self.ask(|pc, tell| {
            tell(Found::Outputs(pc.outputs()));
            tell(Found::Mics(pc.mics()));
        });
        self.look_around();
        motion::begin(&self.ctx, settings::turned());
        self.window.spread();
        self.size = Vec2::ZERO;
        self.ctx.request_repaint();
    }

    fn quit(&mut self) {
        self.keep_typed();
        self.window.hide();
        self.keep_place();
        self.bring_day();
        #[cfg(test)]
        if monkey_tests::STAYS.load(std::sync::atomic::Ordering::Relaxed) {
            return self.close();
        }
        platform::leave()
    }
}

/// "Discord", "Steam and Discord" or "3 apps".
fn named(apps: &[scene::App]) -> String {
    match apps {
        [one] => one.name.clone(),
        [one, two] => format!("{} and {}", one.name, two.name),
        more => format!("{} apps", more.len()),
    }
}

/// Our own, made once for each size.
fn own_logo(painter: &Painter, middle: Pos2, size: f32) {
    let ctx = painter.ctx();
    let across = (size * ctx.pixels_per_point()).round() as u32;
    let id = Id::unique(("mark", across));
    let mark = ctx.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).expect("it's in the program").into_rgba8();
        let small = image::imageops::resize(&premultiplied(icon), across, across, image::imageops::FilterType::CatmullRom);
        let made = ctx.load_texture("mark", egui::ColorImage::from_rgba_premultiplied([across as usize; 2], small.as_raw()), egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    });
    cover(painter, Rect::from_center_size(middle, Vec2::splat(size)), round(0.0), &mark, Color32::WHITE);
}

/// So that see-through dots don't lend their colour to their neighbours when it's made smaller.
fn premultiplied(mut picture: image::RgbaImage) -> image::RgbaImage {
    for dot in picture.pixels_mut() {
        (0..3).for_each(|c| dot[c] = (u32::from(dot[c]) * u32::from(dot[3]) / 255) as u8);
    }
    picture
}

impl eframe::App for App {
    /// Also runs while the popup is hidden.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.asked_to_close(ctx);
        // A new version is taking over, and whatever comes in is for that one.
        if platform::is_aside() {
            return;
        }
        self.take_events();
        // Everything is only lent once there's something to put in place, and it may be got before that.
        notice::seek(&self.updates, self.is_free(), self.settings.is_none());
        self.lend();
        notice::tend(&self.updates, NAME, self.lent, self.settings.is_none());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

fn opening() -> Id {
    Id::unique("opening")
}

fn leaving() -> Id {
    Id::unique("leaving")
}

fn notes() -> Id {
    Id::unique("notes")
}

fn progress() -> Id {
    Id::unique("progress")
}

fn step_words() -> Id {
    Id::unique("step words")
}

/// How far the wheel turned in this frame, up being more.
fn notches(ctx: &egui::Context) -> f32 {
    ctx.input(|i| {
        let turned = i.events.iter().filter_map(|event| match event {
            egui::Event::MouseWheel { unit, delta, .. } => Some(match unit {
                egui::MouseWheelUnit::Point => delta.y / 50.0,
                egui::MouseWheelUnit::Line => delta.y,
                egui::MouseWheelUnit::Page => delta.y * 5.0,
            }),
            _ => None,
        });
        turned.sum()
    })
}

/// A list or page that may be longer than its room. The wheel moves it over `area`. Gives back how far down it is.
fn roll(ui: &egui::Ui, id: Id, scroll: &mut f32, area: Rect, all: f32, step: f32) -> f32 {
    let more = (all - area.height()).max(0.0);
    if more > 0.0 && ui.rect_contains_pointer(area) {
        *scroll -= notches(ui.ctx()) * step;
    }
    *scroll = scroll.clamp(0.0, more);
    motion::near(ui.ctx(), motion::follow(ui.ctx(), id, *scroll, motion::QUICK).min(more))
}

fn scroll_bar(painter: &Painter, area: Rect, all: f32, at: f32) {
    let more = all - area.height();
    if more > 0.5 {
        let track = Rect::from_min_max(pos2(area.right() - 6.0, area.top() + 6.0), pos2(area.right() - 3.0, area.bottom() - 6.0));
        let long = track.height() * area.height() / all;
        painter.rect_filled(Rect::from_min_size(track.min + vec2(0.0, (track.height() - long) * at / more), vec2(3.0, long)), round(2.0), white(46));
    }
}
