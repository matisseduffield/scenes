//! The screens and windows of the real computer on Linux. Reading changes nothing, and windows are only asked to move. Where the desktop
//! is Wayland's own, nobody tells an app about the windows of others: only those that go through X can be seen and moved there.

pub use super::lights::Lights;
pub use super::screens::{all_screens, connected, layout, main_only, set_layout};
use crate::{
    dim::Moment,
    glow::{Answer, Glow, Monitor, identity},
    places::{Area, Desk, Fixed, Open, Windows},
    windows_system::{Pc, exe_of, moment},
};
use popup::around::{self, Running};
use std::{collections::HashMap, path::Path};
use x11rb::{
    connection::{Connection, RequestConnection},
    properties::WmSizeHints,
    protocol::{
        randr::{self, ConnectionExt as _},
        res::{self, ConnectionExt as _},
        xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, MapState},
    },
    rust_connection::RustConnection,
};

pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()) || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

pub struct Line {
    line: RustConnection,
    root: u32,
}

/// A window, by who it belongs to.
pub struct Win {
    pub id: u32,
    pub process: u32,
    pub class: String,
}

/// A screen that's on.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// Where it's plugged in, such as `DP-1`.
    pub plug: String,
    pub id: String,
    pub name: String,
    pub whole: Area,
    pub work: Area,
    pub main: bool,
}

/// What a monitor calls itself.
fn own_name(edid: &[u8]) -> Option<String> {
    let text = [54, 72, 90, 108].into_iter().filter_map(|at| edid.get(at..at + 18)).find(|part| part[..5] == [0, 0, 0, 0xFC, 0])?;
    let text = String::from_utf8_lossy(text[5..].split(|byte| *byte == b'\n').next()?).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

pub fn is_built_in(plug: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|kind| plug.starts_with(kind))
}

/// The same from the system itself, for desktops that don't hand it on: `/sys/class/drm/card1-DP-1/edid`.
fn from_the_card(plug: &str) -> Option<Vec<u8>> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?.flatten();
    let its = cards.filter(|card| card.file_name().to_string_lossy().split_once('-').is_some_and(|(_, name)| name == plug));
    its.filter_map(|card| std::fs::read(card.path().join("edid")).ok()).find(|edid| edid.len() >= 128)
}

/// What bars keep for themselves of this screen. They count from the edges of all screens together.
fn without_bars(whole: Area, all: (i32, i32), bars: &[[i32; 12]]) -> Area {
    let mut work = whole;
    for [left, right, top, bottom, left_from, left_to, right_from, right_to, top_from, top_to, bottom_from, bottom_to] in bars.iter().copied() {
        let beside = |from: i32, to: i32| from < whole.bottom && to >= whole.top;
        let over = |from: i32, to: i32| from < whole.right && to >= whole.left;
        if left > whole.left && left < whole.right && beside(left_from, left_to) {
            work.left = work.left.max(left);
        }
        if right > 0 && all.0 - right > whole.left && all.0 - right < whole.right && beside(right_from, right_to) {
            work.right = work.right.min(all.0 - right);
        }
        if top > whole.top && top < whole.bottom && over(top_from, top_to) {
            work.top = work.top.max(top);
        }
        if bottom > 0 && all.1 - bottom > whole.top && all.1 - bottom < whole.bottom && over(bottom_from, bottom_to) {
            work.bottom = work.bottom.min(all.1 - bottom);
        }
    }
    if work.wide() < 200 || work.high() < 200 { whole } else { work }
}

impl Line {
    pub fn new() -> Option<Self> {
        let (line, screen) = x11rb::connect(None).ok()?;
        let root = line.setup().roots[screen].root;
        Some(Self { line, root })
    }

    pub(super) fn line(&self) -> (&RustConnection, u32) {
        (&self.line, self.root)
    }

    fn atom(&self, name: &str) -> u32 {
        self.line.intern_atom(false, name.as_bytes()).ok().and_then(|asked| asked.reply().ok()).map_or(0, |it| it.atom)
    }

