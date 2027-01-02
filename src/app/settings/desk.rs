//! The part of a scene's page about screens: a drawing of the desk with a slider under each monitor, and what goes with it.

use super::*;
use scenes::{
    dim::{Dusk, FADES},
    glow::{self, State},
};

const DESK: f32 = HIGH + 58.0;
/// How high the main monitor may be drawn.
const HIGH: f32 = 129.0;
const STAND: Color32 = Color32::from_rgb(0x3A, 0x3E, 0x42);

/// What of this part is open or being typed.
#[derive(Default)]
pub struct Part {
    pub on: bool,
    /// One of the two times, the second one if it's true.
    typing: Option<(bool, String)>,
    /// The times that were last seen, for when their row goes.
    dusk: Option<Dusk>,
    /// Whether forgetting the windows has been asked about.
    sure: bool,
    /// Windows that have just been forgotten or replaced, on their way out.
    leaving: Vec<Place>,
}

impl Part {
    /// For another scene. Which part is shown stays.
    pub fn close(&mut self) {
        (self.typing, self.dusk, self.sure, self.leaving) = (None, None, false, Vec::new());
    }

    /// A time is being typed, or something is being asked.
    pub fn in_use(&self) -> bool {
        self.typing.is_some() || self.sure
    }

    pub fn unsure(&mut self) -> bool {
        std::mem::take(&mut self.sure)
    }

    pub fn stop_typing(&mut self, ctx: &egui::Context) -> bool {
        let Some((until, _)) = self.typing.take() else { return false };
        forget_typing(ctx, field(until));
        true
    }
}

/// Between one window coming and the next.
const NEXT: f32 = 0.03;

fn counted(many: usize) -> String {
    if many == 1 { "1 window".into() } else { format!("{many} windows") }
}

fn turned() -> Id {
    Id::unique("part turned")
}

pub fn arrived(ctx: &egui::Context) -> f32 {
    motion::run(ctx, turned(), motion::SMOOTH).map_or(1.0, |at| motion::ease(at / motion::SMOOTH))
}

fn field(until: bool) -> Id {
    Id::unique(("dusk box", until))
}

/// On Wayland no program is told where the windows of others are, and none can move them.
fn sees_windows() -> bool {
    !cfg!(target_os = "linux") || cfg!(test) || std::env::var_os("WAYLAND_DISPLAY").is_none_or(|name| name.is_empty())
}

fn saved(scene: &str) -> Id {
    Id::unique(("places", scene))
}

/// What can be done about a monitor's brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Can {
    Yes,
    /// It hasn't been asked yet.
    Waits,
    Asleep,
    Never,
    /// Connected, and turned off by a scene.
    Off,
    Away,
}

struct Drawn {
    id: String,
    name: String,
    can: Can,
    now: Option<u8>,
    /// How wide it is for its height.
    shape: f32,
    left: i32,
    main: bool,
}

/// A few words of which one counts, next to each other from `left` on. The highlight grows from the middle.
fn segments(ui: &egui::Ui, left: Pos2, id: &str, words: &[&str], at: Option<usize>, back: Color32) -> Option<usize> {
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let whole = Rect::from_min_size(left - vec2(0.0, 15.0), vec2(segments_wide(ui, words), 30.0));
    painter.rect_filled(whole, round(10.0), back);
    let (mut x, mut picked) = (whole.left() + 2.0, None);
    for (i, word) in words.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x, whole.top() + 2.0), vec2(segment(ui, word), 26.0));
        x = rect.right();
        let answer = press(ui, rect, Id::unique(("segment", id, i)), word);
        let here = motion::turn(ctx, paged(answer.id.with("on")), at == Some(i), motion::QUICK);
        let lit = near(ctx, &answer);
        if here > 0.0 {
            painter.rect_filled(Rect::from_center_size(rect.center(), rect.size() * (0.8 + 0.2 * here)), round(8.0), white(44).gamma_multiply(here));
        }
        focused(painter, rect, 8.0, &answer);
        write_mid(painter, rect.center(), word, bold(12.5), rect.width(), QUIET.lerp_to_gamma(TEXT, here.max(lit)));
        if answer.clicked() && at != Some(i) {
            picked = Some(i);
        }
    }
    picked
}

fn segment(ui: &egui::Ui, word: &str) -> f32 {
    (layout(ui.painter(), word, bold(12.5), f32::INFINITY, TEXT).size().x + 24.0).round()
}

