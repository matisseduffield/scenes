//! What every page is made of. Everything's given its place, and nothing here knows about scenes.

use super::*;
use egui::{CornerRadius, Response, StrokeKind, epaint::RectShape, text::LayoutJob};
use std::sync::Arc;

pub const GREEN: Color32 = Color32::from_rgb(0x34, 0xC1, 0x6B);
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xC7, 0x5C);
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x6B, 0x5E);
pub const GREY: Color32 = Color32::from_rgb(0x6B, 0x72, 0x80);
pub const LEAF: Color32 = Color32::from_rgb(0x34, 0xA8, 0x53);
pub const ORANGE: Color32 = Color32::from_rgb(0xF0, 0xA3, 0x2E);
pub const VIOLET: Color32 = Color32::from_rgb(0x8B, 0x7B, 0xFF);
pub const CARD: Color32 = Color32::from_rgb(0x20, 0x23, 0x25);
pub const RAISED: Color32 = Color32::from_rgb(0x30, 0x34, 0x37);
pub const WARM: Color32 = Color32::from_rgb(0xFF, 0xB0, 0xA4);

thread_local! {
    /// Everything's drawn on one thread.
    static PAGE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whenever another page of the settings opens, or the same one for something else.
pub fn next_page() {
    PAGE.set(PAGE.get() + 1);
}

/// For what moves on a page but looks alike on others: what's chosen for one scene is no place to start from on another's page.
pub fn paged(id: Id) -> Id {
    id.with(("page", PAGE.get()))
}

pub fn round(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round() as u8)
}

/// One of the drawings, `size` high.
pub fn draw(painter: &Painter, at: Pos2, icon: Icon, size: f32, width: f32, ink: Color32) {
    let corner = at - Vec2::splat(size / 2.0);
    let width = width * size / 16.0;
    for line in icon.lines() {
        let points: Vec<Pos2> = line.points.iter().map(|(x, y)| corner + vec2(*x, *y) * (size / 16.0)).collect();
        if line.filled {
            // All of these bulge outwards but the star, which does from its middle.
            let middle = points.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / points.len() as f32;
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(middle.to_pos2(), ink);
            for point in &points {
                mesh.colored_vertex(*point, ink);
            }
            for i in 0..points.len() as u32 {
                mesh.add_triangle(0, i + 1, (i + 1) % points.len() as u32 + 1);
            }
            painter.add(mesh);
            // Softens its edge.
            paint::line(painter, &points, true, 0.6, ink);
            continue;
        }
        // A sharp turn is where one stroke ends and the next begins.
        let many = points.len();
        let sharp = |i: usize| {
            let (a, b, c) = (points[(i + many - 1) % many], points[i], points[(i + 1) % many]);
            (b - a).normalized().dot((c - b).normalized()) < 0.75
        };
        let turns: Vec<usize> = if line.closed { (0..many).filter(|i| sharp(*i)).collect() } else { (1..many.saturating_sub(1)).filter(|i| sharp(*i)).collect() };
        if turns.is_empty() {
            paint::line(painter, &points, line.closed, width, ink);
        } else if line.closed {
            for (n, from) in turns.iter().enumerate() {
                let to = turns.get(n + 1).copied().unwrap_or(turns[0] + many);
                let part: Vec<Pos2> = (*from..=to).map(|i| points[i % many]).collect();
                paint::line(painter, &part, false, width, ink);
            }
        } else {
            let mut from = 0;
            for to in turns.into_iter().chain([many - 1]) {
                paint::line(painter, &points[from..=to], false, width, ink);
                from = to;
            }
        }
    }
}

/// What can be drawn in front of a row.
#[derive(Clone, Copy)]
pub enum Mark {
    Of(Icon),
    Headset,
    Speaker,
    Screen,
}

pub type Sign = Mark;

/// The one colour of every icon. Only logos have their own, and what says how something is.
pub const ICON: Color32 = QUIET;

