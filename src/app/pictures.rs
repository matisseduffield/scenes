//! Pictures of the popup without a window: the triangles a frame is made of, filled in by hand the way the graphics card does it.
//!
//! `SCENES_PICTURES=<folder> cargo test pictures -- --ignored` puts one of each scene in that folder. Everything in them is made up.

use super::tests::Screen;
use super::*;
use eframe::{
    egui::{ClippedPrimitive, ImageData, Mesh, TextureId, epaint::Primitive, epaint::textures::TexturesDelta},
    epaint::ClippedShape,
};

/// What the last frame drew, and the pictures and letters it was drawn with.
#[derive(Default)]
pub struct Paper {
    textures: HashMap<TextureId, ([usize; 2], Vec<Color32>)>,
    pub shapes: Vec<ClippedShape>,
}

impl Paper {
    pub fn take(&mut self, mut delta: TexturesDelta, shapes: Vec<ClippedShape>) {
        for (id, changes) in delta.set.drain() {
            for change in changes {
                let ImageData::Color(image) = change.image;
                let Some([left, top]) = change.pos else {
                    self.textures.insert(id, (image.resolution(), image.pixels().to_vec()));
                    continue;
                };
                let (size, dots) = self.textures.get_mut(&id).expect("a part of a texture that isn't there");
                for (y, line) in image.pixels().chunks_exact(image.resolution()[0]).enumerate() {
                    let start = (top + y) * size[0] + left;
                    dots[start..start + line.len()].copy_from_slice(line);
                }
            }
        }
        for id in delta.free.drain() {
            self.textures.remove(&id);
        }
        self.shapes = shapes;
    }

    pub fn many(&self) -> usize {
        self.textures.len()
    }

    pub fn count(&self) -> usize {
        self.shapes.len()
    }

    /// This many points of the frame from the top left, `scale` dots to a point, on a plain colour.
    pub fn draw(&self, ctx: &egui::Context, size: Vec2, scale: f32, back: Color32) -> image::RgbaImage {
        let wide = (size * scale).round();
        let mut out = Sheet { wide: wide.x as usize, high: wide.y as usize, dots: vec![floats(back); wide.x as usize * wide.y as usize] };
        for ClippedPrimitive { clip_rect, primitive } in ctx.tessellate(self.shapes.clone(), scale) {
            let Primitive::Mesh(mesh) = primitive else { continue };
            let clip = Rect::from_min_max((clip_rect.min.to_vec2() * scale).round().to_pos2(), (clip_rect.max.to_vec2() * scale).round().to_pos2());
            out.fill(&mesh, clip, scale, &self.textures[&mesh.texture_id]);
        }
        image::RgbaImage::from_fn(out.wide as u32, out.high as u32, |x, y| image::Rgba(out.dots[y as usize * out.wide + x as usize].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)))
    }
}

fn floats(colour: Color32) -> [f32; 4] {
    colour.to_array().map(|c| f32::from(c) / 255.0)
}

struct Sheet {
    wide: usize,
    high: usize,
    dots: Vec<[f32; 4]>,
}

impl Sheet {
    fn fill(&mut self, mesh: &Mesh, clip: Rect, scale: f32, texture: &([usize; 2], Vec<Color32>)) {
        let clip = clip.intersect(Rect::from_min_size(Pos2::ZERO, vec2(self.wide as f32, self.high as f32)));
        for three in mesh.indices.chunks_exact(3) {
            let mut corners = [0, 1, 2].map(|i| &mesh.vertices[three[i] as usize]);
            let mut at = corners.map(|corner| corner.pos * scale);
            let cross = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
            let mut area = cross(at[0], at[1], at[2]);
            if area == 0.0 {
                continue;
            }
            if area < 0.0 {
                corners.swap(1, 2);
                at.swap(1, 2);
                area = -area;
            }
            let colours = corners.map(|corner| floats(corner.color));
            let around = Rect::from_points(&at).intersect(clip);
            if !around.is_positive() {
                continue;
            }
            for y in around.top().floor() as usize..(around.bottom().ceil() as usize).min(self.high) {
                for x in around.left().floor() as usize..(around.right().ceil() as usize).min(self.wide) {
                    let middle = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    if !clip.contains(middle) {
                        continue;
                    }
                    // How much each corner counts. A dot right on the edge of two triangles belongs to only one of them.
                    let part = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| {
                        let (way, much) = (at[b] - at[a], cross(at[a], at[b], middle));
                        let mine = way.y < 0.0 || (way.y == 0.0 && way.x > 0.0);
                        if much > 0.0 || (much == 0.0 && mine) { much / area } else { -1.0 }
                    });
                    if part.iter().any(|part| *part < 0.0) {
                        continue;
                    }
                    let mix = |of: [f32; 3]| of[0] * part[0] + of[1] * part[1] + of[2] * part[2];
                    let dot = looked_up(texture, mix(corners.map(|c| c.uv.x)), mix(corners.map(|c| c.uv.y)));
                    let ink: [f32; 4] = std::array::from_fn(|i| dot[i] * mix([colours[0][i], colours[1][i], colours[2][i]]));
                    let under = &mut self.dots[y * self.wide + x];
                    *under = std::array::from_fn(|i| ink[i] + under[i] * (1.0 - ink[3]));
                }
            }
        }
    }
}

