//! The real computer on Linux: its sound, its screens, its apps and their windows. Everything is asked for politely. Nothing is ever ended
//! by force, and nothing needs an administrator.

use crate::{
    backdrop,
    cues::Cue,
    scene::{App, Clock},
    steam,
    system::{Ask, Done, Kind, Layout, Output, Sound, System, Trouble},
    windows_desk::{self, Line, Lights},
};
use popup::{
    around::{self, Launcher, Running},
    platform,
    pulse::{Device, Pulse, Side},
};
use std::{
    cell::OnceCell,
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) fn failed(why: impl ToString) -> Trouble {
    Trouble::Failed(why.to_string())
}

// ------------------------------------------------------------ apps

/// One app of the menus. Its file is written the way Windows does, as `firefox.exe`: that way the same scenes work on both.
#[derive(Clone, Debug)]
pub struct Listed {
    pub app: App,
    pub launcher: Launcher,
    /// What its command really leads to, and the folder it has to itself.
    program: Option<PathBuf>,
    folder: Option<PathBuf>,
    /// Its name if it's kept apart from everything else.
    flat: Option<String>,
}

/// The one that's meant: the one that was picked, or else the one with that file, or that name.
pub fn meant<'a>(list: &'a [Listed], app: &App) -> Option<&'a Listed> {
    list.iter()
        .find(|l| app.id.is_some() && l.app.id == app.id)
        .or_else(|| list.iter().find(|l| !app.exe.is_empty() && l.app.exe == app.exe))
        .or_else(|| list.iter().find(|l| l.app.name.eq_ignore_ascii_case(&app.name)))
}

/// The name of a program's file without what only says how it was made.
fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut name = name.as_str();
    for end in [".exe", ".appimage", ".sh", ".bin", "-bin", "-stable", ".wrapped"] {
        name = name.strip_suffix(end).unwrap_or(name);
    }
    match name.trim_start_matches('.') {
        // Its windows belong to a helper.
        "steamwebhelper" => "steam",
        "google-chrome" => "chrome",
        name => name,
    }
    .to_owned()
}

/// Programs that only run another one.
fn is_only_a_way(stem: &str) -> bool {
    let plain = stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    matches!(plain, "python" | "perl" | "ruby" | "sh" | "bash" | "dash" | "java" | "gjs" | "gjs-console" | "node" | "electron" | "mono" | "wine" | "wine-preloader" | "wine64-preloader" | "flatpak" | "snap" | "env" | "gapplication" | "bwrap")
}

/// Folders that many programs share.
fn is_shared(folder: &Path) -> bool {
    let home = around::home();
    ["/", "/usr", "/usr/bin", "/usr/sbin", "/usr/local", "/usr/local/bin", "/usr/games", "/usr/lib", "/usr/libexec", "/usr/share", "/bin", "/opt", "/snap", "/snap/bin", "/nix/store"].iter().any(|one| Path::new(one) == folder)
        || folder == home
        || home.starts_with(folder)
        || [".local", ".local/bin", ".local/share", "bin", "Applications", "Downloads", "Desktop"].iter().any(|one| home.join(one) == folder)
}

/// The folder a program has to itself, if it does.
fn own_folder(program: &Path) -> Option<PathBuf> {
    let folder = program.parent()?;
    let folder = if folder.file_name().is_some_and(|name| name == "bin") && !is_shared(folder) { folder.parent()? } else { folder };
    (!is_shared(folder)).then(|| folder.to_owned())
}

/// The menus also have settings, manuals and things for the terminal.
pub fn worth_listing(one: &Launcher) -> bool {
    let low = one.name.to_lowercase();
    let is = |kinds: &[&str]| one.kinds.split(';').any(|kind| kinds.contains(&kind));
    if is(&["Settings", "DesktopSettings"]) && !is(&["AudioVideo", "Network", "Game", "Graphics", "Office", "Development", "Utility"]) {
        return false;
    }
    !one.hidden && !one.off && !one.terminal && !one.exec.trim().is_empty() && !["uninstall", "readme", "manual", "release notes"].iter().any(|word| low.contains(word))
}