fn segments_wide(ui: &egui::Ui, words: &[&str]) -> f32 {
    words.iter().map(|word| segment(ui, word)).sum::<f32>() + 4.0
}

/// As large as it can be in this box.
fn fit(shape: f32, room: Vec2) -> Vec2 {
    let wide = room.x.min(room.y * shape);
    vec2(wide, wide / shape).round()
}

impl App {
    /// The switch between the two parts of a scene's page.
    pub(super) fn parts(&mut self, ui: &egui::Ui, left: Pos2) {
        let Some(settings) = &mut self.settings else { return };
        let Some(to) = segments(ui, left, "part", &["Sound and apps", "Screens"], Some(usize::from(settings.desk.on)), Color32::from_black_alpha(110)) else { return };
        let ctx = ui.ctx();
        (settings.desk.on, settings.scroll, settings.down) = (to == 1, 0.0, 0);
        settings.desk.stop_typing(ctx);
        settings.desk.unsure();
        if let Some((until, _)) = settings.timing.take() {
            forget_typing(ctx, time_box(until));
        }
        motion::jump(ctx, rolled(), 0.0);
        motion::begin(ctx, turned());
        if settings.recording.take().is_some() {
            self.listen();
        }
        if to == 1 {
            self.look_around();
        }
    }

    /// The monitors to draw, from left to right. One that's away is only drawn if there'd be room for it on a desk of two.
    fn monitors(&self) -> Vec<Drawn> {
        let (here, connected) = self.here.as_ref().map_or((&[][..], 0), |(here, connected)| (&here[..], *connected));
        let mut all: Vec<Drawn> = glow::rows(&self.kept.monitors, here)
            .into_iter()
            .enumerate()
            .filter(|(at, row)| row.state != State::Away || *at < 2)
            .map(|(at, row)| {
                let known = self.kept.monitors.iter().find(|k| k.id == row.id);
                let area = known.and_then(|k| k.area).filter(|a| a.wide() > 0 && a.high() > 0);
                let can = match row.state {
                    _ if self.here.is_none() => Can::Waits,
                    State::Ready(_) => Can::Yes,
                    State::Asleep => Can::Asleep,
                    State::Locked => Can::Never,
                    State::Away if at < connected => Can::Off,
                    State::Away => Can::Away,
                };
                Drawn {
                    can: if matches!(can, Can::Off | Can::Waits) && known.is_some_and(|k| !k.answers) { Can::Never } else { can },
                    now: if let State::Ready(now) = row.state { Some(now) } else { None },
                    shape: area.map_or(16.0 / 9.0, |a| (a.wide() as f32 / a.high() as f32).clamp(0.4, 3.6)),
                    left: area.map_or(i32::MAX, |a| a.left),
                    main: known.is_some_and(|k| k.main),
                    id: row.id,
                    name: row.name,
                }
            })
            .collect();
        if all.is_empty() {
            all.push(Drawn { id: String::new(), name: "Screen".into(), can: if self.here.is_none() { Can::Waits } else { Can::Never }, now: None, shape: 16.0 / 9.0, left: 0, main: true });
        }
        // One that was the main one once and is away now isn't any more.
        let main = all.iter().position(|m| m.main && !matches!(m.can, Can::Away | Can::Off)).or(all.iter().position(|m| m.main)).unwrap_or(0);
        all.iter_mut().enumerate().for_each(|(at, m)| m.main = at == main);
        all.sort_by_key(|m| m.left);
        all
    }

    pub(super) fn desk_part(&mut self, ui: &mut egui::Ui, body: Rect, scene: &Scene) {
        self.long_page(ui, body, &format!("desk {}", scene.id), |app, ui, room| app.desk_inside(ui, room, scene));
    }

