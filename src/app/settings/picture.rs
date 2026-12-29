//! What a scene looks like: the page where its picture is chosen, and taking in someone's own. `scenes::backdrop` has the rest.

use super::*;
use scenes::{
    backdrop::{self, Backdrop, Colours, Drawing, Frame, Own},
    system::Ask,
};

const TOP: f32 = 56.0;
/// The picture as large as the page has room for, in the shape of a card.
const HIGH: f32 = 205.0;
const TILE: Vec2 = vec2(66.0, 46.0);
const APART: f32 = 10.0;
/// As many as fit next to each other.
const ACROSS: usize = 7;
/// Where the tiles begin.
const LABEL: f32 = 92.0;

/// Where the pointer and the picture were when it was taken hold of.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    from: Pos2,
    frame: Frame,
}

fn dragging() -> Id {
    Id::unique("drag the picture")
}

impl App {
    /// Opens the page for what a scene looks like.
    pub(in crate::app) fn dress(&mut self) {
        self.keep_typed();
        let ctx = self.ctx.clone();
        if let Some(settings) = &mut self.settings {
            (settings.dressing, settings.sure) = (true, false);
            settings.dressed += 1;
            settings.left_at = settings.scroll;
            settings.turn(&ctx);
        }
    }

    /// For something on this page, new each time it's opened.
    fn here(&self, what: &str) -> Id {
        Id::unique((what, &self.settings.as_ref().map(|s| s.dressed)))
    }

    pub(super) fn dress_page(&mut self, ui: &mut egui::Ui, room: Rect, scene: &Scene) {
        let ctx = ui.ctx().clone();
        let left = room.left() + EDGE;
        if icon_button(ui, pos2(left + 6.0, 28.0), 30.0, Icon::Left, "Back").clicked() {
            self.step_back();
            return;
        }
        write(ui.painter(), pos2(left + 30.0, 28.0), &format!("{} picture", scene.name), bold(20.0), 400.0, TEXT);
        let wide = room.width() - 2.0 * EDGE;
        let view = self.backdrop(scene);
        self.preview(ui, Rect::from_min_size(pos2(left, room.top() + TOP), vec2(wide, HIGH)), scene, &view);

        let own = matches!(view, Backdrop::Own(..));
        let lines = (self.kept.pictures.len().min(backdrop::MOST) + 1).div_ceil(ACROSS) as f32;
        let tall = |lines: f32| lines * (TILE.y + APART) + 2.0 * 15.0 - APART;
        let yours = motion::follow(&ctx, self.here("yours high"), tall(lines), motion::SMOOTH);
        let below = room.top() + TOP + HIGH + 14.0;
        let sheet = Rect::from_min_size(pos2(left, below), vec2(wide, yours + tall(1.0) + 56.0));
        card(ui.painter(), sheet);
        let row = |top: f32, high: f32| Rect::from_min_size(pos2(sheet.left(), sheet.top() + top), vec2(wide, high));
        let label = |rect: Rect, words: &str, line: bool| {
            if line {
                ui.painter().hline(rect.left() + 16.0..=rect.right() - 16.0, rect.top(), Stroke::new(1.0, white(14)));
            }
            write(ui.painter(), pos2(rect.left() + 18.0, rect.center().y), words, medium(14.0), LABEL - 24.0, TEXT);
        };
        let place = |rect: Rect, at: usize| Rect::from_min_size(rect.min + vec2(LABEL + (at % ACROSS) as f32 * (TILE.x + APART), 15.0 + (at / ACROSS) as f32 * (TILE.y + APART)), TILE);

        let first = row(0.0, yours);
        label(first.with_max_y(first.top() + tall(1.0)), "Yours", false);
        let inner = &part(ui, first);
        self.yours(inner, &|at| place(first, at), scene, &view, first.right() - 16.0);

        let second = row(yours, tall(1.0));
        label(second, "Drawn", true);
        let colours = if let Backdrop::Drawn(_, colours) = view { colours } else { usual(scene.look).1 };
        for (at, drawing) in Drawing::ALL.into_iter().enumerate() {
            let on = matches!(view, Backdrop::Drawn(now, _) if now == drawing);
            let tile = place(second, at);
            // From an own picture, each comes in the colours it's best in.
            let shown = Backdrop::Drawn(drawing, if own { natural(drawing) } else { colours });
            if self.tile(ui, tile, Id::unique(("drawing", drawing)), &format!("{drawing:?}"), &shown, on) {
                self.change(&scene.id, |s| s.wear(shown));
            }
        }

        // An own picture has a size there, and a drawing has colours.
        let third = row(yours + tall(1.0), 56.0);
        let there = motion::fresh(&ctx, self.here("third line"), own, motion::SMOOTH);
        label(third, "", true);
        let ui = &fade(ui, there);
        write(ui.painter(), pos2(third.left() + 18.0, third.center().y), if own { "Zoom" } else { "Colour" }, medium(14.0), LABEL - 24.0, TEXT);
        if let Backdrop::Own(id, frame) = &view {
            let mut value = ((frame.zoom - 100) / 2) as u8;
            let bar = Rect::from_min_max(pos2(third.left() + LABEL, third.center().y - 11.0), pos2(third.right() - 24.0, third.center().y + 11.0));
            let was = value;
            let done = slider(ui, bar, Id::unique("zoom"), "Zoom", &mut value);
            if value != was {
                self.frame_it(&scene.id, id, Frame { zoom: 100 + 2 * u16::from(value), ..*frame });
            }
            if done {
                self.keep();
            }
        } else if let Backdrop::Drawn(drawing, now) = view {
            for (at, colours) in Colours::ALL.into_iter().enumerate() {
                let middle = pos2(third.left() + LABEL + 14.0 + at as f32 * 61.75, third.center().y);
                let answer = press(ui, Rect::from_center_size(middle, Vec2::splat(36.0)), Id::unique(("colours", colours)), &format!("{colours:?}"));
                let on = motion::turn(&ctx, answer.id.with("on"), now == colours, motion::QUICK);
                let lit = near(&ctx, &answer);
                let radius = 13.0 + lit - 1.5 * pushed(&ctx, &answer);
                let [top, low] = scenes::scenery::sample(colours).map(|[r, g, b]| Color32::from_rgb(r, g, b));
                two_tone(ui.painter(), middle, radius, top, low);
                if on > 0.0 {
                    ui.painter().circle_stroke(middle, 13.0 + 4.0 * on, Stroke::new(2.0, TEXT.gamma_multiply(on)));
                }
                focused(ui.painter(), Rect::from_center_size(middle, Vec2::splat(38.0)), 19.0, &answer);
                if answer.clicked() {
                    self.change(&scene.id, |s| s.wear(Backdrop::Drawn(drawing, colours)));
                }
            }
        }
    }