/// Between the four nearest dots of a texture.
fn looked_up((size, dots): &([usize; 2], Vec<Color32>), u: f32, v: f32) -> [f32; 4] {
    let (x, y) = (u * size[0] as f32 - 0.5, v * size[1] as f32 - 0.5);
    let dot = |x: f32, y: f32| floats(dots[(y.max(0.0) as usize).min(size[1] - 1) * size[0] + (x.max(0.0) as usize).min(size[0] - 1)]);
    let (left, top) = (x.floor(), y.floor());
    let (right, down) = (x - left, y - top);
    let four = [(dot(left, top), (1.0 - right) * (1.0 - down)), (dot(left + 1.0, top), right * (1.0 - down)), (dot(left, top + 1.0), (1.0 - right) * down), (dot(left + 1.0, top + 1.0), right * down)];
    std::array::from_fn(|i| four.iter().map(|(dot, part)| dot[i] * part).sum())
}

/// A desk in use, with everything on it made up.
pub fn windows(pc: &Pretend) {
    use scenes::places::{Area, Open};
    let one = |window, exe: &str, area, desk: &str, big| Open { window, exe: exe.into(), area, desk: Some(desk.into()), big, small: false, sizes: true, fixed: None };
    pc.change(|w| {
        w.windows = vec![
            one(1, "chrome.exe", Area::new(0, 0, 1500, 1380), "one", false),
            one(2, "spotify.exe", Area::new(1520, 60, 980, 640), "one", false),
            one(3, "steam.exe", Area::new(1520, 740, 980, 600), "one", false),
            one(4, "discord.exe", Area::new(2640, 260, 1200, 860), "two", false),
        ];
    });
}

const WALL: Color32 = Color32::from_rgb(0x4A, 0x45, 0x66);