    fn numbers(&self, window: u32, name: &str) -> Vec<u32> {
        let asked = self.line.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 1024).ok().and_then(|asked| asked.reply().ok());
        asked.and_then(|found| found.value32().map(Iterator::collect)).unwrap_or_default()
    }

    /// The program a window belongs to. The screen knows that by itself, and some programs say so.
    fn process(&self, window: u32) -> Option<u32> {
        let spec = res::ClientIdSpec { client: window, mask: res::ClientIdMask::LOCAL_CLIENT_PID };
        let known = self.line.extension_information(res::X11_EXTENSION_NAME).ok().flatten().is_some();
        let asked = known.then(|| self.line.res_query_client_ids(&[spec]).ok()?.reply().ok()).flatten();
        asked.and_then(|all| all.ids.iter().find_map(|one| one.value.first().copied())).filter(|id| *id != 0).or_else(|| self.numbers(window, "_NET_WM_PID").first().copied())
    }

    fn class(&self, window: u32) -> String {
        let said = self.line.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 128).ok().and_then(|asked| asked.reply().ok()).map(|found| found.value).unwrap_or_default();
        said.split(|byte| *byte == 0).filter(|part| !part.is_empty()).next_back().map(|part| String::from_utf8_lossy(part).into_owned()).unwrap_or_default()
    }

    /// The windows people know of, also those that are put away, the one on top first.
    pub fn windows(&self) -> Vec<Win> {
        let mut all = self.numbers(self.root, "_NET_CLIENT_LIST_STACKING");
        if all.is_empty() {
            all = self.numbers(self.root, "_NET_CLIENT_LIST");
        }
        let ordinary = |window: u32| {
            let kinds = self.numbers(window, "_NET_WM_WINDOW_TYPE");
            let held = self.numbers(window, "WM_TRANSIENT_FOR").first().is_some_and(|over| *over != 0 && *over != self.root);
            !held && (kinds.is_empty() || kinds.contains(&self.atom("_NET_WM_WINDOW_TYPE_NORMAL"))) && !self.numbers(window, "_NET_WM_STATE").contains(&self.atom("_NET_WM_STATE_SKIP_TASKBAR"))
        };
        all.into_iter().rev().filter(|window| ordinary(*window)).filter_map(|window| Some(Win { id: window, process: self.process(window)?, class: self.class(window) })).collect()
    }

    /// As the taskbar does it, and the person is asked about what isn't saved.
    pub fn ask_to_close(&self, window: u32) {
        self.ask(window, "_NET_CLOSE_WINDOW", [x11rb::CURRENT_TIME, 2, 0, 0, 0]);
    }

    fn ask(&self, window: u32, name: &str, data: [u32; 5]) {
        let _ = self.line.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ClientMessageEvent::new(32, window, self.atom(name), data));
        let _ = self.line.flush();
    }

    fn set_big(&self, window: u32, on: bool) {
        self.ask(window, "_NET_WM_STATE", [on.into(), self.atom("_NET_WM_STATE_MAXIMIZED_VERT"), self.atom("_NET_WM_STATE_MAXIMIZED_HORZ"), 2, 0]);
    }

    /// What bars and docks asked for, in the order in which `_NET_WM_STRUT_PARTIAL` says it.
    fn bars(&self) -> Vec<[i32; 12]> {
        let mut all = self.numbers(self.root, "_NET_CLIENT_LIST");
        all.extend(self.line.query_tree(self.root).ok().and_then(|asked| asked.reply().ok()).map(|tree| tree.children).unwrap_or_default());
        all.sort_unstable();
        all.dedup();
        let wanted = self.atom("_NET_WM_STRUT_PARTIAL");
        let asked: Vec<_> = all.iter().filter_map(|window| self.line.get_property(false, *window, wanted, AtomEnum::CARDINAL, 0, 12).ok()).collect();
        asked.into_iter().filter_map(|asked| asked.reply().ok()).filter_map(|found| found.value32()?.map(|n| n as i32).collect::<Vec<_>>().try_into().ok()).collect()
    }

    fn edid(&self, output: u32) -> Option<Vec<u8>> {
        let found = self.line.randr_get_output_property(output, self.atom("EDID"), AtomEnum::ANY, 0, 256, false, false).ok()?.reply().ok()?;
        Some(found.data).filter(|data| data.len() >= 128)
    }

    /// The screens that are on, from left to right.
    pub fn shown(&self) -> Vec<Shown> {
        let Some(all) = self.line.randr_get_screen_resources_current(self.root).ok().and_then(|asked| asked.reply().ok()) else { return Vec::new() };
        let main = self.line.randr_get_output_primary(self.root).ok().and_then(|asked| asked.reply().ok()).map_or(0, |it| it.output);
        let size = self.line.get_geometry(self.root).ok().and_then(|asked| asked.reply().ok()).map_or((0, 0), |it| (i32::from(it.width), i32::from(it.height)));
        let bars = self.bars();
        let mut shown: Vec<Shown> = Vec::new();
        for output in all.outputs {
            let Some(about) = self.line.randr_get_output_info(output, all.config_timestamp).ok().and_then(|asked| asked.reply().ok()).filter(|about| about.crtc != 0 && about.connection != randr::Connection::DISCONNECTED) else { continue };
            let Some(at) = self.line.randr_get_crtc_info(about.crtc, all.config_timestamp).ok().and_then(|asked| asked.reply().ok()).filter(|at| at.width > 0) else { continue };
            let plug = String::from_utf8_lossy(&about.name).into_owned();
            let edid = self.edid(output).or_else(|| from_the_card(&plug));
            let mut id = edid.as_deref().and_then(|edid| identity(edid, &plug)).unwrap_or_else(|| plug.clone());
            // Two that claim to be the same one.
            if shown.iter().any(|s| s.id == id) {
                id = format!("{id} {plug}");
            }
            let name = edid.as_deref().and_then(own_name).unwrap_or_else(|| if is_built_in(&plug) { "Built-in screen".into() } else { plug.clone() });
            let whole = Area::new(at.x.into(), at.y.into(), at.width.into(), at.height.into());
            // Mirrored, they're one part of the desktop.
            if shown.iter().any(|s| s.whole == whole) {
                continue;
            }
            shown.push(Shown { plug, id, name, whole, work: without_bars(whole, size, &bars), main: output == main });
        }
        shown.sort_by_key(|s| (s.whole.left, s.whole.top));
        if !shown.iter().any(|s| s.main) && let Some(first) = shown.first_mut() {
            first.main = true;
        }
        shown
    }

    /// The edges that the desktop draws around a window, and those that a window draws for itself and nobody sees: left, right, top, bottom.
    fn edges(&self, window: u32) -> ([i32; 4], [i32; 4]) {
        let four = |name: &str| <[u32; 4]>::try_from(self.numbers(window, name)).unwrap_or_default().map(|n| n as i32);
        (four("_NET_FRAME_EXTENTS"), four("_GTK_FRAME_EXTENTS"))
    }

    fn open(&self, one: &Win, here: Option<u32>, shown: &[Shown], exe: String) -> Option<Open> {
        let states = self.numbers(one.id, "_NET_WM_STATE");
        let is = |name: &str| states.contains(&self.atom(name));
        let small = is("_NET_WM_STATE_HIDDEN");
        // On another desktop.
        let desk = self.numbers(one.id, "_NET_WM_DESKTOP").first().copied();
        if desk.is_some_and(|desk| desk != u32::MAX && here.is_some_and(|here| here != desk)) {
            return None;
        }
        if !small && self.line.get_window_attributes(one.id).ok()?.reply().ok()?.map_state != MapState::VIEWABLE {
            return None;
        }
        let size = self.line.get_geometry(one.id).ok()?.reply().ok()?;
        let at = self.line.translate_coordinates(one.id, self.root, 0, 0).ok()?.reply().ok()?;
        let (frame, unseen) = self.edges(one.id);
        let grown = |by: usize| frame[by] - unseen[by];
        let (x, y) = (i32::from(at.dst_x), i32::from(at.dst_y));
        let area = Area { left: x - grown(0), top: y - grown(2), right: x + i32::from(size.width) + grown(1), bottom: y + i32::from(size.height) + grown(3) };
        if area.wide() < 40 || area.high() < 40 {
            return None;
        }
        let covered = |s: &Shown| i64::from((area.right.min(s.whole.right) - area.left.max(s.whole.left)).max(0)) * i64::from((area.bottom.min(s.whole.bottom) - area.top.max(s.whole.top)).max(0));
        let desk = shown.iter().rev().max_by_key(|s| covered(s)).map(|s| s.id.clone());
        let hints = WmSizeHints::get_normal_hints(&self.line, one.id).ok().and_then(|asked| asked.reply().ok()).flatten();
        let sizes = hints.is_none_or(|hints| hints.min_size.is_none() || hints.min_size != hints.max_size);
        let big = is("_NET_WM_STATE_MAXIMIZED_VERT") && is("_NET_WM_STATE_MAXIMIZED_HORZ");
        Some(Open { window: one.id as isize, exe, area, desk, big, small, sizes, fixed: is("_NET_WM_STATE_FULLSCREEN").then_some(Fixed::Full) })
    }

    fn put(&self, open: &Open, to: Area, big: bool) {
        let window = open.window as u32;
        if open.big {
            self.set_big(window, false);
        }
        // One that fills the screen has no other size that's known. It gets one for when it's made smaller by hand.
        let to = if big { Area::new(to.left + to.wide() / 8, to.top + to.high() / 8, to.wide() * 3 / 4, to.high() * 3 / 4) } else { to };
        let (frame, unseen) = self.edges(window);
        // Its edges go with it, and the size is the one without them.
        let (wide, high) = (to.wide() - frame[0] - frame[1] + unseen[0] + unseen[1], to.high() - frame[2] - frame[3] + unseen[2] + unseen[3]);
        const ALL_FOUR: u32 = 0xF << 8;
        const TOP_LEFT: u32 = 1;
        const A_TASKBAR: u32 = 2 << 12;
        self.ask(window, "_NET_MOVERESIZE_WINDOW", [TOP_LEFT | ALL_FOUR | A_TASKBAR, (to.left - unseen[0]) as u32, (to.top - unseen[2]) as u32, wide.max(1) as u32, high.max(1) as u32]);
        if big {
            self.set_big(window, true);
        }
    }
}