    fn desk_inside(&mut self, ui: &egui::Ui, room: Rect, scene: &Scene) -> f32 {
        let all = self.monitors();
        let mut panes = Panes::new(ui, room, room.top() + 14.0);
        panes.whole("", |rows| {
            let rect = rows.room(DESK);
            self.desk(ui, rect, scene, &all);
            let words = ["Both", "Main only", "Leave alone"];
            let at = if !scene.display { 2 } else { usize::from(scene.screens == Screens::Main) };
            if let Some(to) = rows.choose(Mark::Screen, "Screens on", &words, Some(at)) {
                self.change(&scene.id, |s| match to {
                    0 => (s.screens, s.display) = (Screens::Both, true),
                    1 => (s.screens, s.display) = (Screens::Main, true),
                    _ => s.display = false,
                });
            }
        });
        if self.kept.scenes.len() > 1 {
            panes.left("", |rows| self.copy_row(rows, scene));
        }
        if sees_windows() {
            panes.left("Windows", |rows| self.windows_rows(rows, scene));
        }
        panes.right("Dimming", |rows| {
            let can = scene.bright.is_some() || all.iter().any(|m| m.can != Can::Never);
            if rows.switch(Of(Icon::Sun), "Brightness", &mut scene.bright.is_some()) {
                if can {
                    let here = self.here.as_ref().map(|(here, _)| here.clone()).unwrap_or_default();
                    self.change(&scene.id, |s| if s.bright.is_some() { s.bright = None } else { s.light(&here) });
                } else {
                    self.say("These screens can’t be dimmed");
                }
            }
            let at = FADES.iter().position(|f| *f == scene.fade);
            if let Some(to) = rows.choose(Of(Icon::Bars), "Fade in when it starts by itself", &["Off", "5 min", "30 min", "60 min"], at) {
                self.change(&scene.id, |s| s.fade = FADES[to]);
            }
            self.dusk_rows(rows, scene, scene.dusk.is_some() && scene.bright.is_some());
        });
        panes.bottom()
    }

    // ------------------------------------------------------------ the drawing

    fn desk(&mut self, ui: &egui::Ui, rect: Rect, scene: &Scene, all: &[Drawn]) {
        let sizes: Vec<Vec2> = all.iter().map(|m| fit(m.shape, if m.main { vec2(300.0, HIGH) } else { vec2(216.0, if m.shape < 1.0 { HIGH } else { 100.0 }) })).collect();
        // A slider needs some room, however narrow its monitor is.
        const LEAST: f32 = 150.0;
        const APART: f32 = 28.0;
        let across = |by: f32| sizes.iter().map(|s| (s.x * by).max(LEAST * by.min(1.0))).sum::<f32>() + APART * (sizes.len() - 1) as f32;
        let by = ((rect.width() - 12.0) / across(1.0)).min(1.0);
        let mut x = rect.center().x - across(by) / 2.0;
        let floor = rect.top() + 9.0 + HIGH;
        for (monitor, size) in all.iter().zip(sizes) {
            let size = size * by;
            let column = size.x.max(LEAST * by);
            let middle = (x + column / 2.0).round();
            x += column + APART;
            let screen = Rect::from_min_size(pos2((middle - size.x / 2.0).round(), (floor - size.y).round()), size.round());
            self.monitor(ui, screen, scene, monitor);
            self.light_slider(ui, pos2(middle, rect.bottom() - 21.0), column, scene, monitor);
        }
    }

    /// Whether this scene turns this one off.
    fn dark(scene: &Scene, monitor: &Drawn) -> bool {
        scene.display && scene.screens == Screens::Main && !monitor.main
    }

