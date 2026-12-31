//! The settings: an ordinary window with a sidebar. A scene has its picture across the top and what it does on cards below.

use super::*;
use scenes::system::{Ask, Kind as Plays};

mod desk;
pub(super) mod picture;

const SIDE: f32 = 184.0;
const EDGE: f32 = 24.0;
const GAP: f32 = 12.0;
const BANNER: f32 = 112.0;
const BAR: Color32 = Color32::from_rgb(0x1B, 0x1D, 0x1F);
const LOW: f32 = 142.0;
const LINE: f32 = 46.0;
/// From one line of the sidebar to the next.
const STEP: f32 = 40.0;
/// Room for one app on a card, and for one on the page where they're picked.
const CELL: Vec2 = vec2(56.0, 64.0);
const PICK: Vec2 = vec2(0.0, 88.0);
const ACROSS: usize = 7;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Scene(String),
    General,
    About,
}

/// Everything drawn since `first` is this much lower.
fn rise(ui: &egui::Ui, first: egui::layers::ShapeIdx, by: f32) {
    let last = ui.painter().add(egui::Shape::Noop);
    let by = egui::emath::TSTransform::from_translation(vec2(0.0, motion::near(ui.ctx(), by)));
    ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).transform_range(first, last, by));
}

/// On a picture, so on a dark circle.
fn round_button(ui: &egui::Ui, middle: Pos2, icon: Icon, says: &str) -> bool {
    ui.painter().circle_filled(middle, 14.0, Color32::from_black_alpha(95));
    icon_button(ui, middle, 30.0, icon, says).clicked()
}

/// The scenes in a file, if it's one of ours. A scene file is a few pages at most, and the pictures that come along.
fn load(path: &std::path::Path) -> Result<(Vec<Scene>, Vec<Own>), String> {
    let long = std::fs::metadata(path).map_err(|why| why.to_string())?.len();
    if long > 60_000_000 {
        return Err("That isn’t a Scenes file".into());
    }
    let bytes = std::fs::read(path).map_err(|why| why.to_string())?;
    Ok((Kept::import(&bytes).map_err(str::to_owned)?, Kept::import_pictures(&bytes)))
}

/// What an output looks like, on a coloured tile.
fn output_mark(painter: &Painter, middle: Pos2, kind: Plays) {
    if kind == Plays::Mic {
        return badge(painter, middle, Icon::Mic, RED, 26.0);
    }
    let (colour, lines) = match kind {
        Plays::Gaming | Plays::Chat | Plays::Headset => (VIOLET, scenes::drawing::headset()),
        Plays::Monitor => (BLUE, scenes::drawing::screen(16.0)),
        Plays::Other | Plays::Mic => (ORANGE, scenes::drawing::speaker()),
    };
    painter.rect_filled(Rect::from_center_size(middle, Vec2::splat(26.0)), round(7.0), colour);
    sketch(painter, middle, &lines, 16.0, 1.6, Color32::WHITE);
}

/// Which list of apps is being picked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    Opens,
    Closes,
    /// The one it comes along with.
    Starts,
}

/// What an output or a microphone is chosen for.
#[derive(Clone, Debug, PartialEq)]
enum Choice {
    Output(Speaker),
    /// The microphone of this scene.
    Mic(String),
}

/// A round mark for what stays how it is.
fn leave_mark(painter: &Painter, middle: Pos2, size: f32, width: f32, ink: Color32) {
    paint::circle(painter, middle, size * 0.42, width, ink);
    paint::line(painter, &[middle - vec2(size * 0.18, 0.0), middle + vec2(size * 0.18, 0.0)], false, width, ink);
}

/// A name while it's typed.
struct Naming {
    id: String,
    text: String,
    fresh: bool,
}

pub struct Settings {
    pub section: Section,
    scroll: f32,
    /// Where the page was when a list was opened from it.
    left_at: f32,
    advanced: bool,
    /// Still on its way down to what the switch above brought.
    down: bool,
    /// Whether taking the scene away has been asked about.
    sure: bool,
    picking: Option<Pick>,
    /// The page for what the scene looks like, whether its picture is being moved or has been, and how many are on their way.
    dressing: bool,
    held: Option<picture::Held>,
    unkept: bool,
    coming: usize,
    choosing: Option<Choice>,
    /// Waiting for a scene's keys, with what was wrong with the last ones.
    recording: Option<String>,
    /// The time while it's typed, and whether that's the end.
    timing: Option<(bool, String)>,
    search: String,
    naming: Option<Naming>,
    ghost: Option<Ghost>,
    /// The picture that's under this page while it comes in: the one that was there, or its own if there was none.
    before: Option<Backdrop>,
    /// The time that was last seen, for when its row goes.
    clock: Option<scene::At>,
    /// The part about screens.
    desk: desk::Part,
}

pub fn turned() -> Id {
    Id::unique("page turned")
}

/// How far a page has come in, from 0 to 1.
fn arrived(ctx: &egui::Context) -> f32 {
    motion::run(ctx, turned(), motion::SMOOTH).map_or(1.0, |at| motion::ease(at / motion::SMOOTH))
}

pub fn side_id(scene: &str) -> Id {
    Id::unique(("section", scene))
}

/// Each scene has its own, or an app would come gliding over from where it was on the last page.
fn app_id(card: &str, scene: &Scene, app: &scene::App) -> Id {
    Id::unique((card, "app", &scene.id, &app.name))
}

/// Fades in and grows from when `begin` was called for this.
fn new_here(ctx: &egui::Context, id: Id) -> f32 {
    motion::run(ctx, id.with("new"), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH))
}

fn faded(painter: &Painter, there: f32) -> Painter {
    let mut painter = painter.clone();
    painter.multiply_opacity(there);
    painter
}

/// Something that has just been taken away, on its way out.
#[derive(Clone)]
enum Ghost {
    /// On the card with this title, this far from its corner.
    App(&'static str, scene::App, Vec2),
    Scene(Backdrop, String, f32),
}

fn ghosts() -> Id {
    Id::unique("ghost")
}

fn rolled() -> Id {
    Id::unique("page scroll")
}

fn name_box() -> Id {
    Id::unique("name box")
}

fn time_box(until: bool) -> Id {
    Id::unique(("time box", until))
}

fn search_box() -> Id {
    Id::unique("search box")
}

impl Settings {
    pub fn at(section: Section) -> Self {
        next_page();
        Self { section, scroll: 0.0, left_at: 0.0, advanced: false, down: false, sure: false, picking: None, dressing: false, held: None, unkept: false, coming: 0, choosing: None, recording: None, timing: None, search: String::new(), naming: None, ghost: None, before: None, clock: None, desk: Default::default() }
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Something's being typed or chosen that isn't kept yet.
    pub fn in_use(&self) -> bool {
        let typing = self.timing.is_some() || self.naming.is_some() || self.desk.in_use();
        typing || self.recording() || self.picking.is_some() || self.choosing.is_some() || self.sure || self.held.is_some() || self.coming > 0
    }

    /// There's a list or the page for its picture where the scene's page would be.
    fn covered(&self) -> bool {
        self.picking.is_some() || self.choosing.is_some() || self.dressing
    }

    /// Starts a page from its top.
    fn turn(&mut self, ctx: &egui::Context) {
        next_page();
        (self.scroll, self.sure) = (0.0, false);
        self.search.clear();
        forget_typing(ctx, search_box());
        motion::jump(ctx, rolled(), 0.0);
        motion::begin(ctx, turned());
    }
}

impl App {
    pub(super) fn draw_settings(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| self.settings_window(ui));
    }

    fn settings_window(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let all = Rect::from_min_size(Pos2::ZERO, SETTINGS);
        ui.painter().rect_filled(all, 0.0, look::PANEL);
        if ui.interact(all, Id::unique("window"), Sense::drag()).drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        self.sidebar(ui, all.with_max_x(SIDE));
        let Some((section, picking, choosing, dressing)) = self.settings.as_ref().map(|s| (s.section.clone(), s.picking, s.choosing.clone(), s.dressing)) else { return };
        let room = Rect::from_min_max(pos2(SIDE, 0.0), all.max);
        let gone = arrived(&ctx);
        // From one picture to the next without going dark in between.
        if gone < 1.0 && picking.is_none() && choosing.is_none() && !dressing && matches!(section, Section::Scene(_)) && let Some(look) = self.settings.as_ref().and_then(|s| s.before.clone()) {
            self.view(ui.painter(), room.with_max_y(BANNER), 0.0, &look, true);
        }
        let first = ui.painter().add(egui::Shape::Noop);
        let mut page = part(ui, room);
        page.multiply_opacity(gone);
        let mut banner = false;
        match section {
            _ if choosing.is_some() => self.choose(&page, room, choosing.expect("it's there")),
            Section::Scene(id) => match (self.kept.scene(&id).cloned(), picking) {
                (Some(scene), Some(what)) => self.pick(&mut page, room, &scene, what),
                (Some(scene), None) if dressing => self.dress_page(&mut page, room, &scene),
                (Some(scene), None) => {
                    banner = true;
                    self.scene_page(&mut page, room, &scene);
                }
                (None, _) => {
                    let first = self.kept.scenes[0].id.clone();
                    if let Some(settings) = &mut self.settings {
                        settings.section = Section::Scene(first);
                    }
                    ctx.request_repaint();
                }
            },
            Section::General => self.general(&page, room),
            Section::About => self.about(&page, room),
        }
        if gone < 1.0 && !banner {
            rise(ui, first, 8.0 * (1.0 - gone));
        }
        self.take_dropped(ui, room);
        let close = pos2(all.right() - 28.0, 28.0);
        let dark = motion::turn(&ctx, Id::unique("dark cross"), banner, motion::SMOOTH);
        ui.painter().circle_filled(close, 14.0, Color32::from_black_alpha((95.0 * dark) as u8));
        if icon_button(ui, close, 30.0, Icon::Cross, "Close").clicked() || ctx.input(|i| i.key_pressed(Key::Escape)) && !self.step_back() {
            self.close();
        }
        self.draw_toast(ui, room, true);
    }