impl Pc {
    pub(super) fn shown(&mut self) -> Vec<Shown> {
        self.line.get_or_init(Line::new).as_ref().map(Line::shown).unwrap_or_default()
    }
}

impl Glow for Pc {
    fn monitors(&mut self) -> Vec<Monitor> {
        let shown = self.shown();
        let lit = self.lights.all(&shown);
        shown.into_iter().map(|one| Monitor { answer: lit.iter().find(|(id, _)| *id == one.id).map_or(Answer::Silent, |(_, now)| Answer::Ready(*now)), id: one.id, name: one.name }).collect()
    }

    fn present(&mut self) -> Vec<String> {
        self.shown().into_iter().map(|one| one.id).collect()
    }

    fn moment(&mut self) -> Moment {
        let (day, second) = moment();
        Moment { day, second }
    }
}

impl Windows for Pc {
    fn desks(&mut self) -> Vec<Desk> {
        self.shown().into_iter().map(|one| Desk { id: one.id, whole: one.whole, work: one.work, main: one.main }).collect()
    }

    fn windows(&mut self) -> Vec<Open> {
        let list = self.list().to_vec();
        let Some(line) = self.line.get_or_init(Line::new) else { return Vec::new() };
        let all: HashMap<u32, Running> = around::running().into_iter().map(|one| (one.number, one)).collect();
        let (shown, here) = (line.shown(), line.numbers(line.root, "_NET_CURRENT_DESKTOP").first().copied());
        let named = |one: &Win| {
            let program = all.get(&one.process).filter(|program| program.number != std::process::id() && program.program != Path::new("/"))?;
            line.open(one, here, &shown, exe_of(program, Some(&one.class), &list))
        };
        line.windows().iter().filter_map(named).collect()
    }

