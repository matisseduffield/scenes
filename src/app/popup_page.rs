//! The popup: a picture card for each scene, and the menu behind a right-click.

use super::*;

const PAD: f32 = 11.0;
const GAP: f32 = 9.0;
const CARD_HIGH: f32 = 92.0;
pub(super) const WHOLE_CARD: Vec2 = vec2(WIDTH - 2.0 * PAD, CARD_HIGH);
/// How big an app's logo is on a card.
pub(super) const LOGO: f32 = 20.0;
const CORNER: f32 = 13.0;
/// From a card's side to what's on it.
const IN: f32 = 16.0;
/// The middle of what's at the bottom of a card.
const FOOT: f32 = 66.0;
const NOTE: f32 = 36.0;
/// As many cards as are in view before they scroll.
const MANY: usize = 5;

const MARGIN: f32 = 8.0;
const OPTION: f32 = 40.0;

fn rolled() -> Id {
    Id::unique("cards scroll")
}

impl App {
    fn cards_high(many: usize) -> f32 {
        many as f32 * (CARD_HIGH + GAP) - GAP
    }

    /// The window's size, with room for the shadow.
    pub(super) fn whole(&self) -> Vec2 {
        let inside = match self.page {
            Page::Menu => (if notice::offer(&self.updates).is_some() { 5.0 } else { 4.0 }) * OPTION + 2.0 * MARGIN,
            Page::News => notice::PAGE,
            Page::Main => Self::cards_high(self.in_view()) + self.below(),
        };
        vec2(WIDTH, inside) + Vec2::splat(2.0 * ROOM)
    }

    /// What's under the cards, with the edge around all of it.
    fn below(&self) -> f32 {
        (if self.adrift() { NOTE + GAP } else { 0.0 }) + self.skipped.iter().map(|words| self.note(words).1 + GAP).sum::<f32>() + 2.0 * PAD
    }

    /// How many scenes are in view. With more, they scroll. On a low screen there's less room for them, or the last ones would be out of
    /// reach below its edge.
    pub(super) fn in_view(&self) -> usize {
        let free = self.high as f32 / self.ctx.pixels_per_point() - self.below();
        let fit = ((free + GAP) / (CARD_HIGH + GAP)).max(1.0) as usize;
        self.kept.scenes.len().min(MANY).min(fit)
    }

    /// There's a way back, but no scene that's on, and so no card for it: the first switch was cut short, or that scene was removed.
    fn adrift(&self) -> bool {
        self.has_way_back() && self.now.active.is_none()
    }

    fn has_way_back(&self) -> bool {
        self.now.back.is_some() || self.again.is_some()
    }

    pub(super) fn main(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let area = sheet.shrink(PAD);
        let (many, seen) = (self.kept.scenes.len(), self.in_view());
        let cards = area.with_max_y(area.top() + Self::cards_high(seen));
        let all = Self::cards_high(many);
        let ctx = ui.ctx().clone();
        let mut scroll = ctx.data(|d| d.get_temp::<f32>(rolled())).unwrap_or(0.0);
        let down = roll(ui, rolled().with("at"), &mut scroll, cards, all, CARD_HIGH + GAP);
        ctx.data_mut(|d| d.insert_temp(rolled(), scroll));
        let inner = if many > seen { part(ui, cards.expand(2.0)) } else { part(ui, ui.clip_rect()) };
        for (at, scene) in self.kept.scenes.clone().into_iter().enumerate() {
            let rect = Rect::from_min_size(cards.min + vec2(0.0, at as f32 * (CARD_HIGH + GAP) - down), vec2(cards.width(), CARD_HIGH));
            if rect.intersects(cards) {
                self.scene_card(&inner, rect, &scene);
            }
        }
        if many > seen {
            scroll_bar(ui.painter(), cards.expand2(vec2(7.0, 0.0)), all, down);
        }
        let mut below = cards.bottom() + GAP;
        if self.adrift() {
            self.back_row(ui, Rect::from_min_size(pos2(area.left(), below), vec2(area.width(), NOTE)));
            below += NOTE + GAP;
        }
        let there = motion::run(&ctx, notes(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH));
        let ui = &fade(ui, there);
        for words in &self.skipped {
            let (galley, high) = self.note(words);
            let rect = Rect::from_min_size(pos2(area.left(), below), vec2(area.width(), high));
            below += high + GAP;
            ui.painter().rect_filled(rect, round(10.0), CARD);
            draw(ui.painter(), rect.left_center() + vec2(19.0, 0.0), Icon::Alert, 16.0, 1.5, AMBER);
            let at = pos2(rect.left() + 36.0, motion::near(&ctx, rect.center().y - galley.size().y / 2.0));
            ui.painter().galley(at, galley, TEXT);
        }
    }