    /// Escape closes what's open on a page first. False if there was nothing.
    fn step_back(&mut self) -> bool {
        let ctx = self.ctx.clone();
        if self.question.take().is_some() {
            return true;
        }
        let own = self.settings.as_ref().and_then(|s| self.look_of(&s.section));
        let Some(settings) = &mut self.settings else { return false };
        if settings.recording.take().is_some() {
            self.listen();
            return true;
        }
        if let Some((until, _)) = settings.timing.take() {
            forget_typing(&ctx, time_box(until));
            return true;
        }
        if settings.desk.stop_typing(&ctx) {
            return true;
        }
        if settings.naming.take().is_some() {
            forget_typing(&ctx, name_box());
            return true;
        }
        // What belongs to the app it starts with is below all the rest.
        let starts = settings.picking == Some(Pick::Starts);
        if settings.picking.take().is_some() || settings.choosing.take().is_some() || std::mem::take(&mut settings.dressing) {
            settings.turn(&ctx);
            // The lists have no picture, so the last one is that of a scene from before.
            settings.before = own;
            // Back to where it was, and not to the top.
            settings.scroll = settings.left_at;
            settings.down = starts;
            motion::jump(&ctx, rolled(), settings.left_at);
            return true;
        }
        std::mem::take(&mut settings.sure) || settings.desk.unsure()
    }

    fn look_of(&self, section: &Section) -> Option<Backdrop> {
        if let Section::Scene(id) = section { self.kept.scene(id).map(|s| self.backdrop(s)) } else { None }
    }

    fn go_to(&mut self, section: Section) {
        self.keep_typed();
        self.question = None;
        if self.settings.as_mut().is_some_and(|s| s.recording.take().is_some()) {
            self.listen();
        }
        let ctx = self.ctx.clone();
        // One that has just been removed isn't there to ask any more, but it's on its way out.
        let before = self.settings.as_ref().and_then(|s| if s.covered() { self.look_of(&section) } else { self.look_of(&s.section) }.or(if let Some(Ghost::Scene(look, ..)) = &s.ghost { Some(look.clone()) } else { None }));
        if let Some(settings) = &mut self.settings {
            settings.before = before;
            (settings.section, settings.advanced, settings.picking, settings.choosing, settings.dressing) = (section, false, None, None, false);
            settings.desk.close();
            settings.turn(&ctx);
        }
    }

    /// One more scene, with its name ready to be typed.
    pub(super) fn new_scene(&mut self) {
        let id = self.kept.add();
        motion::begin(&self.ctx, side_id(&id).with("new"));
        self.keep();
        self.go_to(Section::Scene(id.clone()));
        self.start_naming(&id);
    }