    /// Large, with the name as it's on the card. An own picture can be moved in it.
    fn preview(&mut self, ui: &egui::Ui, rect: Rect, scene: &Scene, view: &Backdrop) {
        let ctx = ui.ctx().clone();
        let own = if let Backdrop::Own(id, frame) = view { Some((id.clone(), *frame)) } else { None };
        let answer = ui.interact(rect, dragging(), if own.is_some() { Sense::click_and_drag() } else { Sense::hover() });
        answer.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Picture"));
        // One picture turns into the other without going dark in between.
        let which = match view {
            Backdrop::Own(id, _) => Backdrop::Own(id.clone(), Frame::default()),
            drawn => drawn.clone(),
        };
        let there = motion::fresh(&ctx, self.here("preview"), &which, motion::SMOOTH);
        let last = self.here("previews");
        let before = ctx.data_mut(|d| {
            let (now, was) = d.get_temp::<(Backdrop, Backdrop)>(last).unwrap_or_else(|| (view.clone(), view.clone()));
            let same = match (&now, view) {
                (Backdrop::Own(a, _), Backdrop::Own(b, _)) => a == b,
                (a, b) => a == b,
            };
            let pair = (view.clone(), if same { was } else { now });
            d.insert_temp(last, pair.clone());
            pair.1
        });
        if there < 1.0 {
            self.view(ui.painter(), rect, 16.0, &before, true);
        }
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(there);
        let alive = own.is_none() && self.open && ui.input(|i| i.focused) && answer.hovered();
        self.living(&painter, rect, rect.size(), 16.0, view, Id::unique("preview life"), alive);
        write(ui.painter(), pos2(rect.left() + 34.0, rect.top() + 56.0), &scene.name, bold(34.0), rect.width() * 0.6, TEXT);

        let Some((id, frame)) = own else { return };
        let held = self.settings.as_ref().and_then(|s| s.held);
        if answer.hovered() || held.is_some() {
            ctx.set_cursor_icon(if held.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        let hint = motion::turn(&ctx, Id::unique("drag hint"), held.is_none(), motion::QUICK);
        if hint > 0.0 {
            let mut painter = ui.painter().clone();
            painter.multiply_opacity(hint);
            let long = layout(&painter, "Drag to move", medium(12.5), 200.0, TEXT).size().x;
            let pill = Rect::from_min_max(rect.max - vec2(long + 24.0 + 12.0, 26.0 + 12.0), rect.max - vec2(12.0, 12.0));
            painter.rect_filled(pill, round(13.0), Color32::from_black_alpha(110));
            write_mid(&painter, pill.center(), "Drag to move", medium(12.5), 200.0, TEXT);
        }
        if answer.drag_started()
            && let Some(from) = ctx.input(|i| i.pointer.press_origin())
            && let Some(settings) = &mut self.settings
        {
            settings.held = Some(Held { from, frame });
        }
        if let (Some(held), Some(at)) = (self.settings.as_ref().and_then(|s| s.held), answer.interact_pointer_pos())
            && answer.dragged()
            && let Some(size) = self.photo(&id).map(|photo| vec2(photo.width() as f32, photo.height() as f32))
        {
            let part = held.frame.part((size.x, size.y), rect.width() / rect.height());
            let scale = rect.width() / part[2];
            let moved = at - held.from;
            // As far as the pointer went, if there's anything more of it on that side.
            let to = |was: u16, moved: f32, over: f32| if over * scale < 1.0 { was } else { (f32::from(was) - moved / (over * scale) * 1000.0).round().clamp(0.0, 1000.0) as u16 };
            let frame = Frame { x: to(held.frame.x, moved.x, size.x - part[2]), y: to(held.frame.y, moved.y, size.y - part[3]), ..frame };
            self.frame_it(&scene.id, &id, frame);
        }
        if held.is_some() && !answer.dragged() {
            if let Some(settings) = &mut self.settings {
                settings.held = None;
            }
            self.keep();
        }
        let wheel = if answer.hovered() { ctx.input(|i| i.smooth_scroll_delta().y) } else { 0.0 };
        if wheel != 0.0 {
            let zoom = (f32::from(frame.zoom) * (1.0 + wheel * 0.003)).round().clamp(100.0, f32::from(Frame::MOST)) as u16;
            self.frame_it(&scene.id, &id, Frame { zoom, ..frame });
            if let Some(settings) = &mut self.settings {
                settings.unkept = true;
            }
        } else if self.settings.as_mut().is_some_and(|s| std::mem::take(&mut s.unkept)) {
            self.keep();
        }
    }

    /// Only seen for now. It's kept once it's let go.
    fn frame_it(&mut self, scene: &str, id: &str, frame: Frame) {
        if let Some(scene) = self.kept.scenes.iter_mut().find(|s| s.id == scene) {
            scene.wear(Backdrop::Own(id.into(), frame));
        }
    }

    /// The place to add one, and those that were added.
    fn yours(&mut self, ui: &egui::Ui, place: &dyn Fn(usize) -> Rect, scene: &Scene, view: &Backdrop, right: f32) {
        let ctx = ui.ctx().clone();
        let add = place(0);
        let answer = press(ui, add, Id::unique("add picture"), "Add your own picture");
        let lit = near(&ctx, &answer);
        glow(ui.painter(), add, 9.0, 18, lit);
        dashed(ui.painter(), add, 9.0, white((90.0 + 90.0 * lit) as u8));
        if self.settings.as_ref().is_some_and(|s| s.coming > 0) {
            spinner(ui, add.center(), 18.0, TEXT);
        } else {
            draw(ui.painter(), add.center(), Icon::Plus, 16.0 - 1.6 * pushed(&ctx, &answer), 1.8, QUIET.lerp_to_gamma(TEXT, lit));
        }
        focused(ui.painter(), add.expand(3.0), 12.0, &answer);
        if answer.clicked() {
            let id = scene.id.clone();
            self.coming(1);
            self.ask(move |pc, tell| tell(Found::Picture(id, pc.ask_file(Ask::Picture).map(|path| Own::from_file(&path)))));
        }
        if self.kept.pictures.is_empty() {
            let left = add.right() + 16.0;
            write(ui.painter(), pos2(left, add.center().y), "Choose a picture, drop one here or paste it", medium(13.5), right - left, QUIET);
        }
        for (at, own) in self.kept.pictures.clone().into_iter().take(backdrop::MOST).enumerate() {
            let id = Id::unique(("own", &own.id));
            let spot = place(at + 1);
            let tile = Rect::from_min_size(pos2(motion::follow(&ctx, id.with("x"), spot.left(), motion::QUICK), spot.top()), TILE);
            let frame = if let Backdrop::Own(now, frame) = view && *now == own.id { Some(*frame) } else { None };
            let shown = Backdrop::Own(own.id.clone(), Frame::default());
            let fresh = &fade(ui, new_here(&ctx, id));
            let clicked = self.tile(fresh, tile, id, "Your picture", &shown, frame.is_some());
            // A small cross on its corner, once the pointer is near.
            let corner = Rect::from_center_size(tile.right_top() + vec2(-3.0, 3.0), Vec2::splat(20.0));
            let cross = press(ui, corner, id.with("remove"), "Remove picture");
            let near_it = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|at| tile.expand(6.0).contains(at)) || cross.has_focus();
            let seen = motion::turn(&ctx, id.with("cross"), near_it, motion::QUICK);
            if seen > 0.0 {
                ui.painter().circle_filled(corner.center(), 9.0 * seen, Color32::from_rgb(0x3A, 0x3E, 0x42).lerp_to_gamma(RED, near(&ctx, &cross)));
                draw(ui.painter(), corner.center(), Icon::Cross, 9.0 * seen, 1.8, TEXT);
            }
            if cross.clicked() {
                self.drop_picture(&own.id);
            } else if clicked && frame.is_none() {
                self.change(&scene.id, |s| s.wear(shown));
            }
        }
    }

    /// One picture to choose. True if it's pressed.
    fn tile(&mut self, ui: &egui::Ui, tile: Rect, id: Id, says: &str, view: &Backdrop, chosen: bool) -> bool {
        let ctx = ui.ctx();
        let answer = press(ui, tile, id, says);
        let on = motion::turn(ctx, id.with("on"), chosen, motion::QUICK);
        let lit = near(ctx, &answer);
        let grown = tile.expand(1.5 * lit - 2.0 * pushed(ctx, &answer));
        self.view_of(ui.painter(), grown, TILE, 9.0, view, false);
        if on > 0.0 {
            ui.painter().rect_stroke(tile.expand(1.0 + 3.0 * on), round(12.0), Stroke::new(2.0, TEXT.gamma_multiply(on)), egui::StrokeKind::Inside);
        }
        focused(ui.painter(), tile.expand(4.0), 13.0, &answer);
        answer.clicked()
    }

    /// Takes one away. The scenes that show it have their drawing again, until that's undone.
    fn drop_picture(&mut self, id: &str) {
        let Some(at) = self.kept.pictures.iter().position(|own| own.id == id) else { return };
        let own = self.kept.pictures.remove(at);
        let mut wore = Vec::new();
        for scene in self.kept.scenes.iter_mut().filter(|s| s.own() == Some(id)) {
            wore.extend(scene.view.take().map(|view| (scene.id.clone(), view)));
        }
        self.keep();
        self.toast = Some(Toast::new("Picture removed").with(Undo::Picture(at, own, wore)));
    }

    pub(in crate::app) fn picture_back(&mut self, at: usize, own: Own, wore: Vec<(String, Backdrop)>) {
        motion::begin(&self.ctx, Id::unique(("own", &own.id)).with("new"));
        if !self.kept.pictures.iter().any(|known| known.id == own.id) {
            self.kept.pictures.insert(at.min(self.kept.pictures.len()), own);
        }
        for (id, view) in wore {
            // Unless it has got another one since.
            if let Some(scene) = self.kept.scenes.iter_mut().find(|s| s.id == id && s.view.is_none()) {
                scene.view = Some(view);
            }
        }
        self.keep();
    }

    // ------------------------------------------------------------ taking one in

    fn coming(&mut self, more: isize) {
        if let Some(settings) = &mut self.settings {
            settings.coming = settings.coming.saturating_add_signed(more);
        }
    }

    /// Dropped on the window or pasted, while a scene's page is open.
    pub(super) fn take_dropped(&mut self, ui: &egui::Ui, room: Rect) {
        let ctx = ui.ctx().clone();
        let Some((id, dressing, busy)) = self.settings.as_ref().and_then(|s| if let Section::Scene(id) = &s.section { Some((id.clone(), s.dressing, s.picking.is_some() || s.choosing.is_some())) } else { None }) else { return };
        let (over, dropped, pasted) = ctx.input(|i| {
            let pasted = i.events.iter().find_map(|event| if let egui::Event::PasteImage(picture) = event { Some(picture.clone()) } else { None });
            (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.clone(), pasted)
        });
        let over = motion::turn(&ctx, Id::unique("dropping"), over && !busy, motion::QUICK);
        if over > 0.0 {
            let mut painter = ui.painter().clone();
            painter.multiply_opacity(over);
            painter.rect_filled(room, 0.0, Color32::from_black_alpha(225));
            let inner = room.with_min_y(room.top() + 32.0).shrink(24.0 + 6.0 * (1.0 - over));
            dashed(&painter, inner, 16.0, TEXT);
            draw(&painter, inner.center() - vec2(0.0, 26.0), Icon::Picture, 44.0, 0.9, TEXT);
            write_mid(&painter, inner.center() + vec2(0.0, 22.0), "Drop it for this scene", bold(17.0), 400.0, TEXT);
        }
        if busy {
            return;
        }
        if let Some(picture) = pasted.filter(|_| dressing) {
            self.coming(1);
            let id = id.clone();
            self.ask(move |_, tell| {
                let [wide, high] = picture.resolution();
                let dots = picture.pixels().iter().flat_map(|dot| dot.to_srgba_unmultiplied()).collect();
                let own = image::RgbaImage::from_raw(wide as u32, high as u32, dots).ok_or_else(|| "That picture couldn’t be opened".to_owned());
                tell(Found::Picture(id, Some(own.and_then(|picture| Own::drawn(picture.into())))));
            });
        }
        // Several at once are all added, and the first one is shown.
        let many = dropped.len().min(backdrop::MOST);
        if many > 0 {
            self.coming(1);
            self.ask(move |_, tell| {
                for file in dropped.iter().take(many).rev() {
                    let own = if file.path().is_file() { Own::from_file(file.path()) } else { file.bytes().map_err(|_| "That picture couldn’t be opened".to_owned()).and_then(|bytes| Own::make(&bytes)) };
                    tell(Found::Picture(id.clone(), Some(own)));
                }
            });
        }
    }

    /// One is ready, or it couldn't be read, or nothing was picked.
    pub(in crate::app) fn picture_came(&mut self, scene: &str, own: Option<Result<Own, String>>) {
        self.coming(-1);
        let own = match own {
            None => return,
            Some(Err(why)) => return self.say(why),
            Some(Ok(own)) => own,
        };
        let known = self.kept.pictures.iter().any(|one| one.id == own.id);
        if !known {
            self.kept.make_room();
            if self.kept.pictures.len() >= backdrop::MOST {
                return self.say("That’s all there’s room for. Remove one first");
            }
            motion::begin(&self.ctx, Id::unique(("own", &own.id)).with("new"));
        }
        let view = Backdrop::Own(own.id.clone(), Frame::default());
        if !known {
            self.kept.pictures.insert(0, own);
        }
        if self.kept.scene(scene).is_some_and(|s| s.own() != view_id(&view)) {
            self.change(scene, |s| s.wear(view));
        } else {
            self.keep();
        }
    }
}

fn view_id(view: &Backdrop) -> Option<&str> {
    if let Backdrop::Own(id, _) = view { Some(id) } else { None }
}

fn usual(look: Look) -> (Drawing, Colours) {
    if let Backdrop::Drawn(drawing, colours) = look.into() { (drawing, colours) } else { (Drawing::Sun, Colours::Dawn) }
}

/// The colours a drawing is best in.
fn natural(drawing: Drawing) -> Colours {
    match drawing {
        Drawing::Planet => Colours::Violet,
        Drawing::Clouds => Colours::Sky,
        Drawing::Sun => Colours::Dawn,
        Drawing::Moon => Colours::Midnight,
        Drawing::Sea => Colours::Rose,
        Drawing::Peaks => Colours::Ice,
        Drawing::City => Colours::Violet,
    }
}

/// A round sample, its sky above its hills.
fn two_tone(painter: &Painter, middle: Pos2, radius: f32, top: Color32, low: Color32) {
    painter.circle_filled(middle, radius, top);
    let points: Vec<Pos2> = (0..=32).map(|i| (i as f32 / 32.0 * 0.86 + 0.07) * std::f32::consts::PI).map(|turn| middle + vec2(turn.cos(), turn.sin()) * radius).collect();
    painter.add(egui::Shape::convex_polygon(points, low, Stroke::NONE));
}