    /// Something that was left out, on as many lines as it takes, and how high its row is.
    fn note(&self, words: &str) -> (std::sync::Arc<egui::Galley>, f32) {
        let mut job = egui::text::LayoutJob::simple(words.to_owned(), medium(13.0), TEXT, WIDTH - 2.0 * PAD - 48.0);
        job.wrap.max_rows = 4;
        let galley = self.ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let one = galley.size().y / galley.rows.len().max(1) as f32;
        let high = (NOTE + galley.size().y - one).round();
        (galley, high)
    }

    /// The way back in a row of its own.
    fn back_row(&mut self, ui: &egui::Ui, rect: Rect) {
        let going = self.run.as_ref().filter(|run| run.id.is_none()).map(|run| run.step.as_ref().map_or_else(|| "Going back".into(), Step::says));
        let words = going.unwrap_or_else(|| if self.now.back.is_some() { "Go back to how it was" } else { "Try going back again" }.into());
        let can = self.run.is_none() && self.question.is_none();
        let answer = press(ui, rect, Id::unique("back row"), &words);
        let ink = if can { TEXT } else { QUIET };
        ui.painter().rect_filled(rect, round(10.0), CARD);
        if can {
            glow(ui.painter(), rect, 10.0, 18, near(ui.ctx(), &answer));
        }
        focused(ui.painter(), rect, 10.0, &answer);
        draw(ui.painter(), rect.left_center() + vec2(19.0, 0.0), Icon::Undo, 16.0, 1.5, ink);
        write(ui.painter(), rect.left_center() + vec2(36.0, 0.0), &words, medium(13.0), rect.width() - 48.0, ink);
        if answer.clicked() && can {
            self.go_back();
        }
    }