pub fn sign(painter: &Painter, middle: Pos2, mark: Sign, size: f32, ink: Color32) {
    match mark {
        Mark::Of(icon) => draw(painter, middle, icon, size * 0.92, 1.6, ink),
        Mark::Headset => speaker_sketch(painter, middle, Speaker::Headset, size * 0.88, 1.5, ink),
        Mark::Speaker => speaker_sketch(painter, middle, Speaker::Speakers, size, 1.5, ink),
        Mark::Screen => sketch(painter, middle, &scenes::drawing::screen(16.0), size, 1.5, ink),
    }
}

pub fn layout(painter: &Painter, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(words.to_owned(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(wide.max(1.0));
    painter.layout_job(job)
}

/// On one line, starting at `at` and centred on its height. Gives back where it is.
pub fn write(painter: &Painter, at: Pos2, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Rect {
    let galley = layout(painter, words, font, wide, ink);
    let start = pos2(at.x, motion::near(painter.ctx(), at.y - galley.size().y / 2.0));
    let rect = Rect::from_min_size(start, galley.size());
    painter.galley(start, galley, ink);
    rect
}

/// The same, ending there.
pub fn write_to(painter: &Painter, end: Pos2, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Rect {
    let galley = layout(painter, words, font, wide, ink);
    let start = pos2(motion::near(painter.ctx(), end.x - galley.size().x), motion::near(painter.ctx(), end.y - galley.size().y / 2.0));
    let rect = Rect::from_min_size(start, galley.size());
    painter.galley(start, galley, ink);
    rect
}

pub fn write_mid(painter: &Painter, middle: Pos2, words: &str, font: egui::FontId, wide: f32, ink: Color32) -> Rect {
    let galley = layout(painter, words, font, wide, ink);
    let start = pos2(motion::near(painter.ctx(), middle.x - galley.size().x / 2.0), motion::near(painter.ctx(), middle.y - galley.size().y / 2.0));
    let rect = Rect::from_min_size(start, galley.size());
    painter.galley(start, galley, ink);
    rect
}

/// How long someone has to point at a name before it sets off, how many points it then goes in a second, and how wide its soft end is.
const STAYS: f64 = 0.35;
const WALK: f32 = 45.0;
const SOFT: f32 = 16.0;

/// A name under a logo. One that's too long ends softly, and goes by once while someone points at it, until its end can be read.
pub fn name_under(ui: &egui::Ui, id: Id, middle: Pos2, (words, size, ink): (&str, f32, Color32), wide: f32, pointed: bool) {
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let galley = painter.layout_no_wrap(words.to_owned(), look::medium(size), ink);
    let over = galley.size().x - wide;
    let top = motion::near(ctx, middle.y - galley.size().y / 2.0);
    if over <= 0.0 {
        painter.galley(pos2(motion::near(ctx, middle.x - galley.size().x / 2.0), top), galley, ink);
        return;
    }
    let line = Rect::from_center_size(middle, vec2(wide, galley.size().y + 4.0));
    let gone = if pointed {
        let now = ctx.input(|i| i.time);
        let since = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
        let long = f64::from(over / WALK).max(0.4);
        let at = now - since - STAYS;
        if at < 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(-at));
        } else if at < long && !motion::calm() {
            ctx.request_repaint();
        }
        // Slow at both ends.
        let part = if motion::calm() { f32::from(at >= 0.0) } else { (at / long).clamp(0.0, 1.0) as f32 };
        let gone = over * part * part * (3.0 - 2.0 * part);
        motion::jump(ctx, id.with("gone"), gone);
        gone
    } else {
        ctx.data_mut(|d| d.remove::<f64>(id));
        motion::follow(ctx, id.with("gone"), 0.0, motion::SMOOTH)
    };
    let left = motion::near(ctx, line.left() - gone);
    // As soft as there's still something behind that end.
    let ends = [(line.left() - left, SOFT.min(gone)), (line.right() - left, SOFT.min(over - gone))];
    painter.with_clip_rect(line.intersect(painter.clip_rect())).galley(pos2(left, top), softened(galley, ends), ink);
}

/// The letters themselves get fainter towards both ends, each at its place and that wide, so that it's right on any background.
fn softened(mut galley: Arc<egui::Galley>, [left, right]: [(f32, f32); 2]) -> Arc<egui::Galley> {
    let seen = |x: f32, (end, soft): (f32, f32), inwards: f32| if soft > 0.0 { ((x - end) * inwards / soft).clamp(0.0, 1.0) } else { 1.0 };
    for row in &mut Arc::make_mut(&mut galley).rows {
        let from = row.pos.x;
        for corner in &mut Arc::make_mut(&mut row.row).visuals.mesh.vertices {
            let x = from + corner.pos.x;
            corner.color = corner.color.gamma_multiply(seen(x, left, 1.0) * seen(x, right, -1.0));
        }
    }
    galley
}

#[derive(Clone)]
struct Said {
    now: String,
    was: String,
}

/// Words that change now and then: the old ones fade out while the new ones fade in. `draw` puts them where they belong.
pub fn changing(painter: &Painter, id: Id, words: &str, draw: impl Fn(&Painter, &str)) {
    let ctx = painter.ctx();
    let mut said = ctx.data(|d| d.get_temp::<Said>(id)).unwrap_or_else(|| Said { now: words.into(), was: String::new() });
    if said.now != words {
        said = Said { now: words.into(), was: said.now };
        motion::begin(ctx, id.with("changing"));
    }
    let there = motion::run(ctx, id.with("changing"), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH));
    if there < 1.0 {
        let mut old = painter.clone();
        old.multiply_opacity(1.0 - there);
        draw(&old, &said.was);
    }
    let mut new = painter.clone();
    new.multiply_opacity(there);
    draw(&new, words);
    ctx.data_mut(|d| d.insert_temp(id, said));
}

/// So that the next words are there at once.
pub fn forget_words(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| {
        d.remove::<Said>(id);
        d.remove::<f64>(id.with("changing"));
    });
}