fn listed(launcher: Launcher) -> Listed {
    let words = around::words(&launcher.exec);
    let found = around::program(&launcher.exec).map(|path| path.canonicalize().unwrap_or(path));
    let last = || launcher.id.rsplit('.').next().unwrap_or(&launcher.id).to_lowercase();
    let flat = (found.as_deref().is_some_and(|path| path.ends_with("flatpak"))).then(|| words.iter().skip(1).find(|word| word.matches('.').count() >= 2 && !word.starts_with('-')).cloned()).flatten();
    let named = match &flat {
        // "--command=spotify", or "/app/bin/chrome". Some only say their own name there.
        Some(id) => words.iter().find_map(|word| word.strip_prefix("--command=")).map(|name| stem(Path::new(name))).filter(|name| *name != id.to_lowercase()).unwrap_or_else(last),
        None => around::program(&launcher.exec).as_deref().map(stem).filter(|name| !is_only_a_way(name)).unwrap_or_else(last),
    };
    let low = launcher.name.to_lowercase();
    let name = if low == "google chrome" { "Chrome".to_owned() } else { launcher.name.clone() };
    let folder = found.as_deref().filter(|_| flat.is_none()).and_then(own_folder);
    Listed { app: App { name, exe: format!("{named}.exe"), id: Some(launcher.id.clone()) }, program: found.filter(|_| flat.is_none()), folder, flat, launcher }
}

fn menus() -> Vec<Listed> {
    let mut all: Vec<Listed> = Vec::new();
    for one in around::launchers().into_iter().filter(worth_listing) {
        let mut one = listed(one);
        if all.iter().any(|there| there.app.name == one.app.name) {
            continue;
        }
        // One program may be several apps, as with the parts of an office.
        if all.iter().any(|there| there.app.exe == one.app.exe) {
            one.app.exe = format!("{}.exe", one.launcher.id.to_lowercase());
        }
        all.push(one);
    }
    all
}

/// The name of whoever keeps this one apart, which its number out here doesn't say.
fn flat_name(number: u32) -> Option<String> {
    let text = std::fs::read_to_string(format!("/proc/{number}/root/.flatpak-info")).ok()?;
    text.lines().find_map(|line| line.strip_prefix("name=")).map(str::to_owned)
}

/// How sure it is that this runs that app. Nought if it's another one.
fn runs(one: &Running, flat: Option<&str>, app: &Listed) -> u8 {
    if flat.is_some() || app.flat.is_some() {
        return u8::from(flat.is_some() && flat == app.flat.as_deref()) * 4;
    }
    let Some(program) = &app.program else { return 0 };
    if one.program == *program || one.words.iter().take(2).any(|word| word.starts_with('/') && Path::new(word) == program) {
        return 4;
    }
    let own = stem(&one.program);
    if is_only_a_way(&own) {
        // A script, by the name it was called with.
        return u8::from(one.words.get(1).is_some_and(|word| !word.starts_with('-') && stem(Path::new(word)) == stem(program))) * 2;
    }
    if app.folder.as_ref().is_some_and(|folder| one.program.starts_with(folder)) {
        return 3;
    }
    u8::from(format!("{own}.exe") == app.app.exe) * 2
}

/// The app that a program is, from the list, or else its own file.
pub(super) fn exe_of(one: &Running, class: Option<&str>, list: &[Listed]) -> String {
    let flat = flat_name(one.number);
    let best = list.iter().map(|app| (runs(one, flat.as_deref(), app), app)).filter(|(sure, _)| *sure > 0);
    // Of several that it could be, the one that says its windows are called that.
    let called = |app: &Listed| class.is_some_and(|class| [&app.launcher.class, &app.launcher.id].iter().any(|name| name.eq_ignore_ascii_case(class)));
    // Of those that are left the first one of the list.
    best.rev().max_by_key(|(sure, app)| (called(app), *sure)).map_or_else(|| format!("{}.exe", stem(&one.program)), |(_, app)| app.app.exe.clone())
}

/// Steam starts every game through a helper that's told its number.
fn game_runs(number: u32) -> bool {
    let told = format!("AppId={number}");
    around::running().iter().any(|one| one.words.iter().any(|word| word == "SteamLaunch") && one.words.contains(&told))
}