    fn sidebar(&mut self, ui: &egui::Ui, side: Rect) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter();
        painter.rect_filled(side, 0.0, BAR);
        painter.vline(side.right() - 0.5, side.y_range(), Stroke::new(1.0, white(14)));
        write(painter, pos2(20.0, 28.0), NAME, bold(16.0), 120.0, TEXT);
        let place = |top: f32| Rect::from_min_size(pos2(10.0, top), vec2(SIDE - 21.0, 36.0));
        let row = |painter: &Painter, rect: Rect, id: Id, words: &str, on: bool, ink: Color32| {
            let answer = ui.interact(rect, id, Sense::click_and_drag());
            answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
            let here = motion::turn(&ctx, id.with("on"), on, motion::QUICK);
            let lit = near(&ctx, &answer);
            glow(painter, rect, 9.0, 26, here.max(0.45 * lit));
            focused(painter, rect, 9.0, &answer);
            write(painter, rect.left_center() + vec2(48.0, 0.0), words, medium(14.0), 92.0, ink.lerp_to_gamma(TEXT, lit));
            answer
        };
        let now = self.settings.as_ref().map(|s| s.section.clone());
        // About keeps its place at the bottom, and everything else has to fit above it.
        let scenes = self.kept.scenes.clone();
        let area = Rect::from_min_max(pos2(0.0, 52.0), pos2(SIDE - 1.0, 526.0));
        let all = (scenes.len() + 2) as f32 * STEP + 13.0;
        let mut scroll = ctx.data(|d| d.get_temp::<f32>(Id::unique("side"))).unwrap_or(0.0);
        let down = roll(ui, Id::unique("side at"), &mut scroll, area, all, STEP);
        ctx.data_mut(|d| d.insert_temp(Id::unique("side"), scroll));
        let mut y = area.top() - down;
        let there = |rect: Rect| rect.top() >= area.top() - 1.0 && rect.bottom() <= area.bottom() + 1.0;
        // The one that's dragged is drawn last, on top of the others.
        let id_of = |scene: &Scene| side_id(&scene.id);
        if let Some(Ghost::Scene(look, name, top)) = self.settings.as_ref().and_then(|s| s.ghost.clone()) {
            match motion::run(&ctx, ghosts(), motion::QUICK) {
                Some(gone) => {
                    let painter = &faded(painter, 1.0 - motion::ease(gone / motion::QUICK));
                    let rect = place(y + top);
                    self.view(painter, Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(30.0, 22.0)), 6.0, &look, false);
                    write(painter, rect.left_center() + vec2(48.0, 0.0), &name, medium(14.0), 92.0, TEXT);
                }
                None => self.settings.as_mut().expect("it was there").ghost = None,
            }
        }
        let mut order: Vec<usize> = (0..scenes.len()).collect();
        order.sort_by_key(|at| ctx.is_being_dragged(id_of(&scenes[*at])));
        let mut moved = None;
        for at in order {
            let (scene, id) = (&scenes[at], id_of(&scenes[at]));
            let dragged = ctx.is_being_dragged(id);
            let mut rect = place(y + motion::follow(&ctx, id.with("y"), at as f32 * STEP, motion::QUICK));
            if let Some(pointer) = ctx.pointer_interact_pos().filter(|_| dragged) {
                rect = place((pointer.y - 18.0).clamp(area.top(), area.bottom() - 36.0));
                motion::jump(&ctx, id.with("y"), rect.top() - y);
                let to = (((rect.center().y - y) / STEP).floor().max(0.0) as usize).min(scenes.len() - 1);
                moved = moved.or((to != at).then_some((at, to)));
                painter.rect_filled(rect, 9.0, RAISED);
            }
            if !there(rect) {
                continue;
            }
            let section = Section::Scene(scene.id.clone());
            let painter = &faded(painter, new_here(&ctx, id));
            let answer = row(painter, rect, id, &scene.name, now.as_ref() == Some(&section), TEXT);
            if answer.clicked() {
                self.go_to(section);
            }
            if answer.drag_stopped() {
                self.keep();
            }
            self.view(painter, Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(30.0, 22.0)), 6.0, &self.backdrop(scene), false);
            let on = motion::turn(&ctx, id.with("dot"), self.now.active.as_ref() == Some(&scene.id), motion::SMOOTH);
            painter.circle_filled(rect.right_center() - vec2(14.0, 0.0), 4.0 * on, GREEN);
        }
        if let Some((from, to)) = moved {
            let scene = self.kept.scenes.remove(from);
            self.kept.scenes.insert(to, scene);
        }
        y += motion::follow(&ctx, Id::unique("side end"), scenes.len() as f32 * STEP, motion::QUICK);
        let rect = place(y);
        y += STEP;
        if there(rect) {
            let clicked = row(painter, rect, Id::unique("new scene"), "New scene", false, QUIET).clicked();
            let tile = Rect::from_center_size(rect.left_center() + vec2(24.0, 0.0), vec2(30.0, 22.0));
            dashed(painter, tile, 6.0, white(90));
            draw(painter, tile.center(), Icon::Plus, 12.0, 1.8, QUIET);
            if clicked {
                self.new_scene();
            }
        }
        painter.hline(20.0..=SIDE - 21.0, (y + 4.0).round() + 0.5, Stroke::new(1.0, white(14)));
        y += 13.0;
        for (section, top, icon, colour, words) in [(Section::General, y, Icon::Sliders, GREY, "General"), (Section::About, 534.0, Icon::Info, GREY, "About")] {
            let rect = place(top);
            if section == Section::General && !there(rect) {
                continue;
            }
            if row(painter, rect, Id::unique(("page", words)), words, now.as_ref() == Some(&section), TEXT).clicked() {
                self.go_to(section.clone());
            }
            badge(painter, rect.left_center() + vec2(24.0, 0.0), icon, colour, 22.0);
            if section == Section::About {
                notice::spot(painter, rect.right_center() - vec2(17.0, 0.0), motion::turn(&ctx, Id::unique("spot"), self.updates.dot(), motion::QUICK));
            }
        }
    }

    // ------------------------------------------------------------ a scene

    /// Changes a scene and keeps it.
    fn change(&mut self, id: &str, how: impl FnOnce(&mut Scene)) {
        if let Some(scene) = self.kept.scenes.iter_mut().find(|scene| scene.id == id) {
            how(scene);
            self.keep();
        }
    }

    fn scene_page(&mut self, ui: &mut egui::Ui, room: Rect, scene: &Scene) {
        let ctx = ui.ctx().clone();
        let body = room.with_min_y(BANNER);
        let first = ui.painter().add(egui::Shape::Noop);
        let there = arrived(&ctx).min(desk::arrived(&ctx));
        let inner = &mut part(ui, body);
        inner.multiply_opacity(desk::arrived(&ctx));
        if self.settings.as_ref().is_some_and(|s| s.desk.on) {
            self.desk_part(inner, body, scene);
        } else {
            self.sound_part(inner, body, scene);
        }
        if there < 1.0 {
            rise(ui, first, 8.0 * (1.0 - there));
        }
        self.banner(ui, room.with_max_y(BANNER), scene);
    }

    fn sound_part(&mut self, ui: &mut egui::Ui, body: Rect, scene: &Scene) {
        let ctx = ui.ctx().clone();
        let wide = (body.width() - 2.0 * EDGE - GAP) / 2.0;
        let card_high = |apps: usize| 52.0 + (apps + 1).div_ceil(5) as f32 * CELL.y;
        // Next to each other, so as high as each other.
        let high = card_high(scene.opens.len().max(scene.closes.len()));
        let high = motion::follow(&ctx, Id::unique(("card high", &scene.id)), high, motion::SMOOTH);
        let cards = LOW + GAP + high;
        let Some(settings) = &mut self.settings else { return };
        let open = motion::turn(&ctx, paged(Id::unique("advanced")), settings.advanced, motion::SMOOTH);
        let clock = motion::turn(&ctx, Id::unique(("clock there", &scene.id)), scene.at.is_some(), motion::SMOOTH);
        let leave = motion::turn(&ctx, Id::unique(("leave there", &scene.id)), scene.starts.is_some(), motion::SMOOTH);
        let rows = 4.0 + clock + leave;
        let more = LINE * (1.0 + rows * open);
        let all = 14.0 + cards + GAP + more + 14.0;
        if settings.down {
            settings.scroll = f32::MAX;
            settings.down = open < 1.0 || scene.at.is_some() && clock < 1.0 || scene.starts.is_some() && leave < 1.0;
        }
        let down = roll(ui, rolled(), &mut settings.scroll, body, all, 48.0);
        let advanced = settings.advanced;

        let top = body.top() + 14.0 - down;
        let left = body.left() + EDGE;
        let full = body.width() - 2.0 * EDGE;
        self.sound_card(ui, Rect::from_min_size(pos2(left, top), vec2(full, LOW)), scene);
        self.apps_card(ui, Rect::from_min_size(pos2(left, top + LOW + GAP), vec2(wide, high)), scene, Pick::Opens);
        self.apps_card(ui, Rect::from_min_size(pos2(left + wide + GAP, top + LOW + GAP), vec2(wide, high)), scene, Pick::Closes);

        let card_rect = Rect::from_min_size(pos2(left, top + cards + GAP), vec2(full, more));
        card(ui.painter(), card_rect);
        let row = |at: f32| Rect::from_min_size(card_rect.min + vec2(0.0, at * LINE), vec2(card_rect.width(), LINE));
        if line(ui, row(0.0), Icon::Sliders, GREY, "Advanced options", End::Switch(advanced), false).clicked()
            && let Some(settings) = &mut self.settings
        {
            settings.advanced ^= true;
            settings.down = settings.advanced;
        }
        if open > 0.0 {
            let inner = &mut part(ui, card_rect);
            inner.multiply_opacity(open);
            self.scene_rows(inner, &row, scene, clock, leave);
        }
        scroll_bar(ui.painter(), body, all, down);
    }

    fn banner(&mut self, ui: &mut egui::Ui, rect: Rect, scene: &Scene) {
        let running_here = self.run.as_ref().is_some_and(|run| run.id.as_ref() == Some(&scene.id));
        let alive = self.open && ui.input(|i| i.focused) && (ui.rect_contains_pointer(rect) && lately(ui.ctx()) || running_here);
        self.living(ui.painter(), rect, rect.size(), 0.0, &self.backdrop(scene), Id::unique(("banner", &scene.id)), alive);
        self.parts(ui, pos2(rect.left() + EDGE, rect.bottom() - 28.0));
        let (middle, high) = (rect.bottom() - 28.0, rect.top() + 34.0);
        let running = self.run.as_ref().map(|run| (run.id.as_ref() == Some(&scene.id), run.step.clone()));
        let end = rect.right() - EDGE;
        let on = self.now.active.as_ref() == Some(&scene.id);
        let sure = self.settings.as_ref().is_some_and(|s| s.sure);
        let asked = self.question.as_ref().filter(|q| q.id == scene.id).map(|q| format!("Close {}?", named(&q.apps)));
        // Whatever is at the bottom fades in when it's something else.
        let ask = asked.is_some() || sure;
        let what = if ask { 0 } else if running_here { 1 } else if on { 2 } else { 3 };
        let there = motion::fresh(ui.ctx(), Id::unique(("banner is", &scene.id)), what, motion::SMOOTH);
        let title = motion::fresh(ui.ctx(), Id::unique(("banner asks", &scene.id)), (asked.is_some(), sure), motion::SMOOTH);
        let all = ui;
        let ui = &mut fade(all, there);
        if let Some(words) = asked.clone().or_else(|| sure.then(|| format!("Remove {}?", scene.name))) {
            let answers = if sure && asked.is_none() { [("Remove", Kind::Main), ("Keep", Kind::Quiet)] } else { [("Close", Kind::Main), ("Leave open", Kind::Quiet)] };
            let answer = self.answers(ui, pos2(end, middle), answers);
            write(ui.painter(), pos2(rect.left() + EDGE, high), &words, bold(24.0), rect.width() - 2.0 * EDGE - 40.0, TEXT);
            match answer {
                Some(yes) if asked.is_some() => self.switch_with(&scene.id, if yes { Closing::Yes } else { Closing::No }),
                Some(yes) => {
                    if let Some(settings) = &mut self.settings {
                        settings.sure = false;
                    }
                    if yes {
                        self.remove(&scene.id);
                    }
                }
                None => {}
            }
            return;
        }
        if running.is_none() {
            let ui = &fade(all, motion::fresh(all.ctx(), Id::unique("banner buttons"), ask, motion::SMOOTH));
            let place = |at: f32| pos2(rect.right() - 28.0 - at * 36.0, 28.0);
            if round_button(ui, place(3.0), Icon::Picture, "Picture") {
                self.dress();
                return;
            }
            if round_button(ui, place(2.0), Icon::Copy, "Duplicate") && let Some(id) = self.kept.copy(&scene.id) {
                motion::begin(ui.ctx(), side_id(&id).with("new"));
                self.keep();
                self.go_to(Section::Scene(id));
                return;
            }
            if self.kept.scenes.len() > 1 && round_button(ui, place(1.0), Icon::Bin, "Remove") && let Some(settings) = &mut self.settings {
                settings.sure = true;
            }
        }
        if let Some((true, step)) = &running {
            let words = step.as_ref().map_or_else(|| "Switching".into(), Step::says);
            let pill = self.quiet_pill(ui, pos2(end, middle), &words);
            spinner(ui, pos2(pill.left() + 18.0, middle), 15.0, TEXT);
        } else if on {
            let pill = self.quiet_pill(ui, pos2(end, middle), "On now");
            ui.painter().circle_filled(pos2(pill.left() + 18.0, middle), 4.0, GREEN);
        } else {
            let words = format!("Switch to {}", scene.name);
            let wide = button_width(ui, &words, false);
            let pill = Rect::from_min_size(pos2(end - wide, middle - 17.0), vec2(wide, 34.0));
            if button(ui, pill, Id::unique("switch"), &words, None, Kind::Main, running.is_none()) {
                self.switch_to(&scene.id);
            }
        }
        let ui = &mut fade(all, title);
        let start = pos2(rect.left() + EDGE, high);
        // The round buttons are on the same line.
        let room = rect.width() - EDGE - 206.0;
        if self.settings.as_ref().and_then(|s| s.naming.as_ref()).is_some_and(|n| n.id == scene.id) {
            return self.type_name(ui, Rect::from_min_size(start - vec2(0.0, 20.0), vec2(room.min(300.0), 40.0)));
        }
        let long = layout(ui.painter(), &scene.name, bold(28.0), room, TEXT).size().x;
        let place = Rect::from_min_size(start - vec2(8.0, 21.0), vec2(long + 16.0 + 26.0, 42.0));
        let answer = press(ui, place, Id::unique("rename"), "Rename");
        let lit = near(ui.ctx(), &answer);
        glow(ui.painter(), place, 10.0, 26, lit);
        let name = write(ui.painter(), start, &scene.name, bold(28.0), room, TEXT);
        draw(ui.painter(), pos2(name.right() + 15.0, high), Icon::Pen, 14.0, 1.5, TEXT.gamma_multiply(lit));
        if answer.clicked() {
            self.start_naming(&scene.id);
        }
    }

    /// Two buttons that end at `end`, the first one meaning yes.
    fn answers(&self, ui: &egui::Ui, end: Pos2, answers: [(&str, Kind); 2]) -> Option<bool> {
        let wide = answers.map(|(words, _)| button_width(ui, words, false));
        let all = wide[0] + wide[1] + 8.0;
        let mut left = end.x - all;
        let mut answer = None;
        for (at, (words, kind)) in answers.into_iter().enumerate() {
            let rect = Rect::from_min_size(pos2(left, end.y - 17.0), vec2(wide[at], 34.0));
            left = rect.right() + 8.0;
            if button(ui, rect, Id::unique(("answer", at)), words, None, kind, true) {
                answer = Some(at == 0);
            }
        }
        answer
    }

    /// Dark and see-through, with room for something small in front. Ends at `end`.
    fn quiet_pill(&self, ui: &egui::Ui, end: Pos2, words: &str) -> Rect {
        let long = layout(ui.painter(), words, bold(13.5), 260.0, TEXT).size().x;
        let long = motion::follow(ui.ctx(), Id::unique("pill"), long, motion::QUICK);
        let rect = Rect::from_min_max(pos2(end.x - long - 48.0, end.y - 17.0), pos2(end.x, end.y + 17.0));
        ui.painter().rect_filled(rect, round(17.0), Color32::from_black_alpha(110));
        changing(ui.painter(), step_words(), words, |painter, words| {
            write(painter, pos2(rect.left() + 31.0, end.y), words, bold(13.5), 260.0, TEXT);
        });
        rect
    }

    fn start_naming(&mut self, id: &str) {
        let text = self.kept.scene(id).map(|s| s.name.clone()).unwrap_or_default();
        if let Some(settings) = &mut self.settings {
            settings.naming = Some(Naming { id: id.into(), text, fresh: true });
        }
    }

    fn type_name(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let Some(naming) = self.settings.as_mut().and_then(|s| s.naming.as_mut()) else { return };
        ui.painter().rect_filled(rect.expand2(vec2(10.0, 2.0)), round(10.0), Color32::from_black_alpha(110));
        // The click that brought it here would take the keyboard away again, so that has to be over.
        let waiting = naming.fresh && ctx.input(|i| i.pointer.any_released());
        let fresh = naming.fresh;
        naming.fresh = waiting;
        if waiting {
            ctx.request_repaint();
        } else if fresh {
            // All of it, so that typing replaces it.
            let mut state = egui::text_edit::TextEditState::default();
            let all = egui::text::CCursor::new(naming.text.chars().count());
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), all)));
            state.store(&ctx, name_box());
            ctx.memory_mut(|m| m.request_focus(name_box()));
        }
        let answer = typing(ui, rect, name_box(), &mut naming.text, "Name", bold(24.0), scene::LONGEST);
        // Escape is for `step_back`, which throws away what was typed.
        if answer.lost_focus() && !fresh && !ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.keep_name();
        }
    }

    /// Whatever was typed counts once it's left, unless it's nothing.
    pub(super) fn keep_name(&mut self) {
        let Some(naming) = self.settings.as_mut().and_then(|s| s.naming.take()) else { return };
        forget_typing(&self.ctx, name_box());
        let name = naming.text.trim().to_owned();
        if !name.is_empty() && self.kept.scene(&naming.id).is_some_and(|s| s.name != name) {
            self.change(&naming.id, |s| s.name = name);
        }
    }

    /// A name or a time that's still being typed, for the scene whose page this is.
    pub(super) fn keep_typed(&mut self) {
        self.keep_name();
        self.keep_dusk();
        let Some(settings) = &mut self.settings else { return };
        let (Some((until, text)), Section::Scene(id)) = (settings.timing.take(), settings.section.clone()) else { return };
        forget_typing(&self.ctx, time_box(until));
        self.timed(&id, until, &text);
    }

    fn sound_card(&mut self, ui: &egui::Ui, rect: Rect, scene: &Scene) {
        self.titled(ui, rect, "Sound");
        for (at, which) in [Some(Speaker::Headset), Some(Speaker::Speakers), None].into_iter().enumerate() {
            let words = ["Headset", "Speakers", "Leave alone"][at];
            let tile = Self::third(rect, at, 54.0);
            let on = if scene.sound { which == Some(scene.speaker) } else { which.is_none() };
            let (clicked, ink) = self.choice(ui, tile, ("sound", words), words, on);
            let middle = tile.center() - vec2(0.0, 9.5);
            match which {
                Some(which) => speaker_sketch(ui.painter(), middle, which, 18.0, 1.5, ink),
                None => leave_mark(ui.painter(), middle, 19.0, 1.5, ink),
            }
            write_mid(ui.painter(), pos2(tile.center().x, tile.bottom() - 14.0), words, bold(12.5), tile.width(), ink);
            if clicked {
                self.change(&scene.id, |s| match which {
                    Some(which) => (s.speaker, s.sound) = (which, true),
                    None => s.sound = false,
                });
            }
        }
        // Left alone, there's no volume to set.
        let ui = &fade(ui, motion::turn(ui.ctx(), Id::unique(("loud", &scene.id)), scene.sound, motion::QUICK) * 0.7 + 0.3);
        let y = rect.top() + 117.0;
        let mut volume = scene.volume;
        let bar = Rect::from_min_max(pos2(rect.left() + 14.0, y - 11.0), pos2(rect.right() - 50.0, y + 11.0));
        let done = slider(ui, bar, Id::unique(("volume", &scene.id)), "Volume", &mut volume);
        write_to(ui.painter(), pos2(rect.right() - 14.0, y), &volume.to_string(), medium(13.5), 40.0, TEXT);
        if volume != scene.volume
            && let Some(scene) = self.kept.scenes.iter_mut().find(|s| s.id == scene.id)
        {
            (scene.volume, scene.sound) = (volume, true);
        }
        if done {
            self.keep();
        }
    }

    /// One of three tiles next to each other on a card.
    fn third(rect: Rect, at: usize, high: f32) -> Rect {
        let wide = (rect.width() - 28.0 - 16.0) / 3.0;
        Rect::from_min_size(rect.min + vec2(14.0 + at as f32 * (wide + 8.0), 38.0), vec2(wide, high))
    }

    fn titled(&self, ui: &egui::Ui, rect: Rect, words: &str) {
        card(ui.painter(), rect);
        write(ui.painter(), rect.min + vec2(14.0, 21.0), words, bold(13.5), 200.0, TEXT);
    }

    /// One of a few tiles, of which one counts. With the colour for what's on it.
    fn choice(&self, ui: &egui::Ui, rect: Rect, id: (&str, &str), words: &str, on: bool) -> (bool, Color32) {
        let answer = press(ui, rect, Id::unique(("choice", id)), words);
        let here = motion::turn(ui.ctx(), paged(answer.id.with("on")), on, motion::QUICK);
        let lit = near(ui.ctx(), &answer);
        let painter = ui.painter();
        painter.rect_filled(rect, round(10.0), white((10.0 + 8.0 * lit) as u8));
        if here > 0.0 {
            let grown = Rect::from_center_size(rect.center(), rect.size() * (0.86 + 0.14 * here));
            painter.rect_filled(grown, round(10.0), BLUE.gamma_multiply(0.24 * here));
            painter.rect_stroke(grown, round(10.0), Stroke::new(1.5, BLUE.gamma_multiply(here)), egui::StrokeKind::Inside);
        }
        focused(painter, rect.expand(2.0), 12.0, &answer);
        (answer.clicked(), QUIET.lerp_to_gamma(TEXT, here.max(lit)))
    }

    /// The tile that a logo stands on.
    fn app_tile(&mut self, painter: &Painter, middle: Pos2, size: f32, app: &scene::App) {
        painter.rect_filled(Rect::from_center_size(middle, Vec2::splat(size)), round(size * 0.27), RAISED);
        self.logo(painter, middle, (size * 0.62).round(), app, 1.0);
    }

    fn apps_card(&mut self, ui: &egui::Ui, rect: Rect, scene: &Scene, list: Pick) {
        let closes = list == Pick::Closes;
        let words = if closes { "Closes" } else { "Opens" };
        self.titled(ui, rect, words);
        let apps = if closes { &scene.closes } else { &scene.opens };
        let cell = |at: usize| Rect::from_min_size(rect.min + vec2(4.0 + (at % 5) as f32 * CELL.x, 44.0 + (at / 5) as f32 * CELL.y), CELL);
        let cell_of = |at: usize| cell(at).min - rect.min;
        let mut gone = None;
        let ctx = ui.ctx().clone();
        let id_of = |app: &scene::App| app_id(words, scene, app);
        // The one that's dragged is drawn last, on top of the others.
        let mut order: Vec<usize> = (0..apps.len()).collect();
        order.sort_by_key(|at| ctx.is_being_dragged(id_of(&apps[*at])));
        let mut moved = None;
        let mut dropped = false;
        for at in order {
            let (app, id) = (&apps[at], id_of(&apps[at]));
            let home = cell(at).min - rect.min;
            let cell = Rect::from_min_size(rect.min + vec2(motion::follow(&ctx, id.with("x"), home.x, motion::QUICK), motion::follow(&ctx, id.with("y"), home.y, motion::QUICK)), CELL);
            // With a click as well it's only a drag once it moves, and the cross still gets its click.
            let held = ui.interact(cell, id, Sense::CLICK | Sense::DRAG);
            dropped |= held.drag_stopped();
            let mut middle = pos2(cell.center().x, cell.top() + 20.0);
            if let Some(pointer) = ctx.pointer_interact_pos().filter(|_| held.dragged()) {
                middle = pointer.clamp(rect.min + vec2(22.0, 40.0), rect.max - vec2(22.0, 22.0));
                motion::jump(&ctx, id.with("x"), middle.x - rect.left() - CELL.x / 2.0);
                motion::jump(&ctx, id.with("y"), middle.y - rect.top() - 20.0);
                let (across, down) = ((middle.x - rect.left() - 4.0) / CELL.x, (middle.y - rect.top() - 44.0) / CELL.y);
                let to = (down.max(0.0) as usize * 5 + (across.max(0.0) as usize).min(4)).min(apps.len() - 1);
                moved = (to != at).then_some((at, to));
                self.app_tile(ui.painter(), middle, 40.0, app);
                continue;
            }
            let new = new_here(&ctx, id);
            let ui = &fade(ui, new);
            self.app_tile(ui.painter(), middle, 36.0 * (0.6 + 0.4 * new), app);
            write_mid(ui.painter(), pos2(cell.center().x, cell.top() + 51.0), &app.name, medium(11.5), CELL.x - 4.0, QUIET);
            // The cross that takes it off the card is there once it's pointed at.
            let corner = middle + vec2(16.0, -16.0);
            let cross = press(ui, Rect::from_center_size(corner, Vec2::splat(20.0)), id.with("remove"), &format!("Remove {} from {words}", app.name));
            let there = motion::turn(ui.ctx(), id.with("there"), ui.rect_contains_pointer(cell) || cross.has_focus(), motion::QUICK);
            if there > 0.0 {
                let fill = Color32::from_rgb(0x55, 0x5A, 0x5E).lerp_to_gamma(RED, near(ui.ctx(), &cross));
                ui.painter().circle_filled(corner, 8.0 * there, fill.gamma_multiply(there));
                draw(ui.painter(), corner, Icon::Cross, 9.0, 2.4, Color32::WHITE.gamma_multiply(there));
            }
            if cross.clicked() {
                gone = Some(at);
            }
        }
        if let Some(Ghost::App(card, app, at)) = self.settings.as_ref().and_then(|s| s.ghost.clone())
            && card == words
        {
            match motion::run(&ctx, ghosts(), motion::QUICK) {
                Some(gone) => {
                    let left = 1.0 - motion::ease(gone / motion::QUICK);
                    self.app_tile(&faded(ui.painter(), left), rect.min + at, 36.0 * (0.6 + 0.4 * left), &app);
                }
                None => self.settings.as_mut().expect("it was there").ghost = None,
            }
        }
        let home = cell(apps.len()).min - rect.min;
        let glide = |way: &str, to: f32| motion::follow(&ctx, Id::unique((words, "add", way, &scene.id)), to, motion::QUICK);
        let cell = Rect::from_min_size(rect.min + vec2(glide("x", home.x), glide("y", home.y)), CELL);
        let tile = Rect::from_center_size(pos2(cell.center().x, cell.top() + 20.0), Vec2::splat(36.0));
        let answer = press(ui, cell, Id::unique((words, "add")), &format!("Add to {words}"));
        let lit = near(ui.ctx(), &answer);
        glow(ui.painter(), tile, 10.0, 20, lit);
        dashed(ui.painter(), tile, 10.0, white((80.0 + 80.0 * lit) as u8));
        draw(ui.painter(), tile.center(), Icon::Plus, 15.0, 1.7, QUIET.lerp_to_gamma(TEXT, lit));
        write_mid(ui.painter(), pos2(cell.center().x, cell.top() + 51.0), "Add", medium(11.5), CELL.x, QUIET.lerp_to_gamma(TEXT, lit));
        focused(ui.painter(), tile.expand(2.0), 12.0, &answer);
        if let Some(at) = gone {
            if let Some(settings) = &mut self.settings {
                settings.ghost = Some(Ghost::App(words, apps[at].clone(), cell_of(at) + vec2(CELL.x / 2.0, 20.0)));
                motion::begin(&ctx, ghosts());
            }
            self.change(&scene.id, |s| drop(if closes { s.closes.remove(at) } else { s.opens.remove(at) }));
        } else if let Some((from, to)) = moved
            && let Some(scene) = self.kept.scenes.iter_mut().find(|s| s.id == scene.id)
        {
            let list = if closes { &mut scene.closes } else { &mut scene.opens };
            let app = list.remove(from);
            list.insert(to, app);
        }
        if dropped {
            self.keep();
        }
        if answer.clicked() {
            self.pick_for(list);
        }
    }

    #[cfg(test)]
    pub(super) fn pick_to_open(&mut self) {
        self.pick_for(Pick::Opens);
    }

    /// Opens the page with every app on it.
    fn pick_for(&mut self, what: Pick) {
        self.keep_name();
        if self.apps.is_none() {
            self.ask(|pc, tell| tell(Found::Apps(pc.apps(), pc.games())));
        }
        let ctx = self.ctx.clone();
        if let Some(settings) = &mut self.settings {
            settings.picking = Some(what);
            settings.left_at = settings.scroll;
            settings.turn(&ctx);
        }
        ctx.memory_mut(|m| m.request_focus(search_box()));
    }

    // ------------------------------------------------------------ a scene's rarer options

    fn scene_rows(&mut self, ui: &mut egui::Ui, row: &dyn Fn(f32) -> Rect, scene: &Scene, clock: f32, leave: f32) {
        self.keys_row(ui, row(1.0), scene);
        let (says, ink) = match &scene.mic {
            None => ("Leave alone".into(), QUIET),
            Some(id) => match self.mics.iter().find(|m| m.id == *id) {
                Some(mic) if mic.off => (format!("{}, switched off", mic.name), AMBER),
                Some(mic) => (mic.name.clone(), QUIET),
                None => ("Not found".into(), AMBER),
            },
        };
        if line(ui, row(2.0), Icon::Mic, RED, "Microphone", End::Says(says, ink), true).clicked() {
            self.choose_for(Choice::Mic(scene.id.clone()));
        }
        let mut at = 3.0;
        if line(ui, row(at), Icon::Clock, VIOLET, "At a set time", End::Switch(scene.at.is_some()), true).clicked() {
            self.change(&scene.id, |s| s.at = if s.at.is_some() { None } else { Some(scene::At { minute: 22 * 60, days: 0x7F, until: None }) });
            if let Some(settings) = &mut self.settings {
                settings.timing = None;
                settings.down = scene.at.is_none();
            }
        }
        at += 1.0;
        if let Some(settings) = &mut self.settings
            && scene.at.is_some()
        {
            settings.clock = scene.at;
        }
        // On its way out it still shows the time that was there.
        if let Some(when) = scene.at.or(self.settings.as_ref().and_then(|s| s.clock)).filter(|_| clock > 0.0) {
            let rect = row(at);
            let inner = &mut part(ui, rect.with_max_y(rect.top() + LINE * clock));
            inner.multiply_opacity(clock);
            self.time_row(inner, rect, &scene.id, when);
            at += clock;
        }
        let says = scene.starts.as_ref().map_or_else(|| "Off".into(), |app| app.name.clone());
        let rect = row(at);
        if line(ui, rect, Icon::Power, LEAF, "When an app starts", End::Says(says.clone(), QUIET), true).clicked() {
            self.pick_for(Pick::Starts);
        }
        if let Some(app) = &scene.starts {
            let ctx = ui.ctx().clone();
            let there = motion::fresh(&ctx, Id::unique("starts logo"), (&scene.id, &app.name), motion::SMOOTH);
            let long = layout(ui.painter(), &says, medium(13.5), rect.width() * 0.55, QUIET).size().x;
            self.logo(&faded(ui.painter(), there), rect.right_center() - vec2(33.0 + long + 8.0 + 10.0, 0.0), 20.0, app, 1.0);
        }
        // It belongs to the line above, so there's nothing between them.
        if leave > 0.0 {
            let rect = row(at + 1.0);
            let inner = &mut part(ui, rect.with_max_y(rect.top() + LINE * leave));
            inner.multiply_opacity(leave);
            if line_with(inner, rect, Id::unique("leaves"), &|_, _| {}, "Go back when it closes", End::Switch(scene.leaves), false).clicked() && scene.starts.is_some() {
                self.change(&scene.id, |s| s.leaves ^= true);
            }
        }
    }

    fn keys_row(&mut self, ui: &egui::Ui, rect: Rect, scene: &Scene) {
        let recording = self.settings.as_ref().and_then(|s| s.recording.clone());
        let (says, ink) = match (&recording, scene.keys) {
            (Some(wrong), _) if !wrong.is_empty() => (wrong.clone(), AMBER),
            (Some(_), _) => ("Press the keys".into(), TEXT),
            (None, Some(keys)) if self.taken.contains(&scene.id) => (format!("{}, taken", keys.says()), AMBER),
            (None, Some(keys)) => (keys.says(), QUIET),
            (None, None) => ("Off".into(), QUIET),
        };
        if line(ui, rect, Icon::Keys, BLUE, "Shortcut", End::Says(says, ink), true).clicked() {
            // The keys that are in use now have to come through as well.
            if recording.is_none() { drop(self.set_keys(&[])) } else { self.listen() }
            if let Some(settings) = &mut self.settings {
                settings.recording = if recording.is_none() { Some(String::new()) } else { None };
            }
            return;
        }
        if recording.is_some() {
            self.record(ui.ctx(), scene);
        }
    }

    fn record(&mut self, ctx: &egui::Context, scene: &Scene) {
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                // These come as what they usually do.
                egui::Event::Copy => Some((Key::C, i.modifiers)),
                egui::Event::Cut => Some((Key::X, i.modifiers)),
                egui::Event::Paste(_) => Some((Key::V, i.modifiers)),
                _ => None,
            })
        });
        let Some((key, held)) = pressed else { return };
        if matches!(key, Key::Backspace | Key::Delete) {
            if let Some(settings) = &mut self.settings {
                settings.recording = None;
            }
            return self.change(&scene.id, |s| s.keys = None);
        }
        let name = key.name();
        let number = match name.as_bytes() {
            [one @ (b'A'..=b'Z' | b'0'..=b'9')] => *one,
            [b'F', rest @ ..] if !rest.is_empty() => name[1..].parse::<u8>().ok().filter(|f| (1..=12).contains(f)).map_or(0, |f| 0x6F + f),
            _ => 0,
        };
        if key == Key::Escape || number == 0 {
            return;
        }
        let held = [(held.alt, Keys::ALT), (held.ctrl, Keys::CTRL), (held.shift, Keys::SHIFT)].into_iter().filter(|(on, _)| *on).map(|(_, bit)| bit).sum();
        let keys = Keys { with: held, key: number };
        let other = self.kept.scenes.iter().find(|s| s.id != scene.id && s.keys == Some(keys)).map(|s| s.name.clone());
        let wrong = if !keys.fine() {
            Some("Hold two of Ctrl, Alt and Shift".into())
        } else if let Some(name) = other {
            Some(format!("{name} has {}", keys.says()))
        } else if !self.set_keys(&[keys]).is_empty() {
            Some(format!("{} is taken", keys.says()))
        } else {
            None
        };
        if let Some(settings) = &mut self.settings {
            settings.recording.clone_from(&wrong);
        }
        if wrong.is_some() {
            self.set_keys(&[]);
        } else {
            self.change(&scene.id, |s| s.keys = Some(keys));
        }
    }

    /// What was typed for one of the two times. What isn't a time leaves the old one.
    fn timed(&mut self, id: &str, until: bool, text: &str) {
        let (Some(minute), Some(at)) = (scene::At::read(text), self.kept.scene(id).and_then(|s| s.at)) else { return };
        let to = if until { scene::At { until: at.until.map(|_| minute), ..at } } else { scene::At { minute, ..at } };
        if to.until == Some(to.minute) {
            self.say("Those are the same");
        } else if to != at {
            self.change(id, |s| s.at = Some(to));
        }
    }

    /// One of the two times, in a box that's drawn already.
    fn time_field(&mut self, ui: &mut egui::Ui, rect: Rect, ring: Rect, id: &str, until: bool, minute: u16) {
        let ctx = ui.ctx().clone();
        let Some(settings) = &mut self.settings else { return };
        let mine = settings.timing.as_ref().filter(|(which, _)| *which == until).map(|(_, text)| text.clone());
        let mut text = mine.clone().unwrap_or_else(|| scene::At::words(minute));
        let answer = typing(ui, rect, time_box(until), &mut text, "22:00", medium(14.5), 8);
        if answer.has_focus() || answer.changed() {
            // From one straight to the other, the first one still counts.
            let other = settings.timing.replace((until, text)).filter(|(which, _)| *which != until);
            focused(ui.painter(), ring.expand(2.0), 11.0, &answer);
            if let Some((which, text)) = other {
                forget_typing(&ctx, time_box(which));
                self.timed(id, which, &text);
            }
        } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // That's for `step_back`, which throws away what was typed.
        } else if mine.is_some() {
            settings.timing = None;
            forget_typing(&ctx, time_box(until));
            self.timed(id, until, &text);
        }
    }

    /// When it's over, or a button for that. The box grows out of the button.
    fn end_field(&mut self, ui: &mut egui::Ui, left: Pos2, id: &str, when: scene::At) {
        const ADD: f32 = 66.0;
        const FULL: f32 = 92.0;
        let ctx = ui.ctx().clone();
        let there = motion::turn(&ctx, Id::unique(("end there", id)), when.until.is_some(), motion::QUICK);
        let rect = Rect::from_min_size(left - vec2(0.0, 15.0), vec2(motion::near(&ctx, ADD + (FULL - ADD) * there), 30.0));
        // On its way out it still shows the time that was there.
        let last = Id::unique(("last end", id));
        if let Some(until) = when.until {
            ctx.data_mut(|d| d.insert_temp(last, until));
        }
        ui.painter().rect_filled(rect, round(9.0), white((16.0 * there) as u8));
        if there < 1.0 {
            // One goes before the other comes, or their words would lie over each other.
            let inner = &fade(ui, (1.0 - 2.0 * there).max(0.0));
            let add = Rect::from_min_size(rect.min, vec2(ADD, 30.0));
            let answer = press(inner, add, Id::unique("add end"), "Add an end");
            let lit = near(&ctx, &answer);
            glow(inner.painter(), rect, 9.0, 16, lit);
            dashed(inner.painter(), rect, 9.0, white((80.0 + 80.0 * lit) as u8));
            let ink = QUIET.lerp_to_gamma(TEXT, lit);
            draw(inner.painter(), rect.left_center() + vec2(17.0, 0.0), Icon::Plus, 13.0, 1.6, ink);
            write(inner.painter(), rect.left_center() + vec2(28.0, 0.0), "End", medium(14.0), 34.0, ink);
            focused(inner.painter(), rect.expand(2.0), 11.0, &answer);
            if answer.clicked() && when.until.is_none() {
                // As long as a night. It's only somewhere to start from.
                self.change(id, |s| if let Some(at) = &mut s.at { at.until = Some((at.minute + 9 * 60) % 1440) });
            }
        }
        if there > 0.0 {
            let inner = &mut fade(ui, (2.0 * there - 1.0).max(0.0));
            let Some(until) = when.until else {
                let was = ctx.data(|d| d.get_temp::<u16>(last)).unwrap_or(0);
                write(inner.painter(), rect.left_center() + vec2(12.0, 0.0), &scene::At::words(was), medium(14.5), 50.0, TEXT);
                return;
            };
            let field = Rect::from_min_size(rect.min + vec2(12.0, 0.0), vec2(50.0, 30.0));
            self.time_field(inner, field, rect, id, true, until);
            let middle = pos2(rect.right() - 17.0, rect.center().y);
            let answer = press(inner, Rect::from_center_size(middle, vec2(26.0, 30.0)), Id::unique("no end"), "No end");
            let lit = near(&ctx, &answer);
            inner.painter().circle_filled(middle, 9.0 * lit, white((26.0 * lit) as u8));
            draw(inner.painter(), middle, Icon::Cross, 11.0, 1.5, QUIET.lerp_to_gamma(TEXT, lit));
            focused(inner.painter(), Rect::from_center_size(middle, Vec2::splat(22.0)), 11.0, &answer);
            if answer.clicked() {
                if let Some(settings) = &mut self.settings
                    && settings.timing.take_if(|(until, _)| *until).is_some()
                {
                    forget_typing(&ctx, time_box(true));
                }
                self.change(id, |s| if let Some(at) = &mut s.at { at.until = None });
            }
        }
    }

    /// The time in a box, when it's over again if it is, and a round button for every day.
    fn time_row(&mut self, ui: &mut egui::Ui, rect: Rect, id: &str, when: scene::At) {
        let ctx = ui.ctx().clone();
        let field = Rect::from_min_size(pos2(rect.left() + 51.0, rect.center().y - 15.0), vec2(74.0, 30.0));
        ui.painter().rect_filled(field, round(9.0), white(16));
        self.time_field(ui, field.shrink2(vec2(12.0, 0.0)), field, id, false, when.minute);
        let middle = pos2(field.right() + 17.0, field.center().y);
        paint::line(ui.painter(), &[middle - vec2(5.0, 0.0), middle + vec2(5.0, 0.0)], false, 1.4, QUIET);
        paint::line(ui.painter(), &[middle + vec2(1.0, -4.0), middle + vec2(5.0, 0.0), middle + vec2(1.0, 4.0)], false, 1.4, QUIET);
        self.end_field(ui, pos2(field.right() + 34.0, field.center().y), id, when);
        for (day, letter) in ["M", "T", "W", "T", "F", "S", "S"].into_iter().enumerate() {
            let middle = pos2(rect.right() - 13.0 - 14.0 - (6 - day) as f32 * 34.0, rect.center().y);
            let bit = 1u8 << day;
            let answer = press(ui, Rect::from_center_size(middle, Vec2::splat(30.0)), Id::unique(("day", day)), letter);
            let on = motion::turn(&ctx, paged(answer.id.with("on")), when.days & bit != 0, motion::QUICK);
            ui.painter().circle_filled(middle, 14.0, white((12.0 + 12.0 * near(&ctx, &answer)) as u8));
            ui.painter().circle_filled(middle, 14.0 * on, BLUE);
            write_mid(ui.painter(), middle, letter, bold(12.5), 20.0, QUIET.lerp_to_gamma(TEXT, on));
            // One day has to stay.
            if answer.clicked() && when.days ^ bit != 0 {
                self.change(id, |s| if let Some(at) = &mut s.at { at.days ^= bit });
            }
        }
    }

    fn remove(&mut self, id: &str) {
        // One that's being switched to isn't pulled away under it.
        if self.kept.scenes.len() < 2 || self.run.is_some() {
            return;
        }
        let at = self.kept.scenes.iter().position(|s| s.id == id).unwrap_or(0);
        let name = self.kept.scene(id).map(|s| s.name.clone()).unwrap_or_default();
        let left: Vec<Scene> = self.kept.scenes.iter().filter(|s| s.id != id).cloned().collect();
        let next = left[at.min(left.len() - 1)].id.clone();
        let gone = self.kept.scenes.get(at).map(|scene| Ghost::Scene(self.backdrop(scene), scene.name.clone(), at as f32 * STEP));
        if let (Some(settings), Some(_)) = (&mut self.settings, &gone) {
            settings.ghost = gone;
            motion::begin(&self.ctx, ghosts());
        }
        self.replace(left, &format!("{name} removed"));
        self.go_to(Section::Scene(next));
    }

    // ------------------------------------------------------------ picking apps

    fn pick(&mut self, ui: &mut egui::Ui, room: Rect, scene: &Scene, what: Pick) {
        let ctx = ui.ctx().clone();
        let left = room.left() + EDGE;
        if icon_button(ui, pos2(left + 6.0, 28.0), 30.0, Icon::Left, "Back").clicked() {
            self.step_back();
            return;
        }
        let words = format!("{} {}", scene.name, match what {
            Pick::Opens => "opens",
            Pick::Closes => "closes",
            Pick::Starts => "comes with",
        });
        write(ui.painter(), pos2(left + 30.0, 28.0), &words, bold(20.0), 260.0, TEXT);
        let field = Rect::from_min_max(pos2(room.right() - 292.0, 11.0), pos2(room.right() - 56.0, 45.0));
        ui.painter().rect_filled(field, round(10.0), white(16));
        draw(ui.painter(), field.left_center() + vec2(18.0, 0.0), Icon::Search, 15.0, 1.5, QUIET);
        let Some(settings) = &mut self.settings else { return };
        if typing(ui, field.with_min_x(field.left() + 34.0).with_max_x(field.right() - 8.0), search_box(), &mut settings.search, "Search", medium(14.0), 40).changed() {
            settings.scroll = 0.0;
        }
        let search = settings.search.trim().to_lowercase();
        let body = room.with_min_y(60.0);
        let loaded = motion::fresh(&ctx, Id::unique("apps there"), self.apps.is_some(), motion::SMOOTH);
        let Some(apps) = &self.apps else {
            return spinner(ui, body.center(), 26.0, TEXT);
        };
        let apps = if what == Pick::Starts { scenes::steam::together(apps, &self.games) } else { apps.clone() };
        let found: Vec<scene::App> = apps.iter().filter(|app| app.name.to_lowercase().contains(&search)).cloned().collect();
        if found.is_empty() {
            draw(ui.painter(), body.center() - vec2(0.0, 40.0), Icon::Search, 34.0, 1.2, QUIET);
            write_mid(ui.painter(), body.center(), "Nothing found", bold(14.5), 300.0, QUIET);
            return;
        }
        let all = 8.0 + found.len().div_ceil(ACROSS) as f32 * PICK.y + 14.0;
        let down = roll(ui, rolled(), &mut settings.scroll, body, all, PICK.y);
        let mut inner = part(ui, body);
        inner.multiply_opacity(loaded);
        let wide = (room.width() - 2.0 * EDGE) / ACROSS as f32;
        for (at, app) in found.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(left + (at % ACROSS) as f32 * wide, body.top() + 8.0 - down + (at / ACROSS) as f32 * PICK.y), vec2(wide, PICK.y));
            if !cell.intersects(body) {
                continue;
            }
            let list = match what {
                Pick::Opens => &scene.opens[..],
                Pick::Closes => &scene.closes[..],
                Pick::Starts => scene.starts.as_slice(),
            };
            let on = list.iter().any(|one| one.same(app));
            let answer = press(&inner, cell, Id::unique(("pick", &app.name)), &app.name);
            let here = motion::turn(&ctx, paged(answer.id.with("on")), on, motion::QUICK);
            let painter = inner.painter();
            glow(painter, cell.shrink2(vec2(3.0, 2.0)), 12.0, 14, near(&ctx, &answer));
            focused(painter, cell.shrink2(vec2(3.0, 2.0)), 12.0, &answer);
            let middle = pos2(cell.center().x, cell.top() + 35.0);
            self.app_tile(painter, middle, 46.0, app);
            write_mid(painter, pos2(cell.center().x, cell.top() + 72.0), &app.name, medium(12.0), wide - 12.0, QUIET.lerp_to_gamma(TEXT, here));
            if here > 0.0 {
                painter.rect_stroke(Rect::from_center_size(middle, Vec2::splat(46.0)), round(12.0), Stroke::new(1.5, BLUE.gamma_multiply(here)), egui::StrokeKind::Inside);
                let corner = middle + vec2(20.0, -20.0);
                painter.circle_filled(corner, 9.0 * here, BLUE);
                draw(painter, corner, Icon::Tick, 11.0 * here, 2.4, Color32::WHITE);
            }
            if answer.clicked() {
                let app = app.clone();
                if !on && what != Pick::Starts {
                    motion::begin(&ctx, app_id(if what == Pick::Closes { "Closes" } else { "Opens" }, &scene, &app).with("new"));
                }
                self.change(&scene.id, |s| {
                    if what == Pick::Starts {
                        // Whoever turned going back off for the last one doesn't want it for this one either.
                        s.leaves = !on && (s.leaves || s.starts.is_none());
                        s.starts = (!on).then_some(app);
                        return;
                    }
                    let (this, other) = if what == Pick::Closes { (&mut s.closes, &mut s.opens) } else { (&mut s.opens, &mut s.closes) };
                    if on {
                        this.retain(|one| !one.same(&app));
                    } else {
                        // Opening and closing the same one makes no sense.
                        other.retain(|one| !one.same(&app));
                        this.push(app);
                    }
                });
            }
        }
        scroll_bar(ui.painter(), body, all, down);
    }

    // ------------------------------------------------------------ general and about

    fn general(&mut self, ui: &egui::Ui, room: Rect) {
        let ctx = ui.ctx().clone();
        let left = room.left() + EDGE;
        write(ui.painter(), pos2(left, 28.0), "General", bold(20.0), 300.0, TEXT);
        let body = room.with_min_y(56.0);
        let Some(settings) = &mut self.settings else { return };
        let (advanced, sure) = (settings.advanced, settings.sure);
        let open = motion::turn(&ctx, paged(Id::unique("general advanced")), advanced, motion::SMOOTH);
        const ROWS: f32 = 7.0;
        let all = 6.0 + LINE * (6.0 + ROWS * open) + 2.0 * GAP + 20.0;
        if settings.down {
            settings.scroll = f32::MAX;
            settings.down = open < 1.0;
        }
        let down = roll(ui, rolled(), &mut settings.scroll, body, all, 48.0);
        let ui = &part(ui, body);
        let mut top = body.top() + 6.0 - down;
        let mut card_of = |rows: f32| {
            let rect = Rect::from_min_size(pos2(left, top), vec2(room.width() - 2.0 * EDGE, rows * LINE));
            card(ui.painter(), rect);
            top = rect.bottom() + GAP;
            rect
        };
        let row = |card: Rect, at: usize| Rect::from_min_size(card.min + vec2(0.0, at as f32 * LINE), vec2(card.width(), LINE));

        let sound = card_of(2.0);
        for (at, (which, words)) in [(Speaker::Headset, "Headset"), (Speaker::Speakers, "Speakers")].into_iter().enumerate() {
            let could = switch::could_be(&self.outputs, which, self.chosen(which));
            let end = match could[..] {
                _ if self.outputs.is_empty() => End::More,
                [] => End::Says("Not found".into(), AMBER),
                [one] if one.off => End::Says(format!("{}, switched off", one.name), AMBER),
                [one] => End::Says(one.name.clone(), QUIET),
                [one, ..] if one.off => End::Says("Switched off".into(), AMBER),
                _ => End::Says("Choose".into(), AMBER),
            };
            let mark = |painter: &Painter, middle: Pos2| output_mark(painter, middle, if which == Speaker::Headset { Plays::Headset } else { Plays::Other });
            if line_with(ui, row(sound, at), Id::unique(("output for", words)), &mark, words, end, at > 0).clicked() {
                self.choose_for(Choice::Output(which));
            }
        }

        let usual = card_of(3.0);
        if line(ui, row(usual, 0), Icon::Windows, BLUE, "Start with Windows", End::Switch(self.along), false).clicked() {
            self.flip_along();
        }
        if line(ui, row(usual, 1), Icon::Shield, LEAF, "Ask before closing apps", End::Switch(self.kept.ask), true).clicked() {
            self.kept.ask ^= true;
            self.keep();
        }
        self.sounds_row(ui, row(usual, 2));

        let rare = card_of(1.0 + ROWS * open);
        if line(ui, row(rare, 0), Icon::Sliders, GREY, "Advanced options", End::Switch(advanced), false).clicked()
            && let Some(settings) = &mut self.settings
        {
            settings.advanced ^= true;
            (settings.down, settings.sure) = (settings.advanced, false);
        }
        if open > 0.0 {
            let inner = &mut part(ui, rare);
            inner.multiply_opacity(open);
            self.patience_row(inner, row(rare, 1));
            if line(inner, row(rare, 2), Icon::Eye, BLUE, "Details on cards", End::Switch(self.kept.details), true).clicked() {
                self.kept.details ^= true;
                self.keep();
            }
            if line(inner, row(rare, 3), Icon::Message, LEAF, "Message when one switches by itself", End::Switch(self.kept.tell), true).clicked() {
                self.kept.tell ^= true;
                self.keep();
            }
            if line(inner, row(rare, 4), Icon::Swap, VIOLET, "Animations", End::Switch(!self.kept.still), true).clicked() {
                self.kept.still ^= true;
                motion::settle(self.kept.still);
                self.keep();
            }
            if line(inner, row(rare, 5), Icon::Down, GREY, "Save scenes to a file", End::More, true).clicked() {
                let file = self.kept.export();
                self.ask(move |pc, tell| {
                    if let Some(path) = pc.ask_file(Ask::Save) {
                        tell(Found::Saved(scenes::disk::write(&path, &file).map_err(|why| format!("Not saved. {why}"))));
                    }
                });
            }
            if line(inner, row(rare, 6), Icon::Folder, ORANGE, "Load scenes from a file", End::More, true).clicked() {
                self.ask(|pc, tell| {
                    if let Some(path) = pc.ask_file(Ask::Load) {
                        tell(Found::Loaded(load(&path)));
                    }
                });
            }
            let last = row(rare, 7);
            if !sure {
                if line(inner, last, Icon::Undo, RED, "Original scenes", End::More, true).clicked()
                    && let Some(settings) = &mut self.settings
                {
                    settings.sure = true;
                }
            } else {
                let painter = inner.painter();
                painter.hline(last.left() + 14.0..=last.right(), last.top(), Stroke::new(1.0, white(14)));
                badge(painter, last.left_center() + vec2(26.0, 0.0), Icon::Undo, RED, 26.0);
                write(painter, last.left_center() + vec2(51.0, 0.0), "Replace all your scenes?", medium(14.0), 260.0, TEXT);
                let answer = self.answers(inner, last.right_center() - vec2(13.0, 0.0), [("Replace", Kind::Danger), ("Keep", Kind::Quiet)]);
                if let Some(yes) = answer {
                    if let Some(settings) = &mut self.settings {
                        settings.sure = false;
                    }
                    if yes {
                        if self.kept.gentle {
                            self.ask(|pc, tell| tell(Found::Original(Kept::gentle(&pc.apps()))));
                        } else {
                            self.replace(Kept::default().scenes, ORIGINAL);
                        }
                    }
                }
            }
        }
        scroll_bar(ui.painter(), body, all, down);
    }

    /// The switch for the sounds, and once that's on how loud they are and a button to hear them.
    fn sounds_row(&mut self, ui: &egui::Ui, rect: Rect) {
        if line(ui, rect, Icon::Bars, VIOLET, "Sounds", End::Switch(self.kept.sounds), true).clicked() {
            self.kept.sounds ^= true;
            self.keep();
            self.cue(Cue::Done);
        }
        let there = motion::turn(ui.ctx(), Id::unique("sounds there"), self.kept.sounds, motion::QUICK);
        if there <= 0.0 || !self.kept.sounds {
            return;
        }
        let ui = &fade(ui, there);
        let y = rect.center().y;
        let hear = pos2(rect.right() - 322.0, y);
        ui.painter().circle_filled(hear, 13.0, white(16));
        if icon_button(ui, hear, 26.0, Icon::Play, "Hear them").clicked() {
            self.cue(Cue::All);
        }
        let was = self.kept.loud;
        let bar = Rect::from_min_max(pos2(rect.right() - 296.0, y - 11.0), pos2(rect.right() - 104.0, y + 11.0));
        let done = slider(ui, bar, Id::unique("loud bar"), "Sound volume", &mut self.kept.loud);
        write_to(ui.painter(), pos2(rect.right() - 62.0, y), &self.kept.loud.to_string(), medium(13.5), 40.0, TEXT);
        if done {
            self.keep();
            // What it's like now.
            self.cue(Cue::Done);
        } else if was != self.kept.loud {
            ui.ctx().request_repaint();
        }
    }

    /// How many seconds an app gets to close.
    fn patience_row(&mut self, ui: &egui::Ui, rect: Rect) {
        let painter = ui.painter();
        painter.hline(rect.left() + 14.0..=rect.right(), rect.top(), Stroke::new(1.0, white(14)));
        badge(painter, rect.left_center() + vec2(26.0, 0.0), Icon::Clock, ORANGE, 26.0);
        write(painter, rect.left_center() + vec2(51.0, 0.0), "Wait for apps to close", medium(14.0), 260.0, TEXT);
        for (at, seconds) in [30u8, 15, 8, 5].into_iter().enumerate() {
            let words = format!("{seconds} s");
            let chip = Rect::from_center_size(pos2(rect.right() - 13.0 - 23.0 - at as f32 * 52.0, rect.center().y), vec2(46.0, 28.0));
            let (clicked, ink) = self.choice(ui, chip, ("wait", &words), &words, self.kept.patience == seconds);
            write_mid(ui.painter(), chip.center(), &words, bold(12.5), 44.0, ink);
            if clicked {
                self.kept.patience = seconds;
                self.keep();
            }
        }
    }

    fn choose_for(&mut self, what: Choice) {
        let ctx = self.ctx.clone();
        if let Some(settings) = &mut self.settings {
            settings.choosing = Some(what);
            settings.left_at = settings.scroll;
            settings.turn(&ctx);
        }
        // It may have been plugged in or switched on since.
        self.ask(|pc, tell| {
            tell(Found::Outputs(pc.outputs()));
            tell(Found::Mics(pc.mics()));
        });
    }

    fn chosen(&self, which: Speaker) -> Option<&str> {
        if which == Speaker::Headset { self.kept.headset.as_deref() } else { self.kept.speakers.as_deref() }
    }

    /// Every output or microphone there is, to say which one is meant.
    fn choose(&mut self, ui: &egui::Ui, room: Rect, what: Choice) {
        let left = room.left() + EDGE;
        if icon_button(ui, pos2(left + 6.0, 28.0), 30.0, Icon::Left, "Back").clicked() {
            self.step_back();
            return;
        }
        let (title, mut all_of_them, meant) = match &what {
            Choice::Output(which) => {
                let meant = switch::find(&self.outputs, *which, self.chosen(*which)).map(|o| o.id.clone());
                (if *which == Speaker::Headset { "Headset" } else { "Speakers" }, self.outputs.clone(), meant)
            }
            Choice::Mic(id) => ("Microphone", self.mics.clone(), self.kept.scene(id).and_then(|s| s.mic.clone())),
        };
        write(ui.painter(), pos2(left + 30.0, 28.0), title, bold(20.0), 260.0, TEXT);
        all_of_them.sort_by_key(|o| o.off);
        let first = usize::from(matches!(what, Choice::Mic(_)));
        if all_of_them.is_empty() && first == 0 {
            write_mid(ui.painter(), room.center(), "No outputs found", bold(14.5), 300.0, QUIET);
            return;
        }
        let body = room.with_min_y(56.0);
        let high = (all_of_them.len() + first) as f32 * LINE;
        let all = 6.0 + high + 20.0;
        let Some(settings) = &mut self.settings else { return };
        let down = roll(ui, rolled(), &mut settings.scroll, body, all, LINE);
        let inner = part(ui, body);
        let rows = Rect::from_min_size(pos2(left, body.top() + 6.0 - down), vec2(room.width() - 2.0 * EDGE, high));
        card(inner.painter(), rows);
        let row = |at: usize| Rect::from_min_size(rows.min + vec2(0.0, at as f32 * LINE), vec2(rows.width(), LINE));
        let mut picked = None;
        if first == 1 {
            let mark = |painter: &Painter, middle: Pos2| {
                painter.rect_filled(Rect::from_center_size(middle, Vec2::splat(26.0)), round(7.0), GREY);
                leave_mark(painter, middle, 16.0, 1.6, Color32::WHITE);
            };
            if line_with(&inner, row(0), Id::unique("leave"), &mark, "Leave alone", End::Pick(meant.is_none(), ""), false).clicked() {
                picked = Some(None);
            }
        }
        for (at, one) in all_of_them.iter().enumerate() {
            let end = End::Pick(meant.as_ref() == Some(&one.id), if one.off { "Switched off" } else { "" });
            let mark = |painter: &Painter, middle: Pos2| output_mark(painter, middle, one.kind);
            if line_with(&inner, row(at + first), Id::unique(("output", &one.id)), &mark, &one.name, end, at + first > 0).clicked() {
                picked = Some(Some(one.id.clone()));
            }
        }
        if let Some(id) = picked {
            match &what {
                Choice::Output(Speaker::Headset) => self.kept.headset = id,
                Choice::Output(Speaker::Speakers) => self.kept.speakers = id,
                Choice::Mic(scene) => {
                    if let Some(scene) = self.kept.scenes.iter_mut().find(|s| s.id == *scene) {
                        scene.mic = id;
                    }
                }
            }
            self.keep();
        }
        scroll_bar(ui.painter(), body, all, down);
    }

    fn about(&mut self, ui: &egui::Ui, room: Rect) {
        let painter = ui.painter();
        let middle = pos2(room.center().x, 118.0);
        own_logo(painter, middle, 88.0);
        write_mid(painter, middle + vec2(0.0, 72.0), NAME, bold(22.0), 200.0, TEXT);
        let version = format!("Version {VERSION}{}", if self.real() { "" } else { ", demo" });
        write_mid(painter, middle + vec2(0.0, 96.0), &version, medium(13.0), 200.0, QUIET);
        let (top, wide) = (middle.y + 130.0, 148.0);
        let left = room.center().x - (3.0 * wide + 20.0) / 2.0;
        let place = |down: f32, high: f32| Rect::from_min_size(pos2(left, top + down), vec2(3.0 * wide + 20.0, high));
        // The card for a new version takes the place of the tiles.
        if notice::has_card(&self.updates) {
            notice::card(ui, place(0.0, 104.0), &self.updates, NAME);
        } else {
            let (scenes, screens) = (self.kept.scenes.len(), self.here.as_ref().map_or(1, |(_, connected)| *connected));
            let on = self.now.active.as_ref().and_then(|id| self.kept.scene(id)).map_or_else(|| "None".to_owned(), |scene| scene.name.clone());
            let tiles = [
                (Some(Icon::Copy), VIOLET, scenes.to_string(), if scenes == 1 { "Scene" } else { "Scenes" }),
                (Some(Icon::Play), LEAF, on, "On now"),
                (None, BLUE, screens.to_string(), if screens == 1 { "Screen" } else { "Screens" }),
            ];
            for (at, (icon, colour, first, then)) in tiles.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(left + at as f32 * (wide + 10.0), top), vec2(wide, 104.0));
                card(painter, rect);
                match icon {
                    Some(icon) => badge(painter, rect.min + vec2(27.0, 27.0), icon, colour, 26.0),
                    None => output_mark(painter, rect.min + vec2(27.0, 27.0), Plays::Monitor),
                }
                write(painter, rect.min + vec2(14.0, 62.0), &first, bold(17.0), wide - 28.0, TEXT);
                write(painter, rect.min + vec2(14.0, 83.0), then, medium(12.5), wide - 20.0, QUIET);
            }
        }
        notice::switch(ui, place(114.0, notice::SWITCH), &self.updates);
        let rect = place(124.0 + notice::SWITCH, LINE);
        card(painter, rect);
        if line(ui, rect, Icon::Folder, BLUE, "Files", End::More, false).clicked() {
            platform::show_folder(&self.folder);
        }
    }
}