/// How far down something is pressed, from 0 to 1.
pub fn pushed(ctx: &egui::Context, answer: &Response) -> f32 {
    motion::turn(ctx, answer.id.with("down"), answer.is_pointer_button_down_on(), 0.08)
}

/// Whether it's pointed at or has the keyboard, from 0 to 1.
pub fn near(ctx: &egui::Context, answer: &Response) -> f32 {
    motion::turn(ctx, answer.id.with("near"), answer.hovered() || answer.has_focus(), motion::QUICK)
}

/// Whether the mouse moved in the last half minute. One that was left lying on a picture isn't someone looking at it, and the picture
/// would go on moving until they're back.
pub fn lately(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.time_since_last_movement() < 30.0)
}

/// The highlight behind something, growing from its middle.
pub fn glow(painter: &Painter, rect: Rect, radius: f32, strong: u8, at: f32) {
    if at > 0.0 {
        let grown = Rect::from_center_size(rect.center(), rect.size() * vec2(0.94 + 0.06 * at, 0.84 + 0.16 * at));
        painter.rect_filled(grown, round(radius), white(strong).gamma_multiply(at));
    }
}

/// For whoever uses the keyboard.
pub fn focused(painter: &Painter, rect: Rect, radius: f32, answer: &Response) {
    if answer.has_focus() {
        painter.rect_stroke(rect, round(radius), Stroke::new(1.5, BLUE), StrokeKind::Inside);
    }
}

pub fn press(ui: &egui::Ui, rect: Rect, id: Id, says: &str) -> Response {
    let answer = ui.interact(rect, id, Sense::click());
    answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, says));
    answer
}