    fn monitor(&mut self, ui: &egui::Ui, screen: Rect, scene: &Scene, monitor: &Drawn) {
        let ctx = ui.ctx().clone();
        let id = Id::unique(("monitor", &monitor.id));
        let gone = matches!(monitor.can, Can::Away);
        let there = motion::follow(&ctx, id.with("there"), if gone { 0.4 } else { 1.0 }, motion::SMOOTH);
        let painter = &faded(ui.painter(), there);
        let foot = screen.center_bottom();
        painter.rect_filled(Rect::from_center_size(foot + vec2(0.0, 4.0), vec2(24.0, 10.0)), 0.0, STAND);
        painter.rect_filled(Rect::from_center_size(foot + vec2(0.0, 10.0), vec2(screen.width() * 0.3, 4.0)), round(2.0), STAND);
        painter.rect_filled(screen, round(9.0), Color32::from_rgb(0x0C, 0x0D, 0x0E));
        let inner = screen.shrink(4.0);
        self.view(painter, inner, 6.0, &self.backdrop(scene), false);

        let put = motion::turn(&ctx, Id::unique(("puts", &scene.id)), scene.puts, motion::QUICK);
        // Behind words they only show where they are.
        let said = matches!(monitor.can, Can::Away | Can::Asleep);
        let strong = if said { 0.35 } else { 0.35 + 0.65 * put };
        let windows = faded(&painter.with_clip_rect(inner.intersect(painter.clip_rect())), strong);
        let apps: Vec<scene::App> = self.kept.scenes.iter().flat_map(|s| s.opens.iter().chain(&s.closes)).cloned().collect();
        let old = motion::run(&ctx, saved(&scene.id).with("old"), motion::SMOOTH).map_or(0.0, |gone| 1.0 - motion::ease(gone / motion::SMOOTH));
        // Those behind come first, each a little after the last.
        let new = motion::run(&ctx, saved(&scene.id).with("new"), motion::SMOOTH + 12.0 * NEXT);
        let leaving: Vec<Place> = if old > 0.0 { self.settings.as_ref().map(|s| s.desk.leaving.clone()).unwrap_or_default() } else { Vec::new() };
        let here = |all: &[Place]| {
            let mut here: Vec<Place> = all.iter().filter(|p| p.desk == monitor.id).take(12).cloned().collect();
            here.reverse();
            here
        };
        let going = here(&leaving).into_iter().map(|p| (p, old));
        let staying = here(&scene.places).into_iter().enumerate().map(|(at, p)| {
            let put = motion::turn(&ctx, Id::unique(("window put", &scene.id, &p.exe)), !scene.out.contains(&p.exe), motion::SMOOTH);
            (p, put * new.map_or(1.0, |gone| motion::ease((gone - at as f32 * NEXT) / motion::SMOOTH)))
        });
        for (place, there) in going.chain(staying).collect::<Vec<_>>() {
            if there <= 0.0 {
                continue;
            }
            let windows = faded(&windows, there);
            let share = |x: f64, y: f64| inner.min + vec2(x as f32 * inner.width(), y as f32 * inner.height());
            let at = if place.big { inner } else { Rect::from_min_max(share(place.left, place.top), share(place.left + place.wide, place.top + place.high)).intersect(inner) };
            if at.width() < 6.0 || at.height() < 6.0 {
                continue;
            }
            let app = scene::App::new(&places::app_name(&place.exe, &apps), &place.exe);
            let tint = self.tint(&app);
            let at = at.shrink(if place.big { 0.0 } else { 1.0 });
            // From its own middle.
            let at = Rect::from_center_size(at.center(), at.size() * (0.5 + 0.5 * there));
            windows.rect_filled(at, round(5.0), look::PANEL.lerp_to_gamma(tint, 0.42));
            windows.rect_stroke(at, round(5.0), Stroke::new(1.0, tint.lerp_to_gamma(Color32::WHITE, 0.35).gamma_multiply(0.7)), egui::StrokeKind::Inside);
            let logo = (at.width().min(at.height()) * 0.42).clamp(10.0, 30.0).round();
            if !said {
                self.logo(&windows, at.center(), logo, &app, 1.0);
            }
        }

        let level = if scene.bright.is_some() && monitor.can != Can::Never { scene.level(&monitor.id).unwrap_or(100) } else { 100 };
        let level = motion::follow(&ctx, paged(id.with("level")), f32::from(level) / 100.0, motion::QUICK);
        let dark = motion::turn(&ctx, paged(id.with("dark")), Self::dark(scene, monitor), motion::SMOOTH);
        let shade = egui::lerp(0.8 * (1.0 - level)..=0.94, dark);
        painter.rect_filled(inner.expand(0.5), round(6.0), Color32::from_black_alpha((255.0 * shade) as u8));
        painter.rect_stroke(screen, round(9.0), Stroke::new(1.0, white(34)), egui::StrokeKind::Inside);
        let words = match monitor.can {
            Can::Away => "Not connected",
            Can::Asleep => "Asleep",
            _ => return,
        };
        let ui = &fade(ui, motion::fresh(&ctx, id.with("words"), words, motion::SMOOTH));
        let long = layout(ui.painter(), words, bold(12.5), 200.0, TEXT).size().x;
        ui.painter().rect_filled(Rect::from_center_size(screen.center(), vec2(long + 24.0, 28.0)), round(14.0), Color32::from_black_alpha(170));
        write_mid(ui.painter(), screen.center(), words, bold(12.5), 200.0, TEXT);
    }