/// `SCENES_PICTURES=<folder> cargo test pictures -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn pictures() {
    use settings::Section;
    let folder = PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    let scale = std::env::var("SCENES_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(2.0f32);
    let save = |name: &str, screen: &Screen| screen.paper.draw(&screen.ctx, screen.size(), scale, WALL).save(folder.join(format!("{name}.png"))).unwrap();
    let scene = |id: &str| Section::Scene(id.into());
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut screen = Screen::new(scale);
            screen.open(false);
            save("a1 popup", &screen);
            screen.point(screen.place("Work"));
            save("a2 pointed at", &screen);
            screen.press("Play");
            screen.settle();
            save("a3 play on", &screen);
            screen.hold("night", Step::Closing("Steam".into()));
            save("a4 switching", &screen);
            screen.app.run = None;
            screen.press("Night");
            screen.settle();
            save("a6 asks", &screen);
            screen.press("Close");
            screen.settle();
            save("a5 done", &screen);
            screen.app.kept.details = false;
            screen.settle();
            save("a7 no details", &screen);
            screen.app.kept.details = true;
            let now = std::mem::take(&mut screen.app.now);
            screen.app.now.back = now.back.clone();
            screen.app.skipped = vec!["No headset found".into(), "A monitor isn’t on, so its windows went to the main one".into()];
            screen.settle();
            save("a8 no scene on", &screen);
            (screen.app.now, screen.app.skipped) = (now, Vec::new());
            screen.app.switch_to("work");
            screen.settle();
            let since = screen.pc.world().clock.whole();
            screen.app.kept.scenes[2].at = Some(scenes::scene::At { minute: 1320, days: 0x7F, until: Some(420) });
            screen.app.came("night", Some(since));
            screen.settle();
            screen.app.still.clear();
            screen.settle();
            save("a8 until", &screen);
            for (at, name) in ["Star Drift", "Minecraft"].into_iter().enumerate() {
                screen.app.switch_to("work");
                screen.settle();
                let play = &mut screen.app.kept.scenes[0];
                (play.starts, play.leaves) = (Some(scenes::steam::app(3, name)), true);
                screen.pc.change(|w| w.open.push(name.into()));
                screen.app.came("play", None);
                screen.settle();
                screen.app.still.clear();
                screen.settle();
                save(&format!("a9 until it closes {at}"), &screen);
            }
        });
        s.spawn(|| {
            let mut screen = Screen::new(scale);
            screen.pc.change(|w| {
                w.open = vec!["Steam".into(), "Discord".into()];
                w.stubborn = vec!["Discord".into()];
            });
            screen.open(false);
            screen.app.kept.ask = false;
            screen.press("Night");
            screen.settle();
            save("b1 still open", &screen);
            screen.pc.change(|w| {
                w.outputs.truncate(1);
                w.connected = 1;
                w.on = 1;
            });
            screen.press("Leave it");
            screen.press("Work");
            screen.settle();
            save("b2 skipped", &screen);
            screen.pc.change(|w| *w = scenes::pretend::World::default());
            screen.pc.change(|w| w.outputs[2].off = true);
            screen.key(Key::Escape);
            screen.open(false);
            screen.press("Night");
            screen.settle();
            screen.press("Work");
            screen.settle();
            save("b4 speakers off", &screen);
            screen.open(true);
            screen.point(screen.place("Settings"));
            save("b3 menu", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::new(scale);
            screen.app.now.active = Some("play".into());
            screen.settings(scene("play"));
            save("c1 play", &screen);
            screen.press("Night");
            save("c2 night", &screen);
            save("c3 advanced", &screen);
            screen.press("Shortcut");
            save("e1 press keys", &screen);
            screen.chord(Key::T, egui::Modifiers { ctrl: true, alt: true, ..Default::default() });
            save("e2 taken", &screen);
            screen.chord(Key::N, egui::Modifiers { ctrl: true, alt: true, ..Default::default() });
            screen.press("Microphone");
            save("e3 microphone", &screen);
            screen.press("Studio Headset");
            screen.key(Key::Escape);
            screen.scroll_down();
            screen.press("At a set time");
            screen.wait(0.6);
            save("e4 all on", &screen);
            screen.press("End");
            save("e4b with an end", &screen);
            screen.pc.change(|w| w.games.extend(["The Lantern Keeper", "The Lantern Keeper Two", "The Lantern Keeper 4: Old Harbour"].map(String::from)));
            screen.press("When an app starts");
            screen.settle();
            screen.press("Netflix");
            save("e5 comes with", &screen);
            screen.press("Star Drift");
            save("e5b comes with a game", &screen);
            screen.press("The Lantern Keeper 4: Old Harbour");
            screen.wait(1.6);
            save("e5f a long name goes by", &screen);
            screen.press("Star Drift");
            screen.key(Key::Escape);
            screen.settle();
            save("e5c goes with it", &screen);
            screen.press("Go back when it closes");
            screen.wait(0.05);
            save("e5d on its way", &screen);
            screen.wait(0.6);
            save("e5e stays", &screen);
            screen.press("When Windows starts");
            save("f1 with Windows", &screen);
            screen.app.toast = None;
            screen.scroll_up();
            screen.press("Play");
            screen.scroll_down();
            screen.press("When Windows starts");
            save("f3 instead", &screen);
            screen.press("Work");
            screen.press("When Windows starts");
            screen.app.toast = None;
            screen.point(pos2(400.0, 560.0));
            screen.wait(0.3);
            save("f4 all in view", &screen);
            screen.scroll_up();
            screen.press("Night");
            screen.scroll_up();
            screen.click(pos2(860.0 - 64.0, 33.0));
            save("e6 remove", &screen);
            screen.press("Remove");
            save("e7 undo", &screen);
            screen.press("Undo");
            screen.press("General");
            save("c4 general", &screen);
            save("e8 general advanced", &screen);
            screen.press("Bring back the first scenes");
            save("e9 reset", &screen);
            screen.press("Keep");
            screen.press("Speakers");
            save("c6 choosing", &screen);
            screen.key(Key::Escape);
            screen.pc.change(|w| w.outputs[2].off = true);
            screen.press("Speakers");
            screen.settle();
            save("c8 choosing off", &screen);
            screen.key(Key::Escape);
            save("c7 general off", &screen);
            screen.press("About");
            save("c5 about", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::new(scale);
            screen.open(false);
            for (name, stage) in [("found", renew::Stage::Found), ("getting", renew::Stage::Getting(62)), ("trouble", renew::Stage::Trouble("No internet".into())), ("done", renew::Stage::Done)] {
                super::tests::found(&screen, stage);
                for page in [Page::Main, Page::News] {
                    screen.app.page = page;
                    screen.wait(0.6);
                    save(&format!("update {name} {page:?}"), &screen);
                }
            }
            super::tests::found(&screen, renew::Stage::Found);
            screen.app.updates.not_now();
            screen.open(true);
            save("update menu", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::new(scale);
            screen.settings(Section::About);
            save("update off", &screen);
            super::tests::found(&screen, renew::Stage::Found);
            screen.wait(0.6);
            save("update about", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::new(scale);
            screen.settings(scene("work"));
            save("d1 work", &screen);
            screen.press_first("Add");
            screen.settle();
            save("d2 adding", &screen);
            screen.key(Key::Escape);
            screen.press("New scene");
            save("d3 new scene", &screen);
            screen.key(Key::Escape);
            for name in ["Audacity", "Blender", "Firefox", "GOG", "Slack", "Zoom"] {
                screen.app.kept.scenes[3].opens.push(scenes::scene::App::new(name, &format!("{}.exe", name.to_lowercase())));
            }
            screen.wait(0.3);
            save("d4 many", &screen);
        });
    });
}

/// The part about screens, for each kind of desk.
#[test]
#[ignore = "only when pictures are wanted"]
fn desks() {
    let folder = PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    let scale = std::env::var("SCENES_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0f32);
    let save = |name: &str, screen: &Screen| screen.paper.draw(&screen.ctx, screen.size(), scale, WALL).save(folder.join(format!("{name}.png"))).unwrap();
    let open = |id: &str, how: &dyn Fn(&mut scenes::pretend::World)| {
        let mut screen = Screen::new(scale);
        windows(&screen.pc);
        // Everything has been here before.
        screen.settings(settings::Section::Scene(id.into()));
        screen.press("Screens");
        screen.press("Save how they are now");
        screen.settle();
        screen.press("Brightness");
        let scene = screen.app.kept.scenes.iter_mut().find(|s| s.id == id).unwrap();
        scene.set_level("one", 65);
        scene.set_level("two", 35);
        screen.app.keep();
        screen.app.toast = None;
        screen.pc.change(how);
        screen.app.open_settings(settings::Section::Scene(id.into()));
        screen.settle();
        screen
    };
    let mut two = open("work", &|_| {});
    save("s0 sound and apps", &two);
    two.press("Screens");
    two.settle();
    save("s1 two monitors", &two);
    save("s2 advanced", &two);
    two.press("30 min");
    two.press("Dim at a set time");
    two.wait(0.5);
    two.app.kept.scenes[1].dusk.as_mut().unwrap().except = vec!["play".into()];
    two.settle();
    save("s3 dims by itself", &two);
    let mut apps = open("work", &|_| {});
    apps.press("Screens");
    apps.app.kept.scenes[1].out = vec!["discord.exe".into()];
    apps.settle();
    save("s10 one app left out", &apps);
    let bin = apps.place("Apps it arranges");
    apps.click(pos2(520.0 - 26.0, bin.y));
    apps.wait(0.5);
    save("s11 forget asks", &apps);
    apps.press("Forget");
    apps.wait(0.6);
    save("s12 forgotten", &apps);
    for (name, how) in [
        ("s4 one monitor", (&|w: &mut scenes::pretend::World| {
            w.bright.truncate(1);
            (w.connected, w.on) = (1, 1);
        }) as &dyn Fn(&mut scenes::pretend::World)),
        ("s5 one missing", &|w| (w.away, w.connected) = (vec!["two".into()], 1)),
        ("s7 asleep", &|w| w.locked = vec!["two".into()]),
    ] {
        let mut screen = open("work", how);
        if name.starts_with("s4") {
            screen.app.kept.monitors.truncate(1);
        }
        screen.press("Screens");
        screen.settle();
        save(name, &screen);
    }
    let mut screen = Screen::new(scale);
    windows(&screen.pc);
    screen.pc.change(|w| w.locked = vec!["two".into()]);
    screen.settings(settings::Section::Scene("play".into()));
    screen.press("Screens");
    screen.press("Brightness");
    screen.press("Save how they are now");
    screen.settle();
    std::thread::sleep(Duration::from_millis(250));
    screen.frame(Vec::new());
    save("s6 cannot be dimmed", &screen);
    let mut screen = Screen::new(scale);
    screen.settings(settings::Section::Scene("night".into()));
    screen.press("Screens");
    screen.settle();
    save("s8 night, as it comes", &screen);
    let mut screen = Screen::new(scale);
    screen.app.kept.scenes[2].bright = Some(30);
    screen.app.kept.scenes[2].dusk = Some(scenes::dim::Dusk::default());
    screen.pc.change(|w| w.clock.minute = 21 * 60);
    screen.app.keep();
    std::thread::sleep(Duration::from_millis(100));
    screen.open(false);
    std::thread::sleep(Duration::from_millis(250));
    screen.frame(Vec::new());
    save("s9 dimming", &screen);
}

/// What it looks like while it moves: a strip of frames for each of these.
#[test]
#[ignore = "only when pictures are wanted"]
fn frames() {
    use settings::Section;
    let folder = PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    // Every `apart` frames, from now on.
    let strip = |name: &str, screen: &mut Screen, many: u32, apart: usize| {
        let size = screen.size();
        let (wide, high) = (size.x as u32 + 6, size.y as u32 + 6);
        let across = if size.x > 500.0 { 3 } else { 6 };
        let mut sheet = image::RgbaImage::from_pixel(wide * across, high * many.div_ceil(across), image::Rgba([90, 90, 90, 255]));
        for at in 0..many {
            for _ in 0..apart {
                screen.frame(Vec::new());
            }
            let one = screen.paper.draw(&screen.ctx, size, 1.0, WALL);
            image::imageops::replace(&mut sheet, &one, i64::from(at % across * wide), i64::from(at / across * high));
        }
        sheet.save(folder.join(format!("{name}.png"))).unwrap();
    };
    let mut screen = Screen::new(1.0);
    screen.tell(Event::Opened { menu: false });
    screen.frame(Vec::new());
    screen.tell(Event::Shown);
    strip("f1 opening", &mut screen, 6, 2);
    screen.settle();
    screen.point(screen.place("Work"));
    strip("f2 clouds", &mut screen, 6, 40);
    screen.point(screen.place("Play"));
    strip("f3 ring", &mut screen, 6, 40);
    screen.wait(0.6);
    screen.begin("play", Step::Closing("Steam".into()));
    strip("f4 switching begins", &mut screen, 6, 3);
    screen.step(Step::Opening("Spotify".into()));
    strip("f5 next step", &mut screen, 6, 3);
    screen.app.run = None;
    screen.app.now.active = Some("play".into());
    screen.app.now.back = Some(scene::Back { scene: Some("night".into()), before: Default::default() });
    strip("f6 done", &mut screen, 6, 3);
    screen.tell(Event::Closed);
    strip("f7 closing", &mut screen, 6, 2);
    screen.settle();
    screen.settings(Section::Scene("play".into()));
    let at = screen.place("Night");
    screen.quick(at);
    strip("g1 next page", &mut screen, 6, 2);
    screen.settle();
    let at = screen.place("Screens");
    screen.quick(at);
    strip("g7 screens part", &mut screen, 6, 2);
    screen.settle();
    windows(&screen.pc);
    let at = screen.place("Save how they are now");
    screen.quick(at);
    while screen.app.kept.scenes[2].places.is_empty() {
        screen.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(2));
    }
    strip("g8 windows saved", &mut screen, 9, 3);
    screen.app.toast = None;
    screen.settle();
    let at = screen.place("Main only");
    screen.quick(at);
    strip("g9 main only", &mut screen, 6, 3);
    screen.press("Both");
    screen.settle();
    let at = screen.place("Copy from");
    screen.quick(pos2(520.0 - 13.0 - 20.0, at.y));
    strip("g11 copied from work", &mut screen, 6, 3);
    let at = screen.place("Undo");
    screen.quick(at);
    strip("g12 undone", &mut screen, 6, 3);
    screen.settle();
    screen.settle();
    screen.press("Sound and apps");
    screen.settle();
    let at = screen.place("At a set time");
    screen.quick(at);
    strip("g3 set time", &mut screen, 6, 3);
    screen.settle();
    let at = screen.place("End");
    screen.quick(at);
    strip("g3b an end", &mut screen, 6, 2);
    screen.settle();
    let at = screen.place("7:00") + vec2(47.0, 0.0);
    screen.quick(at);
    strip("g3c no end", &mut screen, 6, 2);
    screen.settle();
    screen.scroll_up();
    let at = screen.place("Steam") + vec2(16.0, -47.0);
    screen.quick(at);
    strip("g4 app taken off", &mut screen, 6, 2);
    screen.settle();
    screen.quick(pos2(860.0 - 28.0 - 72.0, 33.0));
    strip("g5 duplicated", &mut screen, 6, 2);
    screen.settle();
    screen.press("General");
    let at = screen.place("Sounds");
    screen.quick(at);
    strip("g6 sounds", &mut screen, 6, 2);
}

/// Five scenes on the screen of a small laptop: 1366 x 768 at 150%, with Windows' own bar.
#[test]
#[ignore = "only when pictures are wanted"]
fn low_screen() {
    let folder = PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    let mut screen = Screen::new(1.5);
    while screen.app.kept.scenes.len() < 5 {
        screen.app.kept.add();
    }
    screen.app.free = || 768 - 72 - 24;
    screen.open(false);
    let save = |name: &str, screen: &Screen| screen.paper.draw(&screen.ctx, screen.size(), 1.5, WALL).save(folder.join(format!("{name}.png"))).unwrap();
    save("low", &screen);
    screen.app.skipped = vec!["Discord didn’t want to close, so it’s still open".into(), "The second monitor isn’t there".into()];
    screen.settle();
    save("low with notes", &screen);
}

/// The card that asks about new versions: `SCENES_PICTURES=<folder> cargo test only_the_question -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn only_the_question() {
    use settings::Section;
    let folder = std::path::PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    std::fs::create_dir_all(&folder).unwrap();
    let save = |name: &str, screen: &Screen| screen.paper.draw(&screen.ctx, screen.size(), 2.0, WALL).save(folder.join(format!("{name}.png"))).unwrap();
    let mut s = Screen::new(2.0);
    s.app.updates.pretend_new();
    s.open(false);
    save("asks", &s);
    s.app.updates.answer(renew::Answer::Itself);
    s.settings(Section::About);
    save("asks about", &s);
}