/// A small button that's only a drawing.
pub fn icon_button(ui: &egui::Ui, middle: Pos2, size: f32, icon: Icon, says: &str) -> Response {
    let rect = Rect::from_center_size(middle, Vec2::splat(size));
    let answer = press(ui, rect, Id::unique(("icon button", says)), says);
    let lit = near(ui.ctx(), &answer);
    glow(ui.painter(), rect, 8.0, 20, lit);
    focused(ui.painter(), rect, 8.0, &answer);
    draw(ui.painter(), middle, icon, 16.0 - 1.6 * pushed(ui.ctx(), &answer), 1.5, QUIET.lerp_to_gamma(TEXT, lit));
    answer
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one that's meant to be pressed.
    Main,
    Quiet,
    /// It takes something away.
    Danger,
}

/// A button with words, and maybe a drawing in front, filling `rect`.
pub fn button(ui: &egui::Ui, rect: Rect, id: Id, words: &str, icon: Option<Icon>, kind: Kind, can: bool) -> bool {
    button_done(ui, rect, id, words, icon, kind, can, 0.0)
}

/// Shows a tick in place of its words for a moment, once that's been started with `begin`. From 0 to 1.
pub fn ticked(ctx: &egui::Context, id: Id) -> f32 {
    const LONG: f32 = 1.1;
    motion::run(ctx, id.with("ticked"), LONG).map_or(0.0, |gone| motion::ease(gone / motion::SMOOTH).min((LONG - gone) / motion::QUICK).clamp(0.0, 1.0))
}

/// The same, with a tick over its words as far as `done`.
#[allow(clippy::too_many_arguments)]
pub fn button_done(ui: &egui::Ui, rect: Rect, id: Id, words: &str, icon: Option<Icon>, kind: Kind, can: bool, done: f32) -> bool {
    let answer = ui.interact(rect, id, if can { Sense::click() } else { Sense::hover() });
    answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, words));
    let (ctx, painter) = (ui.ctx(), ui.painter());
    let ready = motion::turn(ctx, id.with("ready"), can, motion::QUICK);
    let lit = if can { near(ctx, &answer) } else { 0.0 };
    let down = pushed(ctx, &answer);
    let (fill, ink) = match kind {
        Kind::Main => (white(22).lerp_to_gamma(TEXT.lerp_to_gamma(Color32::from_rgb(0xD8, 0xDB, 0xDE), lit), ready), white(90).lerp_to_gamma(look::PANEL, ready)),
        Kind::Quiet => (white((26.0 + 14.0 * lit) as u8), TEXT),
        Kind::Danger => (RED.gamma_multiply(0.16 + 0.1 * lit), WARM),
    };
    let rect = rect.shrink(down);
    // The words are gone before the tick is there.
    let ink = ink.gamma_multiply((1.0 - 2.0 * done).max(0.0));
    let done = (2.0 * done - 1.0).max(0.0);
    painter.rect_filled(rect, round(rect.height() / 2.0), fill);
    if done > 0.0 {
        draw(painter, rect.center(), Icon::Tick, 17.0 * done, 2.2, GREEN.gamma_multiply(done));
    }
    focused(painter, rect.expand(2.0), rect.height() / 2.0 + 2.0, &answer);
    let galley = layout(painter, words, bold(13.5), rect.width() - 16.0, ink);
    let before = if icon.is_some() { 22.0 } else { 0.0 };
    let start = rect.center().x - (galley.size().x + before) / 2.0;
    if let Some(icon) = icon {
        draw(painter, pos2(start + 7.5, rect.center().y), icon, 16.0, 1.8, ink);
    }
    painter.galley(pos2(motion::near(ctx, start + before), motion::near(ctx, rect.center().y - galley.size().y / 2.0)), galley, ink);
    answer.clicked()
}

/// How wide a button has to be for these words.
pub fn button_width(ui: &egui::Ui, words: &str, icon: bool) -> f32 {
    layout(ui.painter(), words, bold(13.5), f32::INFINITY, TEXT).size().x + if icon { 22.0 + 28.0 } else { 34.0 }
}