    fn scene_card(&mut self, ui: &egui::Ui, rect: Rect, scene: &Scene) {
        let ctx = ui.ctx();
        let answer = press(ui, rect, Id::unique(("card", &scene.id)), &scene.name);
        // While switching, only the one that's coming is marked.
        let active = self.now.active.as_ref() == Some(&scene.id) && self.run.is_none();
        let running = self.run.as_ref().filter(|run| run.id.as_ref() == Some(&scene.id)).map(|run| run.step.clone());
        let painter = ui.painter();
        let before = self.question.as_ref().filter(|q| q.id == scene.id).map(|q| q.apps.clone());
        let asks = before.is_some() || active && !self.still.is_empty();
        let top = pos2(rect.left() + IN, rect.top() + 26.0);
        let foot = pos2(rect.left() + IN, rect.top() + FOOT);

        // It comes a little closer when it's pointed at, and gives way when it's pressed. What's on it stays where it is.
        let can = self.run.is_none() && !asks;
        let lit = near(ctx, &answer) * motion::turn(ctx, answer.id.with("can"), can, motion::QUICK);
        let down = if can { pushed(ctx, &answer) } else { 0.0 };
        let grown = rect.expand(1.5 * lit - 2.5 * down);
        let alive = self.open && ctx.input(|i| i.focused) && (can && answer.hovered() && lately(ctx) || running.is_some());
        self.living(painter, grown, rect.size(), CORNER, &self.backdrop(scene), answer.id, alive);
        glow(painter, grown, CORNER, 16, lit);
        let busy = motion::turn(ctx, answer.id.with("busy"), running.is_some(), motion::SMOOTH);
        let hush = motion::turn(ctx, answer.id.with("asks"), asks, motion::SMOOTH);
        painter.rect_filled(grown, round(CORNER), Color32::from_black_alpha((82.0 * busy).max(120.0 * hush) as u8));

        // What's on the card fades in whenever it's something else.
        let what = if asks { 0 } else if running.is_some() { 1 } else if active && self.has_way_back() { 2 } else { 3 };
        let there = motion::fresh(ctx, answer.id.with("what"), (what, self.kept.details, scene.idle()), motion::SMOOTH);
        let title = motion::fresh(ctx, answer.id.with("title"), asks, motion::SMOOTH);
        let ui = &fade(ui, if asks { title } else { there });
        if asks {
            let wide = rect.width() - 2.0 * IN;
            if let Some(apps) = before {
                if let Some(yes) = self.question(ui, top, foot, wide, &apps, &format!("Close {}?", named(&apps)), ["Close", "Leave open"]) {
                    self.switch_with(&scene.id, if yes { Closing::Yes } else { Closing::No });
                }
            } else {
                let still = self.still.clone();
                let answers = if self.unasked { ["Close", "Leave open"] } else { ["Try again", "Leave it"] };
                match self.question(ui, top, foot, wide, &still, &self.still_words().unwrap_or_default(), answers) {
                    Some(true) => self.start(Job::Close(still)),
                    Some(false) => self.still.clear(),
                    None => {}
                }
            }
        } else {
            // On its own, the name stands in the middle.
            let alone = !self.kept.details && !scene.idle() && running.is_none() && !(active && self.has_way_back());
            let down = motion::follow(ctx, answer.id.with("name"), if alone { CARD_HIGH / 2.0 } else { 26.0 }, motion::SMOOTH);
            let top = pos2(top.x, rect.top() + down);
            let named = &{
                let mut named = painter.clone();
                named.multiply_opacity(title);
                named
            };
            let name = write(named, top, &scene.name, bold(17.0), rect.width() - 110.0, TEXT);
            let on = motion::turn(ctx, answer.id.with("on"), active, motion::SMOOTH);
            if on > 0.0 {
                named.circle_filled(pos2(name.right() + 12.0, name.center().y + 0.5), 4.0 * on, GREEN);
                if let Some((_, end)) = self.now.ends().filter(|(id, _)| *id == scene.id) {
                    let left = name.right() + 24.0;
                    write(named, pos2(left, name.center().y + 0.5), &format!("until {}", scene::At::words(end.rem_euclid(1440) as u16)), medium(13.0), rect.right() - IN - left, QUIET.lerp_to_gamma(TEXT, 0.5).gamma_multiply(on));
                } else if let Some((_, app)) = self.now.goes_with().filter(|(id, _)| *id == scene.id) {
                    // Its logo, as a name would run into the picture.
                    let app = app.clone();
                    let (ink, y) = (QUIET.lerp_to_gamma(TEXT, 0.5).gamma_multiply(on), name.center().y + 0.5);
                    let left = name.right() + 24.0;
                    let room = rect.right() - IN - left;
                    let until = write(named, pos2(left, y), "until", medium(13.0), room, ink);
                    self.logo(named, pos2(until.right() + 15.0, y), 18.0, &app, on);
                    write(named, pos2(until.right() + 30.0, y), "closes", medium(13.0), room - 30.0 - until.width(), ink);
                }
            }
            if let Some(step) = running {
                self.progress(ui, rect, step);
            } else if let Some(words) = self.back_says().filter(|_| active) {
                let back = Rect::from_min_size(foot - vec2(0.0, 14.0), vec2(button_width(ui, &words, true), 28.0));
                if button(ui, back, Id::unique("back"), &words, Some(Icon::Undo), Kind::Main, true) {
                    self.go_back();
                }
            } else if scene.idle() {
                draw(ui.painter(), foot + vec2(8.0, 0.0), Icon::Plus, 15.0, 1.8, TEXT);
                write(ui.painter(), foot + vec2(23.0, 0.0), "Choose what it does", medium(13.5), rect.width() - 2.0 * IN - 23.0, TEXT);
            } else if self.kept.details {
                self.contents(ui.painter(), foot, rect.right() - IN, scene);
            }
        }
        let edge = motion::turn(ctx, answer.id.with("edge"), active || what == 1 || asks, motion::SMOOTH);
        if edge > 0.0 {
            // It closes in on the card from just inside.
            painter.rect_stroke(grown.shrink(4.0 * (1.0 - edge)), round(CORNER), Stroke::new(2.0, Color32::from_rgb(0xF5, 0xF6, 0xF7).gamma_multiply(edge)), egui::StrokeKind::Inside);
        }
        focused(painter, rect.expand(3.0), CORNER + 3.0, &answer);
        if answer.clicked() && self.run.is_none() && !asks {
            // One that does nothing yet is only worth a look at its page. The one that's on may still be meant, for its way back.
            if scene.idle() { self.open_settings(settings::Section::Scene(scene.id.clone())) } else { self.switch_to(&scene.id) }
        }
    }