/// The popup pulled to each of the sizes in SCENES_PULLED, as "304x0 480x500": 0 is as it comes.
#[test]
#[ignore = "only when pictures are wanted"]
fn pulled_pictures() {
    let folder = std::path::PathBuf::from(std::env::var_os("SCENES_PICTURES").expect("SCENES_PICTURES says where they go"));
    let scale = std::env::var("SCENES_SCALE").ok().and_then(|scale| scale.parse().ok()).unwrap_or(2.0);
    let mut s = Screen::new(scale);
    s.open(false);
    s.wait(1.0);
    for (at, size) in std::env::var("SCENES_PULLED").unwrap().split_whitespace().enumerate() {
        let some = |text: &str| text.parse::<f32>().ok().filter(|size| *size > 0.0);
        let (wide, high) = size.split_once('x').unwrap();
        pull::pull_to(some(wide), some(high));
        for _ in 0..if at == 0 { 1 } else { 3 } {
            s.wait(if at == 0 { 1.0 } else { 0.0 });
            s.frame(vec![]);
        }
        clear(&s.paper, &s.ctx, s.size(), scale).save(folder.join(format!("p{at:03}.png"))).unwrap();
    }
}

/// On black and on white, and what's between them is how solid it is.
fn clear(paper: &Paper, ctx: &egui::Context, size: Vec2, scale: f32) -> image::RgbaImage {
    let (dark, light) = (paper.draw(ctx, size, scale, Color32::BLACK), paper.draw(ctx, size, scale, Color32::WHITE));
    image::RgbaImage::from_fn(dark.width(), dark.height(), |x, y| {
        let (on, off) = (dark.get_pixel(x, y).0, light.get_pixel(x, y).0);
        let solid = 255 - (off[1] - on[1].min(off[1]));
        let part = |at: usize| if solid == 0 { 0 } else { (u32::from(on[at]) * 255 / u32::from(solid)).min(255) as u8 };
        image::Rgba([part(0), part(1), part(2), solid])
    })
}