pub fn toggle(ui: &egui::Ui, middle: Pos2, id: Id, on: bool) {
    let at = motion::turn(ui.ctx(), paged(id.with("on")), on, motion::QUICK);
    let track = Rect::from_center_size(middle, vec2(34.0, 20.0));
    ui.painter().rect_filled(track, round(10.0), white(38).lerp_to_gamma(BLUE, at));
    ui.painter().circle_filled(pos2(egui::lerp(track.min.x + 10.0..=track.max.x - 10.0, at), middle.y), 8.0, Color32::WHITE);
}

/// Something that's going on.
pub fn spinner(ui: &egui::Ui, middle: Pos2, size: f32, ink: Color32) {
    let radius = size * 0.4;
    paint::circle(ui.painter(), middle, radius, size * 0.12, white(34));
    let turn = if motion::calm() { 0.0 } else { (ui.input(|i| i.time) * 1.1).fract() as f32 };
    paint::line(ui.painter(), &paint::arc(middle, radius, turn, turn + 0.3), false, size * 0.12, ink);
    if !motion::calm() {
        ui.ctx().request_repaint_after(motion::BEAT);
    }
}

/// Fills a rounded box with a picture, cutting off what doesn't fit its shape.
pub fn cover(painter: &Painter, rect: Rect, radius: CornerRadius, picture: &TextureHandle, ink: Color32) {
    cover_part(painter, rect, radius, picture, 1.0, Vec2::ZERO, ink);
}

/// The same with only this much of it, this far from its middle.
pub fn cover_part(painter: &Painter, rect: Rect, radius: CornerRadius, picture: &TextureHandle, much: f32, off: Vec2, ink: Color32) {
    let (have, want) = (picture.resolution_vec2(), rect.size());
    let scale = (want.x / have.x).max(want.y / have.y);
    let part = want / (have * scale) * much;
    let uv = Rect::from_center_size(pos2(0.5, 0.5) + off, part);
    painter.add(RectShape::filled(rect, radius, ink).with_texture(picture.id(), uv));
}

/// The first letter of a name on a tile of its colour.
pub fn letter(painter: &Painter, rect: Rect, radius: f32, name: &str, colour: Color32) {
    painter.rect_filled(rect, round(radius), look::PANEL.lerp_to_gamma(colour, 0.42));
    let first = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().to_string();
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, first, bold(rect.width() * 0.44), colour.lerp_to_gamma(Color32::WHITE, 0.62));
}

pub fn own_colour(name: &str) -> Color32 {
    const ALL: [Color32; 6] = [VIOLET, BLUE, ORANGE, LEAF, Color32::from_rgb(0x2F, 0xA8, 0xB5), Color32::from_rgb(0xE0, 0x6A, 0x3C)];
    ALL[name.bytes().map(usize::from).sum::<usize>() % ALL.len()]
}

/// The edge of something that isn't there yet.
pub fn dashed(painter: &Painter, rect: Rect, radius: f32, ink: Color32) {
    let inner = rect.shrink(radius);
    let mut edge = Vec::new();
    for (corner, from) in [(vec2(1.0, 0.0), 0.0f32), (vec2(1.0, 1.0), 90.0), (vec2(0.0, 1.0), 180.0), (vec2(0.0, 0.0), 270.0)] {
        let at = inner.min + inner.size() * corner;
        edge.extend((0..=24).map(|i| (from + i as f32 * 3.75).to_radians()).map(|turn| at + vec2(turn.sin(), -turn.cos()) * radius));
    }
    edge.push(edge[0]);
    let mut far = vec![0.0];
    for pair in edge.windows(2) {
        far.push(far[far.len() - 1] + pair[0].distance(pair[1]));
    }
    let long = far[far.len() - 1];
    let at = |want: f32| {
        let want = want.rem_euclid(long);
        let i = far.partition_point(|d| *d <= want).clamp(1, edge.len() - 1);
        edge[i - 1].lerp(edge[i], (want - far[i - 1]) / (far[i] - far[i - 1]).max(1e-4))
    };
    // A whole number of dashes, so that the last one meets the first.
    let many = (long / 8.0).round().max(4.0);
    let step = long / many;
    for dash in 0..many as usize {
        let start = (dash as f32 + 0.22) * step;
        let points: Vec<Pos2> = (0..=6).map(|i| at(start + i as f32 / 6.0 * step * 0.56)).collect();
        paint::line(painter, &points, false, 1.4, ink);
    }
}