    /// What a scene does, as small drawings in a row.
    fn contents(&mut self, painter: &Painter, start: Pos2, end: f32, scene: &Scene) {
        const APART: f32 = 8.0;
        const BREAK: f32 = 11.0;
        let mut x = start.x;
        let y = start.y;
        let divide = |x: &mut f32| {
            *x += BREAK - APART;
            painter.vline(motion::near(painter.ctx(), *x) + 0.5, y - 8.0..=y + 8.0, Stroke::new(1.0, white(70)));
            *x += BREAK + 1.0;
        };
        if scene.sound {
            speaker_sketch(painter, pos2(x + 9.0, y), scene.speaker, 17.0, 1.6, TEXT);
            x += 18.0 + APART + 2.0;
        }
        if scene.display {
            screens_sketch(painter, pos2(x + 14.0, y), scene.screens, 16.0, 1.5, TEXT);
            x += 28.0 + APART;
        }
        // Both lists have to fit, the first one first. What's left over is a number.
        let room = |x: f32| (((end - x + APART) / (LOGO + APART)).floor().max(0.0)) as usize;
        for (list, closes) in [(&scene.opens, false), (&scene.closes, true)] {
            if list.is_empty() || room(x) < 2 {
                continue;
            }
            if x > start.x {
                divide(&mut x);
            }
            let keep = if !closes && !scene.closes.is_empty() { 2 } else { 0 };
            let fits = room(x).saturating_sub(keep).max(1);
            let shown = if list.len() <= fits { list.len() } else { fits - 1 };
            for app in &list[..shown] {
                let middle = pos2(x + LOGO / 2.0, y);
                self.logo(painter, middle, LOGO, app, if closes { 0.55 } else { 1.0 });
                if closes {
                    let at = middle + vec2(8.0, 7.0);
                    painter.circle_filled(at, 5.0, TEXT);
                    draw(painter, at, Icon::Cross, 8.5, 2.6, look::PANEL);
                }
                x += LOGO + APART;
            }
            if shown < list.len() {
                x = write(painter, pos2(x, y), &format!("+{}", list.len() - shown), bold(12.5), 40.0, TEXT).right() + APART;
            }
        }
    }