    fn put(&mut self, open: &Open, to: Area, big: bool) {
        if let Some(line) = self.line.get_or_init(Line::new) {
            line.put(open, to, big);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_take_their_part_of_their_own_screen_only() {
        let (left, right) = (Area::new(0, 0, 1920, 1080), Area::new(1920, 0, 2560, 1440));
        let all = (4480, 1440);
        // A bar along the top of the left one, and one along the bottom of the right one.
        let top = [0, 0, 30, 0, 0, 0, 0, 0, 0, 1919, 0, 0];
        let bottom = [0, 0, 0, 48, 0, 0, 0, 0, 0, 0, 1920, 4479];
        assert_eq!(without_bars(left, all, &[top, bottom]), Area { left: 0, top: 30, right: 1920, bottom: 1080 });
        assert_eq!(without_bars(right, all, &[top, bottom]), Area { left: 1920, top: 0, right: 4480, bottom: 1392 });
        // Under the left one, which isn't as high: it counts from the very bottom.
        let under = [0, 0, 0, 1440 - 1040, 0, 0, 0, 0, 0, 0, 0, 1919];
        assert_eq!(without_bars(left, all, &[under]).bottom, 1040);
        // A dock at the side.
        assert_eq!(without_bars(left, all, &[[64, 0, 0, 0, 0, 1079, 0, 0, 0, 0, 0, 0]]).left, 64);
        assert_eq!(without_bars(right, all, &[[0, 64, 0, 0, 0, 0, 0, 1439, 0, 0, 0, 0]]).right, 4416);
        // Nonsense.
        assert_eq!(without_bars(left, all, &[[0, 0, 1070, 0, 0, 0, 0, 0, 0, 1919, 0, 0]]), left);
    }

    #[test]
    fn a_monitor_says_its_name() {
        let mut edid = vec![0_u8; 128];
        assert_eq!(own_name(&edid), None);
        edid[72..77].copy_from_slice(&[0, 0, 0, 0xFC, 0]);
        edid[77..90].copy_from_slice(b"LG ULTRA\n    ");
        assert_eq!(own_name(&edid).as_deref(), Some("LG ULTRA"));
        assert!(is_built_in("eDP-1") && !is_built_in("DP-1") && !is_built_in("HDMI-A-1"));
    }

    /// Only looks. Run it by name.
    #[test]
    #[ignore]
    fn this_computer() {
        let mut pc = Pc::new();
        println!("{:#?}\n{:#?}\n{:?}\n{:?}", pc.desks(), pc.monitors(), pc.moment(), layout());
        for open in pc.windows() {
            println!("{open:?}");
        }
    }
}