/// A box to type in, without anything around it. 
pub fn typing(ui: &mut egui::Ui, room: Rect, id: Id, text: &mut String, hint: &str, font: egui::FontId, most: usize) -> Response {
    let hint = egui::RichText::new(hint).font(font.clone()).color(QUIET);
    let edit = egui::TextEdit::singleline(text).id(id).frame(egui::Frame::NONE).font(font).hint_text(hint).align(egui::Align2::LEFT_CENTER).char_limit(most);
    ui.put(room, edit)
}

/// What was typed isn't kept for undoing once it has been used.
pub fn forget_typing(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(id));
}

/// A drawing made of lines on a square of 20, `size` high.
pub fn sketch(painter: &Painter, at: Pos2, lines: &[scenes::drawing::Line], size: f32, width: f32, ink: Color32) {
    for line in lines {
        let points: Vec<Pos2> = line.points.iter().map(|(x, y)| at + vec2(*x, *y) * (size / 20.0)).collect();
        paint::line(painter, &points, line.closed, width, ink);
    }
}

pub fn speaker_sketch(painter: &Painter, at: Pos2, which: Speaker, size: f32, width: f32, ink: Color32) {
    let lines = if which == Speaker::Headset { scenes::drawing::headset() } else { scenes::drawing::speaker() };
    sketch(painter, at, &lines, size, width, ink);
}

/// Two screens next to each other, the second one faded if only the main one is on.
pub fn screens_sketch(painter: &Painter, at: Pos2, which: Screens, size: f32, width: f32, ink: Color32) {
    let one = scenes::drawing::screen(16.0);
    let apart = size * 0.47;
    sketch(painter, at - vec2(apart, 0.0), &one, size, width, ink);
    sketch(painter, at + vec2(apart, 0.0), &one, size, width, if which == Screens::Both { ink } else { ink.gamma_multiply(0.32) });
}

/// Part of a page with its own edges.
pub fn part(ui: &egui::Ui, area: Rect) -> egui::Ui {
    let mut part = egui::Ui::new(ui.ctx().clone(), ui.scope_id().with(("part", area.min.x as i32, area.min.y as i32)), egui::UiBuilder::new().layer_id(ui.layer_id()).max_rect(area));
    part.set_clip_rect(area.intersect(ui.clip_rect()));
    part.set_opacity(ui.opacity());
    part
}

/// The same place, showing through.
pub fn fade(ui: &egui::Ui, there: f32) -> egui::Ui {
    let mut part = part(ui, ui.clip_rect());
    part.multiply_opacity(there);
    part
}

pub fn card(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, round(14.0), CARD);
}