    fn progress(&self, ui: &egui::Ui, rect: Rect, step: Option<Step>) {
        let part = step.as_ref().map_or(0, Step::part);
        let words = step.map_or_else(|| "Switching".into(), |step| step.says());
        let y = rect.top() + 55.0;
        if self.open {
            spinner(ui, pos2(rect.left() + IN + 7.0, y), 16.0, TEXT);
        }
        changing(ui.painter(), step_words(), &words, |painter, words| {
            write(painter, pos2(rect.left() + IN + 23.0, y), words, medium(13.0), rect.width() - 2.0 * IN - 23.0, TEXT);
        });
        const APART: f32 = 5.0;
        let wide = (rect.width() - 2.0 * IN - 2.0 * APART) / 3.0;
        let far = motion::follow(ui.ctx(), progress(), part as f32 + 0.6, 0.4);
        for at in 0..3 {
            let bar = Rect::from_min_size(pos2(rect.left() + IN + at as f32 * (wide + APART), rect.bottom() - 18.0), vec2(wide, 4.0));
            ui.painter().rect_filled(bar, round(2.0), white(60));
            let full = (far - at as f32).clamp(0.0, 1.0);
            if full > 0.02 {
                ui.painter().rect_filled(bar.with_max_x(bar.left() + (wide * full).max(4.0)), round(2.0), TEXT);
            }
        }
    }

    /// Someone has to say what happens to these. Gives back the answer once there is one.
    pub(super) fn question(&mut self, ui: &egui::Ui, top: Pos2, foot: Pos2, wide: f32, apps: &[scene::App], words: &str, answers: [&str; 2]) -> Option<bool> {
        let mut x = top.x;
        for app in apps.iter().take(2) {
            self.logo(ui.painter(), pos2(x + LOGO / 2.0, top.y), LOGO, app, 1.0);
            x += 26.0;
        }
        write(ui.painter(), pos2(x + 3.0, top.y), words, bold(14.0), wide - (x - top.x), TEXT);
        let mut left = foot.x;
        let mut answer = None;
        for (at, words) in answers.into_iter().enumerate() {
            let rect = Rect::from_min_size(pos2(left, foot.y - 14.0), vec2(button_width(ui, words, false), 28.0));
            left = rect.right() + 8.0;
            if button(ui, rect, Id::unique(("answer", at)), words, None, if at == 0 { Kind::Main } else { Kind::Quiet }, true) {
                answer = Some(at == 0);
            }
        }
        answer
    }

    pub(super) fn menu(&mut self, ui: &mut egui::Ui, sheet: Rect) {
        let offer = notice::offer(&self.updates);
        let first = offer.iter().map(|words| (0, (Icon::Get, BLUE, words.as_str(), None)));
        let rest = [(Icon::Sliders, ORANGE, "Settings", None), (Icon::Plus, VIOLET, "New scene", None), (Icon::Windows, LEAF, "Start with Windows", Some(self.along)), (Icon::Power, RED, "Quit Scenes", None)];
        for (at, (what, (icon, colour, words, on))) in first.chain((1..).zip(rest)).enumerate() {
            let rect = Rect::from_min_size(sheet.min + vec2(MARGIN, MARGIN + at as f32 * OPTION), vec2(WIDTH - 2.0 * MARGIN, OPTION));
            let answer = press(ui, rect, Id::unique(("choice", what)), words);
            glow(ui.painter(), rect, 10.0, 18, near(ui.ctx(), &answer));
            focused(ui.painter(), rect, 10.0, &answer);
            badge(ui.painter(), rect.left_center() + vec2(23.0, 0.0), icon, colour, 26.0);
            write(ui.painter(), rect.left_center() + vec2(48.0, 0.0), words, bold(14.5), 180.0, TEXT);
            if let Some(on) = on {
                toggle(ui, rect.right_center() - vec2(27.0, 0.0), answer.id, on);
            }
            if answer.clicked() {
                match what {
                    0 => {
                        self.updates.get();
                        self.page = Page::News;
                        platform::left_menu();
                    }
                    1 => {
                        let scene = self.now.active.clone().filter(|id| self.kept.scene(id).is_some()).unwrap_or_else(|| self.kept.scenes[0].id.clone());
                        self.open_settings(settings::Section::Scene(scene));
                    }
                    2 => {
                        self.open_settings(settings::Section::Scene(self.kept.scenes[0].id.clone()));
                        self.new_scene();
                    }
                    3 => self.flip_along(),
                    _ => self.quit(),
                }
            }
        }
    }
}