    fn light_slider(&mut self, ui: &egui::Ui, middle: Pos2, wide: f32, scene: &Scene, monitor: &Drawn) {
        if monitor.can == Can::Never {
            write_mid(ui.painter(), middle, "Can’t be dimmed", medium(12.5), wide, QUIET);
            return;
        }
        let can = matches!(monitor.can, Can::Yes | Can::Off) && !Self::dark(scene, monitor);
        let id = Id::unique(("light", &scene.id, &monitor.id));
        let strong = motion::turn(ui.ctx(), id.with("strong"), can && scene.bright.is_some(), motion::QUICK);
        let ui = &fade(ui, 0.35 + 0.65 * strong);
        let (left, right) = (middle.x - wide / 2.0, middle.x + wide / 2.0);
        draw(ui.painter(), pos2(left + 9.0, middle.y), Icon::Sun, 17.0, 1.5, ICON);
        let was = scene.level(&monitor.id).or(monitor.now).unwrap_or(100);
        let mut to = was;
        let bar = Rect::from_min_max(pos2(left + 26.0, middle.y - 11.0), pos2(right - 34.0, middle.y + 11.0));
        let done = slider_in(ui, bar, id, &format!("Brightness of {}", monitor.name), &mut to, AMBER, can);
        write_to(ui.painter(), pos2(right - 2.0, middle.y), &to.to_string(), medium(13.0), 30.0, TEXT);
        if to != was {
            let here = self.here.as_ref().map(|(here, _)| here.clone()).unwrap_or_default();
            if let Some(scene) = self.kept.scenes.iter_mut().find(|s| s.id == scene.id) {
                // The others stay as they are.
                scene.light(&here);
                scene.set_level(&monitor.id, to);
            }
            // The real one only follows if this is the scene that's on.
            if monitor.can == Can::Yes && self.now.active.as_ref() == Some(&scene.id) {
                self.keeper().say(Say::Turn(monitor.id.clone(), to));
            }
        }
        if done {
            self.keep();
        }
    }