fn steam_folder() -> Option<PathBuf> {
    let home = around::home();
    [".steam/steam", ".local/share/Steam", ".steam/debian-installation", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"].iter().map(|at| home.join(at)).find(|at| at.join("steamapps").is_dir())
}

// ------------------------------------------------------------ sound

/// What the sound server says an output is.
fn kind(one: &Device) -> Kind {
    let says = |what: &str| one.says.get(what).map(|text| text.to_lowercase()).unwrap_or_default();
    let (form, port, about) = (says("device.form_factor"), one.port.to_lowercase(), one.about.to_lowercase());
    let has = |word: &str| about.contains(word) || port.contains(word) || says("device.icon_name").contains(word);
    if says("node.virtual") == "true" || matches!(says("device.class").as_str(), "abstract" | "filter" | "monitor") || ["virtual", "null output", "loopback"].iter().any(|word| about.contains(word)) {
        Kind::Other
    } else if matches!(form.as_str(), "headset" | "headphone" | "hands-free") || has("headphone") || has("headset") || has("buds") || has("airpods") {
        Kind::Headset
    } else if form == "tv" || has("hdmi") || has("displayport") {
        Kind::Monitor
    } else {
        Kind::Other
    }
}

/// "Harbour H1 Wireless" of "Harbour H1 Wireless Analog Stereo", which has how it's wired at its end.
pub fn short_name(one: &Device) -> String {
    let wired = one.says.get("device.profile.description").map_or("", String::as_str);
    let name = one.about.strip_suffix(wired).unwrap_or(&one.about).trim().trim_end_matches([',', '-']).trim();
    if name.is_empty() { one.about.clone() } else { name.to_owned() }
}

/// Scenes looks for the one output that's the headset, and the one that's the speakers. Windows tells those apart by kinds that aren't
/// all here: a headset has nothing in front of it, and speakers are just as good as a monitor if that has none.
fn sorted(mut all: Vec<Output>) -> Vec<Output> {
    let monitors = all.iter().any(|one| one.kind == Kind::Monitor);
    for one in &mut all {
        one.kind = match one.kind {
            Kind::Headset => Kind::Gaming,
            Kind::Other if !monitors && !one.off => Kind::Monitor,
            kind => kind,
        };
    }
    all
}

/// Heard on whatever plays now. That isn't changed, and nor is its volume.
pub fn play(cue: Cue, volume: u8) {
    platform::play(cue.file(volume));
}

/// The desktop's own window for a file.
pub fn pick(what: Ask) -> Option<PathBuf> {
    match what {
        Ask::Save => around::save_as("Save scenes", &around::own_folder("DOCUMENTS").unwrap_or_else(around::home).join("My scenes.json")),
        Ask::Load => around::pick("Open scenes", false, &[("Scenes", &["json"])]),
        Ask::Picture => around::pick("Choose a picture", false, &[("Pictures", &backdrop::KINDS)]),
    }
}

// ------------------------------------------------------------ all of it

pub struct Pc {
    /// The line to the sound server. It's only there once sound is asked about, which looking at the clock never does.
    sound: OnceCell<Option<Pulse>>,
    list: Option<Vec<Listed>>,
    pub(super) line: OnceCell<Option<Line>>,
    pub(super) lights: Lights,
}

impl Pc {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self { sound: OnceCell::new(), list: None, line: OnceCell::new(), lights: Lights::default() }
    }

    fn pulse(&mut self) -> Option<&Pulse> {
        // The server may have been started anew.
        if self.sound.get().is_some_and(|line| line.as_ref().is_none_or(Pulse::is_over)) {
            self.sound.take();
        }
        self.sound.get_or_init(|| Pulse::open("Scenes", |_| {})).as_ref()
    }

    pub fn list(&mut self) -> &[Listed] {
        self.list.get_or_insert_with(menus)
    }

    fn all(&mut self, side: Side) -> Vec<Output> {
        let Some(pulse) = self.pulse() else { return Vec::new() };
        let usual = pulse.usual().map(|(out, mic)| if side == Side::Out { out } else { mic }).unwrap_or_default();
        let here = pulse.devices(side).unwrap_or_default().into_iter().filter(|one| !one.echo && (!one.empty || one.name == usual));
        here.map(|one| Output { id: one.name.clone(), name: short_name(&one), kind: if side == Side::In { Kind::Mic } else { kind(&one) }, off: false }).collect()
    }

    fn usual(&mut self, side: Side) -> Option<Sound> {
        let (out, mic) = self.pulse()?.usual()?;
        // Calls go the same way as everything else here.
        Some(if side == Side::Out { out } else { mic }).filter(|name| !name.is_empty() && !name.starts_with('@')).map(|main| Sound { calls: main.clone(), main })
    }

    fn choose(&mut self, side: Side, to: &Sound) -> Done {
        let was = self.usual(side);
        let pulse = self.pulse().ok_or(Trouble::Missing)?;
        // It says yes to names that nothing has, too.
        if !pulse.devices(side).unwrap_or_default().iter().any(|one| one.name == to.main) {
            return Err(Trouble::Missing);
        }
        let told = pulse.make_usual(side, &to.main);
        for _ in 0..10 {
            if told && self.usual(side).is_some_and(|now| now.main == to.main) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let (Some(was), Some(pulse)) = (was, self.pulse()) {
            pulse.make_usual(side, &was.main);
        }
        Err(failed("the sound server kept the old one"))
    }

    fn device(&mut self, output: &str) -> Option<Device> {
        self.pulse()?.devices(Side::Out)?.into_iter().find(|one| one.name == output)
    }

    /// Its programs.
    fn processes_of(&mut self, app: &App) -> Vec<Running> {
        if steam::number(app).is_some() {
            return Vec::new();
        }
        let found = meant(self.list(), app).cloned();
        let all = around::running();
        match found {
            Some(found) => all.into_iter().filter(|one| runs(one, flat_name(one.number).as_deref(), &found) > 0).collect(),
            None => all.into_iter().filter(|one| format!("{}.exe", stem(&one.program)) == app.exe).collect(),
        }
    }

    /// Its windows, if those can be seen from here.
    fn windows_of(&mut self, app: &App) -> Vec<u32> {
        if steam::number(app).is_some() {
            return Vec::new();
        }
        let exe = meant(self.list(), app).map_or_else(|| app.exe.clone(), |l| l.app.exe.clone());
        self.list();
        let (Some(line), Some(list)) = (self.line.get_or_init(Line::new), &self.list) else { return Vec::new() };
        let all: HashMap<u32, Running> = around::running().into_iter().map(|one| (one.number, one)).collect();
        line.windows().into_iter().filter(|window| all.get(&window.process).is_some_and(|one| exe_of(one, Some(&window.class), list) == exe)).map(|window| window.id).collect()
    }
}

/// An app that kept its window out of our sight, as they do on Wayland, can still be asked to stop if it has a word for that.
fn ask_by_name(id: &str) -> bool {
    let ask = || -> zbus::Result<()> {
        let line = zbus::blocking::Connection::session()?;
        let path = format!("/{}", id.replace('.', "/").replace('-', "_"));
        let none: (Vec<zbus::zvariant::Value>, HashMap<&str, zbus::zvariant::Value>) = Default::default();
        line.call_method(Some(id), path.as_str(), Some("org.freedesktop.Application"), "ActivateAction", &("quit", none.0, none.1))?;
        Ok(())
    };
    id.matches('.').count() >= 2 && ask().is_ok()
}

fn now() -> libc::tm {
    unsafe {
        let (seconds, mut now) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
        libc::localtime_r(&seconds, &mut now);
        now
    }
}

/// The day's number, and the seconds since midnight.
pub(super) fn moment() -> (i64, u32) {
    let now = now();
    (Clock::new(i64::from(now.tm_year) + 1900, i64::from(now.tm_mon) + 1, now.tm_mday.into(), 0).day, (now.tm_hour * 3600 + now.tm_min * 60 + now.tm_sec) as u32)
}

impl System for Pc {
    fn outputs(&mut self) -> Vec<Output> {
        sorted(self.all(Side::Out))
    }

    fn sound(&mut self) -> Option<Sound> {
        self.usual(Side::Out)
    }

    fn set_sound(&mut self, to: &Sound) -> Done {
        self.choose(Side::Out, to)
    }

    fn volume(&mut self, output: &str) -> Option<u8> {
        Some((self.device(output)?.loud * 100.0).round().clamp(0.0, 100.0) as u8)
    }

    fn set_volume(&mut self, output: &str, to: u8) -> Done {
        let pulse = self.pulse().ok_or(Trouble::Missing)?;
        if pulse.set_loud(Side::Out, output, f32::from(to.min(100)) / 100.0) { Ok(()) } else { Err(Trouble::Missing) }
    }

    fn muted(&mut self, output: &str) -> bool {
        self.device(output).is_some_and(|one| one.muted)
    }

    fn mics(&mut self) -> Vec<Output> {
        self.all(Side::In)
    }

    fn mic(&mut self) -> Option<Sound> {
        // Without a microphone it's what an output plays.
        let all = self.all(Side::In);
        self.usual(Side::In).filter(|mic| all.iter().any(|one| one.id == mic.main))
    }

    fn set_mic(&mut self, to: &Sound) -> Done {
        self.choose(Side::In, to)
    }

    fn brightness(&mut self) -> Vec<(String, u8)> {
        let shown = self.shown();
        self.lights.all(&shown)
    }

    fn set_brightness(&mut self, screen: &str, to: u8) -> Done {
        let shown = self.shown();
        self.lights.set(&shown, screen, to)
    }

    fn clock(&mut self) -> Clock {
        let (day, second) = moment();
        Clock { day, minute: (second / 60) as u16 }
    }

    fn play(&mut self, cue: Cue, volume: u8) {
        play(cue, volume);
    }

    fn ask_file(&mut self, what: Ask) -> Option<PathBuf> {
        pick(what)
    }

    fn layout(&mut self) -> Option<Layout> {
        windows_desk::layout()
    }

    fn connected(&mut self) -> usize {
        windows_desk::connected()
    }

    fn all_screens(&mut self) -> Done {
        windows_desk::all_screens()
    }

    fn main_only(&mut self) -> Done {
        windows_desk::main_only()
    }

    fn set_layout(&mut self, to: &Layout) -> Done {
        windows_desk::set_layout(to)
    }

    fn running(&mut self, app: &App) -> bool {
        match steam::number(app) {
            Some(number) => game_runs(number),
            None => !self.processes_of(app).is_empty(),
        }
    }

    fn shows(&mut self, app: &App) -> bool {
        // On Wayland nobody says which windows there are, so whatever runs counts.
        !self.windows_of(app).is_empty() || windows_desk::is_wayland() && !self.processes_of(app).is_empty()
    }

    fn file(&mut self, app: &App) -> Option<String> {
        if self.windows_of(app).is_empty() {
            return None;
        }
        Some(meant(self.list(), app).map_or_else(|| app.exe.clone(), |l| l.app.exe.clone()))
    }

    fn open(&mut self, app: &App) -> Done {
        let steams = App::new("Steam", "steam.exe");
        let game = steam::number(app);
        let found = meant(self.list(), if game.is_some() { &steams } else { app }).ok_or(Trouble::Missing)?;
        match game {
            Some(number) => around::start(&[around::words(&found.launcher.exec), vec![format!("steam://rungameid/{number}")]].concat(), None),
            None => around::launch(&found.launcher),
        }
        .map(drop)
        .map_err(failed)
    }

    fn ask_to_close(&mut self, app: &App) -> Done {
        if app.exe == "steam.exe" {
            let found = meant(self.list(), app).ok_or(Trouble::Missing)?;
            return around::start(&[around::words(&found.launcher.exec), vec!["-shutdown".into()]].concat(), None).map(drop).map_err(failed);
        }
        let windows = self.windows_of(app);
        if let Some(Some(line)) = self.line.get() {
            windows.iter().for_each(|window| line.ask_to_close(*window));
        }
        if !windows.is_empty() {
            return Ok(());
        }
        let id = meant(self.list(), app).map(|l| l.launcher.id.clone()).ok_or(Trouble::Missing)?;
        if ask_by_name(&id) { Ok(()) } else { Err(failed("no window to ask")) }
    }

    fn apps(&mut self) -> Vec<App> {
        self.list().iter().map(|l| l.app.clone()).collect()
    }

    fn games(&mut self) -> Vec<App> {
        steam_folder().map(|at| steam::games(&at)).unwrap_or_default()
    }

    fn picture(&mut self, app: &App) -> Option<image::RgbaImage> {
        let name = match steam::number(app) {
            Some(number) => format!("steam_icon_{number}"),
            None => meant(self.list(), app)?.launcher.icon.clone(),
        };
        let (wide, high, dots) = around::picture(&name, 72)?;
        image::RgbaImage::from_raw(wide, high, dots)
    }

    fn wait(&mut self, long: Duration) {
        std::thread::sleep(long);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher(name: &str, id: &str, exec: &str) -> Launcher {
        Launcher { name: name.into(), id: id.into(), exec: exec.into(), ..Default::default() }
    }

    fn program(path: &str, words: &[&str]) -> Running {
        Running { number: 0, by: 1, name: String::new(), program: path.into(), words: words.iter().map(|word| word.to_string()).collect(), busy: 0, since: 0, memory: 0 }
    }

    fn app(name: &str, exe: &str, program: &str, class: &str) -> Listed {
        let program = PathBuf::from(program);
        Listed { app: App { name: name.into(), exe: exe.into(), id: Some(name.to_lowercase()) }, folder: own_folder(&program), program: Some(program), flat: None, launcher: Launcher { class: class.into(), id: name.to_lowercase(), ..Default::default() } }
    }

    #[test]
    fn files_are_called_the_same_as_on_windows() {
        for (path, is) in [("/opt/google/chrome/google-chrome", "chrome"), ("/usr/share/discord/Discord", "discord"), ("/usr/lib/firefox/firefox-bin", "firefox"), ("/home/a/.local/share/Steam/ubuntu12_64/steamwebhelper", "steam"), ("/games/Thing.exe", "thing"), ("/usr/bin/gimp-2.10", "gimp-2.10")] {
            assert_eq!(stem(Path::new(path)), is, "{path}");
        }
        assert!(is_only_a_way("python3.12") && is_only_a_way("python3") && is_only_a_way("bash") && !is_only_a_way("pythonista") && !is_only_a_way("firefox"));
    }

    #[test]
    fn the_list_has_apps_only() {
        assert!(worth_listing(&launcher("Firefox", "firefox", "firefox %u")));
        assert!(!worth_listing(&Launcher { kinds: "XFCE;GTK;Settings;".into(), ..launcher("Text Editor Settings", "a", "a") }));
        assert!(!worth_listing(&launcher("Uninstall Thing", "thing", "rm")) && !worth_listing(&launcher("Nothing", "nothing", " ")));
        assert!(!worth_listing(&Launcher { terminal: true, ..launcher("Top", "htop", "htop") }) && !worth_listing(&Launcher { hidden: true, ..launcher("Part", "part", "part") }));
    }

    #[test]
    fn apps_in_a_box_of_their_own_are_known_by_what_they_run() {
        // Only where that's installed does it lead anywhere, so the way there is made up.
        let box_of = |command: &str, id: &str| {
            let flat = PathBuf::from("/usr/bin/flatpak");
            let exec = format!("/usr/bin/flatpak run --branch=stable {command} {id} @@u %U @@");
            if flat.is_file() { Some(listed(launcher("X", id, &exec))) } else { None }
        };
        if let Some(chrome) = box_of("--command=/app/bin/chrome", "com.google.Chrome") {
            assert_eq!((chrome.app.exe.as_str(), chrome.flat.as_deref()), ("chrome.exe", Some("com.google.Chrome")));
            assert_eq!(box_of("--command=com.discordapp.Discord", "com.discordapp.Discord").unwrap().app.exe, "discord.exe");
        }
        let flat = Listed { flat: Some("com.spotify.Client".into()), ..app("Spotify", "spotify.exe", "/usr/bin/flatpak", "") };
        let inside = program("/app/extra/share/spotify/spotify", &["spotify"]);
        assert!(runs(&inside, Some("com.spotify.Client"), &flat) > 0 && runs(&inside, Some("org.other.App"), &flat) == 0 && runs(&inside, None, &flat) == 0);
    }

    #[test]
    fn a_program_is_known_by_its_file_its_folder_or_its_name() {
        let chrome = app("Chrome", "chrome.exe", "/opt/google/chrome/google-chrome", "Google-chrome");
        assert!(runs(&program("/opt/google/chrome/chrome", &["/opt/google/chrome/chrome"]), None, &chrome) > 0);
        assert_eq!(runs(&program("/opt/google/earth/earth", &[]), None, &chrome), 0);
        let firefox = app("Firefox", "firefox.exe", "/usr/bin/firefox", "");
        assert!(firefox.folder.is_none(), "everyone shares that one");
        assert!(runs(&program("/usr/lib/firefox/firefox", &["/usr/lib/firefox/firefox"]), None, &firefox) > 0);
        let script = app("Meld", "meld.exe", "/usr/bin/meld", "");
        assert!(runs(&program("/usr/bin/python3.12", &["/usr/bin/python3", "/usr/bin/meld"]), None, &script) > 0);
        assert_eq!(runs(&program("/usr/bin/python3.12", &["python3", "/home/a/mine.py"]), None, &script), 0);
        let list = [chrome, firefox, script];
        assert_eq!(exe_of(&program("/opt/google/chrome/chrome", &[]), None, &list), "chrome.exe");
        assert_eq!(exe_of(&program("/usr/bin/mousepad", &[]), None, &list), "mousepad.exe");
    }

    #[test]
    fn the_parts_of_an_office_are_told_apart_by_their_windows() {
        let part = |name: &str, class: &str| app(name, &format!("{}.exe", name.to_lowercase()), "/usr/lib/libreoffice/program/soffice", class);
        let list = [part("Writer", "libreoffice-writer"), part("Calc", "libreoffice-calc")];
        let one = program("/usr/lib/libreoffice/program/soffice.bin", &[]);
        assert_eq!((exe_of(&one, Some("libreoffice-calc"), &list), exe_of(&one, Some("libreoffice-writer"), &list)), ("calc.exe".into(), "writer.exe".into()));
        assert_eq!(exe_of(&one, None, &list), "writer.exe");
    }

    #[test]
    fn outputs_are_told_apart() {
        let device = |about: &str, port: &str, says: &[(&'static str, &str)]| Device { about: about.into(), port: port.into(), says: says.iter().map(|(what, is)| (*what, (*is).to_owned())).collect(), ..Default::default() };
        let alpha = device("Harbour H1 Wireless Analog Stereo", "analog-output", &[("device.form_factor", "headset"), ("device.profile.description", "Analog Stereo")]);
        assert_eq!((kind(&alpha), short_name(&alpha)), (Kind::Headset, "Harbour H1 Wireless".into()));
        assert_eq!(kind(&device("Built-in Audio Digital Stereo (HDMI)", "hdmi-output-0", &[])), Kind::Monitor);
        assert_eq!(kind(&device("Built-in Audio Analog Stereo", "analog-output-headphones", &[])), Kind::Headset);
        assert_eq!(kind(&device("Built-in Audio Analog Stereo", "analog-output-lineout", &[])), Kind::Other);
        assert_eq!(kind(&device("Null Output", "", &[("device.class", "abstract")])), Kind::Other);
    }

    #[test]
    fn there_is_a_headset_and_there_are_speakers() {
        let one = |id: &str, kind| Output { id: id.into(), name: id.into(), kind, off: false };
        let kinds = |all: Vec<Output>| sorted(all).into_iter().map(|one| one.kind).collect::<Vec<_>>();
        assert_eq!(kinds(vec![one("a", Kind::Headset), one("b", Kind::Other)]), [Kind::Gaming, Kind::Monitor]);
        assert_eq!(kinds(vec![one("a", Kind::Headset), one("b", Kind::Other), one("c", Kind::Monitor)]), [Kind::Gaming, Kind::Other, Kind::Monitor]);
    }

    /// Only looks. Run it by name.
    #[test]
    #[ignore]
    fn this_computer() {
        let mut pc = Pc::new();
        println!("{:#?}\n{:?}\n{:?}", pc.outputs(), pc.sound(), pc.mics());
        for one in pc.list() {
            println!("{} {} {:?}", one.app.name, one.app.exe, one.app.id);
        }
    }
}