/// What's at the right of a line on a card.
pub enum End {
    More,
    /// One of a list, of which one is chosen. With something to say about it.
    Pick(bool, &'static str),
}

/// One line of a card, with a drawing in front. `below` if there's one above it on the same card.
pub fn line(ui: &egui::Ui, rect: Rect, icon: Icon, words: &str, end: End, below: bool) -> Response {
    line_at(ui, rect, Id::unique(("line", words)), (23.0, 41.0), &|painter, middle| sign(painter, middle, Mark::Of(icon), 16.0, ICON), words, end, below)
}

/// The same, with something else in front, which may be wider.
pub fn line_with(ui: &egui::Ui, rect: Rect, id: Id, mark: &dyn Fn(&Painter, Pos2), words: &str, end: End, below: bool) -> Response {
    line_at(ui, rect, id, (26.0, 51.0), mark, words, end, below)
}

#[allow(clippy::too_many_arguments, reason = "the two above are what's used")]
fn line_at(ui: &egui::Ui, rect: Rect, id: Id, at: (f32, f32), mark: &dyn Fn(&Painter, Pos2), words: &str, end: End, below: bool) -> Response {
    let answer = press(ui, rect, id, words);
    let (ctx, painter) = (ui.ctx(), ui.painter());
    if below {
        painter.hline(rect.left() + 14.0..=rect.right(), rect.top(), Stroke::new(1.0, white(14)));
    }
    let lit = near(ctx, &answer);
    glow(painter, rect.shrink(4.0), 9.0, 12, lit);
    focused(painter, rect.shrink(4.0), 9.0, &answer);
    mark(painter, rect.left_center() + vec2(at.0, 0.0));
    write(painter, rect.left_center() + vec2(at.1, 0.0), words, medium(14.0), rect.width() * 0.6, TEXT);
    let right = rect.right_center() - vec2(13.0, 0.0);
    match end {
        End::More => draw(painter, right - vec2(5.0, 0.0), Icon::Right, 14.0, 1.6, QUIET.lerp_to_gamma(TEXT, lit)),
        End::Pick(on, says) => {
            let there = motion::turn(ctx, paged(answer.id.with("on")), on, motion::QUICK);
            if there > 0.0 {
                draw(painter, right - vec2(7.0, 0.0), Icon::Tick, 17.0 * there, 1.9, BLUE);
            }
            write_to(painter, right - vec2(26.0, 0.0), says, medium(13.5), 160.0, AMBER);
        }
    }
    answer
}

/// A line that's dragged, from 0 to 100. True once it's let go, or changed with the keyboard.
pub fn slider(ui: &egui::Ui, rect: Rect, id: Id, says: &str, value: &mut u8) -> bool {
    slider_in(ui, rect, id, says, value, BLUE, true)
}

/// The same in another colour, or only to look at.
pub fn slider_in(ui: &egui::Ui, rect: Rect, id: Id, says: &str, value: &mut u8, colour: Color32, can: bool) -> bool {
    let answer = ui.interact(rect, id, if can { Sense::click_and_drag() } else { Sense::empty() });
    answer.widget_info(|| egui::WidgetInfo::slider(can, f64::from(*value), says));
    let (ctx, painter) = (ui.ctx(), ui.painter());
    const KNOB: f32 = 7.5;
    let (from, to) = (rect.left() + KNOB, rect.right() - KNOB);
    let was = *value;
    if (answer.dragged() || answer.is_pointer_button_down_on())
        && let Some(at) = answer.interact_pointer_pos()
    {
        *value = ((at.x - from) / (to - from) * 100.0).round().clamp(0.0, 100.0) as u8;
    }
    let mut done = answer.drag_stopped() || answer.clicked();
    if answer.has_focus() {
        // Otherwise the arrows go to the next thing on the page.
        ctx.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let steps = ctx.input(|i| i.key_pressed(Key::ArrowRight) as i16 - i.key_pressed(Key::ArrowLeft) as i16);
        *value = (i16::from(*value) + 5 * steps).clamp(0, 100) as u8;
        done |= steps != 0;
    }
    let held = motion::turn(ctx, id.with("held"), answer.is_pointer_button_down_on() || answer.dragged(), motion::QUICK);
    let part = if held > 0.0 || was != *value { f32::from(*value) / 100.0 } else { motion::follow(ctx, id.with("at"), f32::from(*value) / 100.0, motion::QUICK) };
    if held > 0.0 {
        motion::jump(ctx, id.with("at"), part);
    }
    let x = egui::lerp(from..=to, part);
    let track = Rect::from_min_max(pos2(rect.left(), rect.center().y - 2.5), pos2(rect.right(), rect.center().y + 2.5));
    painter.rect_filled(track, round(2.5), white(34));
    painter.rect_filled(track.with_max_x(x), round(2.5), colour);
    if answer.has_focus() {
        painter.circle_filled(pos2(x, rect.center().y), KNOB + 3.0, colour.gamma_multiply(0.5));
    }
    painter.circle_filled(pos2(x, rect.center().y), KNOB + 1.0 * held + 0.5 * near(ctx, &answer), Color32::WHITE);
    done
}