    /// The colour that a logo has most of, leaving out black, grey and white.
    fn tint(&mut self, app: &scene::App) -> Color32 {
        if let Some(tint) = self.tints.get(&app.exe) {
            return *tint;
        }
        let plain = app.name.to_lowercase().replace(' ', "");
        let known = logos::find(&app.exe).or_else(|| logos::find(&plain)).and_then(logos::pixels);
        let picture = known.or_else(|| self.icons.get(&app.name).cloned().flatten());
        let Some(picture) = picture else { return own_colour(&app.name) };
        // By hue, as the mean of a logo with many colours is brown.
        let mut hues = [([0.0f32; 3], 0.0f32); 12];
        for dot in picture.pixels().filter(|dot| dot[3] > 200) {
            let [r, g, b] = [0, 1, 2].map(|c| f32::from(dot[c]));
            let (most, least) = (r.max(g).max(b), r.min(g).min(b));
            let apart = most - least;
            if apart < 24.0 {
                continue;
            }
            let hue = if most == r { ((g - b) / apart).rem_euclid(6.0) } else if most == g { (b - r) / apart + 2.0 } else { (r - g) / apart + 4.0 };
            let (sum, many) = &mut hues[(hue * 2.0).round() as usize % 12];
            [r, g, b].into_iter().enumerate().for_each(|(c, part)| sum[c] += part * apart);
            *many += apart;
        }
        let most = |some: std::ops::Range<usize>| hues[some].iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)).expect("there are some");
        let all: f32 = hues.iter().map(|h| h.1).sum();
        // Of a logo with many colours the blue one, if it has it. A large red window looks like something's wrong.
        let (sum, many) = match (most(0..12), most(6..10)) {
            (top, blue) if top.1 < 0.5 * all && blue.1 > 0.08 * all => blue,
            (top, _) => top,
        };
        let flat = all < 1.5 * (picture.width() * picture.height()) as f32;
        let tint = if flat { GREY } else { Color32::from_rgb((sum[0] / many) as u8, (sum[1] / many) as u8, (sum[2] / many) as u8) };
        self.tints.insert(app.exe.clone(), tint);
        tint
    }

    // ------------------------------------------------------------ the rows

    fn windows_rows(&mut self, rows: &mut Rows<'_>, scene: &Scene) {
        let flipped = rows.switch(Of(Icon::Copy), "Arrange windows", &mut scene.puts.clone());
        let place = rows.room(40.0);
        let place = place.with_max_y(place.top() + 32.0);
        let ui = rows.ui();
        let pressed = button_done(ui, place, Id::unique("save windows"), "Save how they are now", None, Kind::Quiet, true, ticked(ui.ctx(), Id::unique("save windows")));
        if pressed || flipped && !scene.puts && scene.places.is_empty() {
            let (id, apps) = (scene.id.clone(), scene.opens.clone());
            self.ask(move |pc, tell| {
                let (places, left_out) = places::save(pc, &apps);
                tell(Found::Places(id, places, left_out));
            });
        } else if flipped {
            self.change(&scene.id, |s| s.puts ^= true);
        }
        rows.now_and_then(&format!("saves {}", scene.id), !scene.places.is_empty(), |rows| self.apps_rows(rows, scene));
    }

    /// The windows as they are now. Whoever saves them wants them put back.
    pub(in crate::app) fn placed(&mut self, id: &str, places: Vec<Place>, left_out: &[String]) {
        let mut words = left_out.to_vec();
        match places.len() {
            0 => words.insert(0, "No windows to save".into()),
            _ => {
                self.windows_go(id);
                motion::begin(&self.ctx, Id::unique("save windows").with("ticked"));
                self.change(id, |s| (s.places, s.puts) = (places, true));
                self.cue(Cue::Saved);
                if words.is_empty() {
                    let many = self.kept.scene(id).map_or(0, |s| s.windows().len());
                    words.push(format!("{} saved", counted(many)));
                }
            }
        }
        self.say(words.join(". "));
        if let Some(toast) = self.toast.as_mut().filter(|_| left_out.is_empty() && self.kept.scene(id).is_some_and(|s| !s.places.is_empty())) {
            toast.good = true;
        }
    }

    /// Lets the windows that are drawn now go, and whatever comes in their place grow.
    fn windows_go(&mut self, id: &str) {
        let was = self.kept.scene(id).map(Scene::windows).unwrap_or_default();
        if let Some(settings) = &mut self.settings {
            (settings.desk.leaving, settings.desk.sure) = (was, false);
        }
        motion::begin(&self.ctx, saved(id).with("old"));
        motion::begin(&self.ctx, saved(id).with("new"));
    }

    /// The screens of a scene as they were.
    pub(in crate::app) fn put_back(&mut self, was: Scene) {
        self.windows_go(&was.id);
        let id = was.id.clone();
        self.change(&id, |s| s.screens_as(&was));
    }

    /// The apps with saved windows. One that's pressed stays where it is on a switch, or doesn't any more.
    fn apps_rows(&mut self, rows: &mut Rows<'_>, scene: &Scene) {
        let sure = self.settings.as_ref().is_some_and(|s| s.desk.sure);
        if sure {
            rows.bare(Of(Icon::Bin), &format!("Forget {}?", counted(scene.places.len())));
            let Some(yes) = self.pair(rows, [("Forget", Kind::Danger), ("Keep", Kind::Quiet)]) else { return };
            if yes {
                self.windows_go(&scene.id);
                let was = Undo::One(Box::new(scene.clone()));
                self.change(&scene.id, Scene::forget_windows);
                self.toast = Some(Toast::good("Windows forgotten").with(was));
            }
            if let Some(settings) = &mut self.settings {
                settings.desk.sure = false;
            }
            return;
        }
        let rect = rows.bare(Of(Icon::Windows), "Apps it arranges");
        let below = rows.room(38.0);
        let (ui, ctx) = (rows.ui(), rows.ui().ctx().clone());
        if icon_button(ui, pos2(rect.right() - 26.0, rect.center().y), 30.0, Icon::Bin, "Forget windows").clicked()
            && let Some(settings) = &mut self.settings
        {
            settings.desk.sure = true;
            settings.down = DOWN;
        }
        let mut exes: Vec<&String> = Vec::new();
        for place in &scene.places {
            if !exes.contains(&&place.exe) {
                exes.push(&place.exe);
            }
        }
        exes.truncate(24);
        let known: Vec<scene::App> = self.kept.scenes.iter().flat_map(|s| s.opens.iter().chain(&s.closes)).cloned().collect();
        let step = ((below.width() - UNDER) / exes.len() as f32).min(38.0);
        let mut left = below.left() + UNDER;
        let puts = motion::turn(&ctx, Id::unique(("puts", &scene.id)), scene.puts, motion::QUICK);
        let ui = &fade(ui, 0.45 + 0.55 * puts);
        for exe in exes {
            let app = scene::App::new(&places::app_name(exe, &known), exe);
            let size = 30.0f32.min(step - 2.0);
            let tile = Rect::from_center_size(pos2(left + step / 2.0 - 3.0, below.top() + 16.0), Vec2::splat(size));
            left += step;
            let answer = press(ui, tile, Id::unique(("app put", exe)), &format!("Put {} back", app.name));
            let on = motion::turn(&ctx, paged(answer.id.with("on")), !scene.out.contains(exe), motion::QUICK);
            let painter = ui.painter();
            painter.rect_filled(tile, round(9.0), white((10.0 + 12.0 * near(&ctx, &answer)) as u8));
            if on > 0.0 {
                painter.rect_stroke(Rect::from_center_size(tile.center(), tile.size() * (0.8 + 0.2 * on)), round(9.0), Stroke::new(2.0, BLUE.gamma_multiply(on)), egui::StrokeKind::Inside);
            }
            focused(painter, tile.expand(3.0), 11.0, &answer);
            self.logo(painter, tile.center(), (size * 0.6 - 1.2 * pushed(&ctx, &answer)).round(), &app, 0.35 + 0.65 * on);
            if answer.clicked() {
                self.change(&scene.id, |s| if s.out.contains(exe) { s.out.retain(|e| e != exe) } else { s.out.push(exe.clone()) });
            }
        }
    }

    /// The other scenes. Pressing one takes over how it has its screens.
    fn copy_row(&mut self, rows: &mut Rows<'_>, scene: &Scene) {
        let rect = rows.bare(Of(Icon::Down), "Copy from");
        let ui = rows.ui();
        let others: Vec<Scene> = self.kept.scenes.iter().filter(|s| s.id != scene.id).cloned().collect();
        let step = (178.0 / others.len() as f32).min(48.0);
        let apart = (step / 6.0).min(8.0);
        let mut left = rect.right() - 13.0 - step * others.len() as f32 + apart;
        for other in &others {
            let tile = Rect::from_min_size(pos2(left, rect.center().y - 14.0), vec2(step - apart, 28.0));
            left += step;
            let answer = press(ui, tile, Id::unique(("copy from", &other.id)), &format!("Copy from {}", other.name));
            let done = ticked(ui.ctx(), answer.id);
            let painter = ui.painter();
            self.view(painter, tile, 7.0, &self.backdrop(other), false);
            glow(painter, tile, 7.0, 40, near(ui.ctx(), &answer));
            if done > 0.0 {
                painter.rect_filled(tile, round(7.0), Color32::from_black_alpha((120.0 * done) as u8));
                draw(painter, tile.center(), Icon::Tick, 15.0 * done, 2.2, Color32::WHITE);
            }
            focused(painter, tile.expand(3.0), 10.0, &answer);
            if answer.clicked() {
                self.windows_go(&scene.id);
                motion::begin(ui.ctx(), answer.id.with("ticked"));
                let was = Undo::One(Box::new(scene.clone()));
                self.change(&scene.id, |s| s.take_screens(other));
                self.toast = Some(Toast::good(format!("Screens copied from {}", other.name)).with(was));
            }
        }
    }

    fn dusk_rows(&mut self, rows: &mut Rows<'_>, scene: &Scene, dims: bool) {
        if rows.switch(Of(Icon::Clock), "Dim at a set time", &mut dims.clone()) {
            let here = self.here.as_ref().map(|(here, _)| here.clone()).unwrap_or_default();
            self.change(&scene.id, |s| {
                if dims {
                    s.dusk = None;
                } else {
                    // It's this scene's brightness that comes, so it has to have one.
                    s.light(&here);
                    s.dusk.get_or_insert_default();
                }
            });
            if let Some(settings) = &mut self.settings {
                settings.desk.stop_typing(rows.ui().ctx());
                settings.down = if dims { 0 } else { DOWN };
            }
        }
        let Some(settings) = &mut self.settings else { return };
        if dims {
            settings.desk.dusk = scene.dusk.clone();
        }
        // On its way out it still shows the times that were there.
        let Some(dusk) = settings.desk.dusk.clone() else { return };
        rows.now_and_then(&format!("dusk {}", scene.id), dims, |rows| self.dusk_times(rows, scene, &dusk));
    }

    fn dusk_times(&mut self, rows: &mut Rows<'_>, scene: &Scene, dusk: &Dusk) {
        let rect = rows.room(36.0);
        let inner = &mut part(rows.ui(), rect.expand(3.0));
        let y = rect.center().y;
        let from = Rect::from_min_size(pos2(rect.left() + UNDER, y - 15.0), vec2(74.0, 30.0));
        let until = from.translate(vec2(74.0 + 34.0, 0.0));
        write_mid(inner.painter(), pos2((from.right() + until.left()) / 2.0, y), "to", medium(13.5), 30.0, QUIET);
        let new_from = self.dusk_field(inner, from, false, dusk.from);
        let new_until = self.dusk_field(inner, until, true, dusk.until);
        if new_from.is_some() || new_until.is_some() {
            let (from, until) = (new_from.unwrap_or(dusk.from), new_until.unwrap_or(dusk.until));
            if from == until {
                self.say("Those are the same");
            } else {
                self.change(&scene.id, |s| if let Some(dusk) = &mut s.dusk { (dusk.from, dusk.until) = (from, until) });
            }
        }
        let others: Vec<Scene> = self.kept.scenes.iter().filter(|s| s.id != scene.id).cloned().collect();
        if others.is_empty() {
            return;
        }
        let rect = rows.room(40.0);
        let (inner, y) = (rows.ui(), rect.center().y - 1.0);
        write(inner.painter(), pos2(rect.left() + UNDER, y), "Not during", medium(13.5), 80.0, QUIET);
        let step = (165.0 / others.len() as f32).min(48.0);
        let apart = (step / 6.0).min(8.0);
        let mut left = rect.right() - 1.0 - step * others.len() as f32 + apart;
        for other in &others {
            let tile = Rect::from_min_size(pos2(left, y - 14.0), vec2(step - apart, 28.0));
            left += step;
            let answer = press(inner, tile, Id::unique(("not during", &other.id)), &format!("Not during {}", other.name));
            let out = dusk.except.contains(&other.id);
            let on = motion::turn(inner.ctx(), paged(answer.id.with("on")), out, motion::QUICK);
            let painter = inner.painter();
            self.view(painter, tile, 7.0, &self.backdrop(other), false);
            glow(painter, tile, 7.0, 40, near(inner.ctx(), &answer));
            if on > 0.0 {
                painter.rect_filled(tile, round(7.0), Color32::from_black_alpha((120.0 * on) as u8));
                painter.rect_stroke(tile.expand(2.0), round(9.0), Stroke::new(2.0, BLUE.gamma_multiply(on)), egui::StrokeKind::Inside);
                draw(painter, tile.center(), Icon::Tick, 15.0 * on, 2.2, Color32::WHITE);
            }
            focused(painter, tile.expand(3.0), 10.0, &answer);
            if answer.clicked() {
                let id = other.id.clone();
                self.change(&scene.id, |s| if let Some(dusk) = &mut s.dusk { if out { dusk.except.retain(|e| *e != id) } else { dusk.except.push(id) } });
            }
        }
    }

    /// One of the two times. Gives back a new one once it's been typed.
    fn dusk_field(&mut self, ui: &mut egui::Ui, rect: Rect, until: bool, minute: u16) -> Option<u16> {
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(rect, round(9.0), white(16));
        let desk = &mut self.settings.as_mut()?.desk;
        let mine = desk.typing.as_ref().filter(|(which, _)| *which == until).map(|(_, text)| text.clone());
        let mut text = mine.clone().unwrap_or_else(|| scene::At::words(minute));
        let answer = typing(ui, rect.shrink2(vec2(12.0, 0.0)), field(until), &mut text, "22:00", medium(14.5), 8);
        if answer.has_focus() || answer.changed() {
            // From one straight to the other, the first one still counts.
            let other = desk.typing.take_if(|(which, _)| *which != until);
            desk.typing = Some((until, text));
            focused(ui.painter(), rect.expand(2.0), 11.0, &answer);
            if let Some((which, text)) = other {
                forget_typing(&ctx, field(which));
                self.dusk_typed(which, &text);
            }
        } else if mine.is_some() && !ctx.input(|i| i.key_pressed(Key::Escape)) {
            desk.typing = None;
            forget_typing(&ctx, field(until));
            return scene::At::read(&text).filter(|to| *to != minute);
        }
        None
    }

    /// One that's still being typed when its page goes.
    pub(super) fn keep_dusk(&mut self) {
        let Some((until, text)) = self.settings.as_mut().and_then(|s| s.desk.typing.take()) else { return };
        forget_typing(&self.ctx, field(until));
        self.dusk_typed(until, &text);
    }

    fn dusk_typed(&mut self, until: bool, text: &str) {
        let Some(Section::Scene(id)) = self.settings.as_ref().map(|s| s.section.clone()) else { return };
        let Some(minute) = scene::At::read(text) else { return };
        self.change(&id, |s| {
            if let Some(dusk) = &mut s.dusk {
                let to = if until { (dusk.from, minute) } else { (minute, dusk.until) };
                if to.0 != to.1 {
                    (dusk.from, dusk.until) = to;
                }
            }
        });
    }
}
