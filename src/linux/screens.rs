//! Which screens are on, and where they stand. Each kind of desktop has its own way to change that, and all of them only until the next
//! start, so that a restart always brings back the screens there were.

use super::desk::{Line, is_wayland};
use crate::{disk, system::{Done, Layout, Trouble}, windows_system::failed};
use popup::{around, platform};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf, process::{Command, Stdio}};
use x11rb::protocol::randr::{self, ConnectionExt as _};

/// How a screen is set up while it's on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Set {
    plug: String,
    x: i32,
    y: i32,
    /// How much of the desktop it shows.
    wide: i32,
    high: i32,
    /// What the desktop calls how many dots it has and how fast it is.
    mode: String,
    #[serde(default)]
    rate: f64,
    #[serde(default = "one")]
    scale: f64,
    #[serde(default)]
    turn: u32,
    #[serde(default)]
    main: bool,
}

fn one() -> f64 {
    1.0
}

/// A screen that's plugged in, whether it's on, and how it's set up or would be.
#[derive(Clone, Debug, PartialEq)]
struct Plug {
    on: bool,
    set: Set,
}

// ------------------------------------------------------------ what's wanted

fn set_up(all: &[Plug]) -> Vec<Set> {
    all.iter().filter(|one| one.on).map(|one| one.set.clone()).collect()
}

/// Only the main one. Never none at all.
fn main_of(all: &[Plug]) -> Option<Set> {
    let on = set_up(all);
    let main = on.iter().find(|one| one.main).or(on.first())?;
    Some(Set { x: 0, y: 0, main: true, ..main.clone() })
}

/// All of them: the way they stood the last time, or each new one to the right of the others.
fn everything(all: &[Plug], before: Option<Vec<Set>>) -> Vec<Set> {
    let here = |set: &Set| all.iter().any(|one| one.set.plug == set.plug);
    if let Some(before) = before.filter(|before| before.len() >= all.len() && before.iter().all(here)) {
        return before;
    }
    let mut out = set_up(all);
    for one in all.iter().filter(|one| !one.on) {
        let right = out.iter().map(|set| set.x + set.wide).max().unwrap_or(0);
        out.push(Set { x: right, y: 0, main: out.is_empty(), ..one.set.clone() });
    }
    out
}

/// Of a layout that was kept, what can still be had.
fn possible(all: &[Plug], wanted: &[Set]) -> Vec<Set> {
    wanted.iter().filter(|set| all.iter().any(|one| one.set.plug == set.plug)).cloned().collect()
}

// ------------------------------------------------------------ each desktop's way

#[derive(Clone, Copy, PartialEq)]
enum Desktop {
    X,
    Gnome,
    Kde,
    Other,
}

fn desktop() -> Desktop {
    let name = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    match () {
        _ if !is_wayland() => Desktop::X,
        _ if name.contains("gnome") || name.contains("unity") => Desktop::Gnome,
        _ if name.contains("kde") => Desktop::Kde,
        _ => Desktop::Other,
    }
}

fn read() -> Option<Vec<Plug>> {
    match desktop() {
        Desktop::X => read_x(&Line::new()?),
        Desktop::Gnome => gnome::read().ok().map(|(_, all)| all),
        Desktop::Kde => read_kde(&said("kscreen-doctor", &["-j".into()])?),
        Desktop::Other => None,
    }
}

fn write(all: &[Plug], wanted: &[Set]) -> Done {
    if wanted.is_empty() {
        return Err(failed("no screen would be left"));
    }
    let done = match desktop() {
        Desktop::X => said("xrandr", &words_x(all, wanted)).is_some(),
        Desktop::Gnome => gnome::write(wanted).is_ok(),
        Desktop::Kde => said("kscreen-doctor", &words_kde(all, wanted)).is_some(),
        Desktop::Other => false,
    };
    if done { Ok(()) } else { Err(failed("the desktop refused")) }
}

fn said(program: &str, words: &[String]) -> Option<String> {
    around::find_program(program)?;
    let said = Command::new(program).args(words).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    said.status.success().then(|| String::from_utf8_lossy(&said.stdout).into_owned())
}

fn read_x(line: &Line) -> Option<Vec<Plug>> {
    let (line, root) = line.line();
    let all = line.randr_get_screen_resources_current(root).ok()?.reply().ok()?;
    let main = line.randr_get_output_primary(root).ok().and_then(|asked| asked.reply().ok()).map_or(0, |it| it.output);
    let mut names = HashMap::new();
    let mut at = 0;
    for mode in &all.modes {
        let end = at + usize::from(mode.name_len);
        let whole = f64::from(mode.htotal) * f64::from(mode.vtotal);
        names.insert(mode.id, (String::from_utf8_lossy(all.names.get(at..end)?).into_owned(), if whole > 0.0 { f64::from(mode.dot_clock) / whole } else { 0.0 }, mode));
        at = end;
    }
    let mut out = Vec::new();
    for output in &all.outputs {
        let Some(about) = line.randr_get_output_info(*output, all.config_timestamp).ok().and_then(|asked| asked.reply().ok()).filter(|about| about.connection == randr::Connection::CONNECTED) else { continue };
        let now = (about.crtc != 0).then(|| line.randr_get_crtc_info(about.crtc, all.config_timestamp).ok()?.reply().ok()).flatten().filter(|now| now.mode != 0);
        // The ones it likes best come first.
        let Some((name, rate, mode)) = now.as_ref().map(|now| now.mode).or(about.modes.first().copied()).and_then(|mode| names.get(&mode)) else { continue };
        let set = Set {
            plug: String::from_utf8_lossy(&about.name).into_owned(),
            x: now.as_ref().map_or(0, |now| now.x.into()),
            y: now.as_ref().map_or(0, |now| now.y.into()),
            wide: now.as_ref().map_or(mode.width, |now| now.width).into(),
            high: now.as_ref().map_or(mode.height, |now| now.height).into(),
            mode: name.clone(),
            rate: *rate,
            scale: 1.0,
            turn: now.as_ref().map_or(1, |now| u32::from(u16::from(now.rotation)) & 15),
            main: *output == main,
        };
        out.push(Plug { on: now.is_some(), set });
    }
    Some(out)
}

fn words_x(all: &[Plug], wanted: &[Set]) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for one in wanted {
        words.extend(["--output".into(), one.plug.clone(), "--mode".into(), one.mode.clone()]);
        if one.rate > 0.0 {
            words.extend(["--rate".into(), format!("{:.2}", one.rate)]);
        }
        let turn = match one.turn {
            2 => "left",
            4 => "inverted",
            8 => "right",
            _ => "normal",
        };
        words.extend(["--pos".into(), format!("{}x{}", one.x, one.y), "--rotate".into(), turn.into()]);
        if one.main {
            words.push("--primary".into());
        }
    }
    for one in off(all, wanted) {
        words.extend(["--output".into(), one.into(), "--off".into()]);
    }
    words
}

/// Those that are to go off.
fn off<'a>(all: &'a [Plug], wanted: &'a [Set]) -> impl Iterator<Item = &'a str> {
    all.iter().filter(|one| one.on && wanted.iter().all(|set| set.plug != one.set.plug)).map(|one| one.set.plug.as_str())
}

fn read_kde(said: &str) -> Option<Vec<Plug>> {
    let all: serde_json::Value = serde_json::from_str(&said[said.find('{')?..]).ok()?;
    let plug = |one: &serde_json::Value| {
        let text = |at: &serde_json::Value| at.as_str().map(str::to_owned).or_else(|| at.as_i64().map(|n| n.to_string())).unwrap_or_default();
        if !one["connected"].as_bool()? {
            return None;
        }
        let on = one["enabled"].as_bool()?;
        let now = text(&one["currentModeId"]);
        let modes = one["modes"].as_array()?;
        let mode = modes.iter().find(|mode| on && text(&mode["id"]) == now).or_else(|| {
            let best = one["preferredModes"].as_array().and_then(|all| all.first()).map(text);
            modes.iter().find(|mode| Some(text(&mode["id"])) == best)
        }).or(modes.first())?;
        let scale = one["scale"].as_f64().filter(|scale| *scale > 0.0).unwrap_or(1.0);
        let turn = one["rotation"].as_u64().unwrap_or(1) as u32;
        let size = |what: &str| (mode["size"][what].as_f64().unwrap_or(0.0) / scale).round() as i32;
        let (wide, high) = if matches!(turn, 2 | 8) { (size("height"), size("width")) } else { (size("width"), size("height")) };
        let main = one["priority"].as_i64() == Some(1) || one["primary"].as_bool() == Some(true);
        let at = |what: &str| one["pos"][what].as_i64().unwrap_or(0) as i32;
        Some(Plug { on, set: Set { plug: text(&one["name"]), x: at("x"), y: at("y"), wide, high, mode: text(&mode["id"]), rate: mode["refreshRate"].as_f64().unwrap_or(0.0), scale, turn, main: main && on } })
    };
    Some(all["outputs"].as_array()?.iter().filter_map(plug).collect())
}

fn words_kde(all: &[Plug], wanted: &[Set]) -> Vec<String> {
    let mut words = Vec::new();
    let mut next = 2;
    for one in wanted {
        let turn = match one.turn {
            2 => "left",
            4 => "inverted",
            8 => "right",
            _ => "none",
        };
        let first = if one.main { 1 } else { next += 1; next - 1 };
        words.extend([format!("enable"), format!("mode.{}", one.mode), format!("position.{},{}", one.x, one.y), format!("scale.{}", one.scale), format!("rotation.{turn}"), format!("priority.{first}")].map(|what| format!("output.{}.{what}", one.plug)));
    }
    words.extend(off(all, wanted).map(|one| format!("output.{one}.disable")));
    words
}

mod gnome {
    use super::{Plug, Set};
    use std::collections::HashMap;
    use zbus::{blocking::Connection, zvariant::{OwnedValue, Value}};

    const NAME: &str = "org.gnome.Mutter.DisplayConfig";
    const PATH: &str = "/org/gnome/Mutter/DisplayConfig";
    type Id = (String, String, String, String);
    type More = HashMap<String, OwnedValue>;
    type Mode = (String, i32, i32, f64, f64, Vec<f64>, More);
    type Monitor = (Id, Vec<Mode>, More);
    type Part = (i32, i32, f64, u32, bool, Vec<Id>, More);
    type State = (u32, Vec<Monitor>, Vec<Part>, More);

    pub fn read() -> zbus::Result<(u32, Vec<Plug>)> {
        let said = Connection::session()?.call_method(Some(NAME), PATH, Some(NAME), "GetCurrentState", &())?;
        Ok(understood(said.body().deserialize::<State>()?))
    }

    pub(super) fn understood((number, monitors, parts, more): State) -> (u32, Vec<Plug>) {
        // Newer ones count in points that are as big on every screen, older ones in dots.
        let in_points = more.get("layout-mode").and_then(|mode| u32::try_from(mode).ok()) != Some(2);
        let yes = |more: &More, name: &str| more.get(name).and_then(|value| bool::try_from(value).ok()) == Some(true);
        let plug = |((plug, ..), modes, _): &Monitor| {
            let part = parts.iter().find(|part| part.5.iter().any(|one| one.0 == *plug));
            let mode = modes.iter().find(|mode| part.is_some() && yes(&mode.6, "is-current")).or_else(|| modes.iter().find(|mode| yes(&mode.6, "is-preferred"))).or(modes.first())?;
            let scale = part.map_or(mode.4, |part| part.2);
            let turn = part.map_or(0, |part| part.3);
            let size = |dots: i32| if in_points && scale > 0.0 { (f64::from(dots) / scale).round() as i32 } else { dots };
            let (wide, high) = if turn % 2 == 1 { (size(mode.2), size(mode.1)) } else { (size(mode.1), size(mode.2)) };
            Some(Plug { on: part.is_some(), set: Set { plug: plug.clone(), x: part.map_or(0, |part| part.0), y: part.map_or(0, |part| part.1), wide, high, mode: mode.0.clone(), rate: mode.3, scale, turn, main: part.is_some_and(|part| part.4) } })
        };
        (number, monitors.iter().filter_map(plug).collect())
    }

    pub fn write(wanted: &[Set]) -> zbus::Result<()> {
        // The number says that nothing has changed since.
        let (number, _) = read()?;
        type Wanted<'a> = (i32, i32, f64, u32, bool, Vec<(&'a str, &'a str, HashMap<&'a str, Value<'a>>)>);
        let parts: Vec<Wanted<'_>> = wanted.iter().map(|one| (one.x, one.y, one.scale, one.turn, one.main, vec![(one.plug.as_str(), one.mode.as_str(), HashMap::new())])).collect();
        const FOR_NOW: u32 = 1;
        Connection::session()?.call_method(Some(NAME), PATH, Some(NAME), "ApplyMonitorsConfig", &(number, FOR_NOW, parts, HashMap::<&str, Value<'_>>::new())).map(drop)
    }
}

// ------------------------------------------------------------ all of it

/// How they stood when there was more than one, for turning them on again.
fn kept() -> PathBuf {
    platform::data_folder().join("screens.json")
}

pub fn layout() -> Option<Layout> {
    let on = set_up(&read()?);
    Some(Layout { screens: on.len(), details: serde_json::to_string(&on).ok()? })
}

pub fn connected() -> usize {
    read().map_or(0, |all| all.len())
}

pub fn all_screens() -> Done {
    let all = read().ok_or_else(|| failed("the desktop didn't say"))?;
    let before = std::fs::read(kept()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    write(&all, &everything(&all, before))
}

pub fn main_only() -> Done {
    let all = read().ok_or_else(|| failed("the desktop didn't say"))?;
    let on = set_up(&all);
    if on.len() > 1 && let Ok(bytes) = serde_json::to_vec(&on) {
        // Only a help for the next time.
        let _ = disk::write(&kept(), &bytes);
    }
    write(&all, main_of(&all).as_slice())
}

pub fn set_layout(to: &Layout) -> Done {
    let wanted: Vec<Set> = serde_json::from_str(&to.details).map_err(|_| failed("unreadable"))?;
    let all = read().ok_or_else(|| failed("the desktop didn't say"))?;
    let wanted = possible(&all, &wanted);
    if wanted.is_empty() { Err(Trouble::Missing) } else { write(&all, &wanted) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plug(name: &str, x: i32, wide: i32, on: bool, main: bool) -> Plug {
        Plug { on, set: Set { plug: name.into(), x, y: 0, wide, high: 1080, mode: format!("{wide}x1080"), rate: 59.951, scale: 1.0, turn: 1, main } }
    }

    #[test]
    fn only_the_main_one_stays_and_never_none() {
        let all = [plug("DP-1", 0, 1920, true, false), plug("DP-2", 1920, 2560, true, true), plug("HDMI-1", 0, 1280, false, false)];
        let main = main_of(&all).unwrap();
        assert_eq!((main.plug.as_str(), main.x, main.main), ("DP-2", 0, true));
        assert_eq!(words_x(&all, &[main]).join(" "), "--output DP-2 --mode 2560x1080 --rate 59.95 --pos 0x0 --rotate normal --primary --output DP-1 --off");
        assert!(main_of(&all[2..]).is_none() && write(&all, &[]).is_err());
    }

    #[test]
    fn they_come_back_the_way_they_stood() {
        let all = [plug("DP-1", 0, 1920, true, true), plug("DP-2", 0, 2560, false, false)];
        // Nobody knows how it was: to the right of the others.
        let fresh = everything(&all, None);
        assert_eq!(fresh.iter().map(|one| (one.plug.as_str(), one.x, one.main)).collect::<Vec<_>>(), [("DP-1", 0, true), ("DP-2", 1920, false)]);
        let left = vec![Set { x: -2560, ..all[1].set.clone() }, all[0].set.clone()];
        assert_eq!(everything(&all, Some(left.clone())), left);
        // One of those isn't there any more.
        let gone = vec![all[0].set.clone(), plug("DP-9", 1920, 800, true, false).set];
        assert_eq!(everything(&all, Some(gone.clone())), fresh);
        assert_eq!(possible(&all, &gone), [all[0].set.clone()]);
    }

    #[test]
    fn what_kde_says_is_understood() {
        let said = r#"{"outputs":[{"connected":true,"enabled":true,"name":"DP-1","currentModeId":"3","modes":[{"id":"3","name":"2560x1440@60","refreshRate":59.95,"size":{"width":2560,"height":1440}}],"pos":{"x":0,"y":0},"scale":1.25,"rotation":1,"priority":1},
            {"connected":true,"enabled":false,"name":"HDMI-A-1","currentModeId":"","modes":[{"id":"7","refreshRate":30,"size":{"width":800,"height":600}},{"id":"8","refreshRate":60,"size":{"width":1920,"height":1080}}],"preferredModes":["8"],"pos":{"x":0,"y":0},"scale":1,"rotation":1,"priority":0},
            {"connected":false,"enabled":false,"name":"DP-2","modes":[]}]}"#;
        let all = read_kde(said).unwrap();
        assert_eq!(all.iter().map(|one| (one.set.plug.as_str(), one.on, one.set.wide, one.set.mode.as_str(), one.set.main)).collect::<Vec<_>>(), [("DP-1", true, 2048, "3", true), ("HDMI-A-1", false, 1920, "8", false)]);
        assert_eq!(words_kde(&all, &everything(&all, None))[6..].join(" "), "output.HDMI-A-1.enable output.HDMI-A-1.mode.8 output.HDMI-A-1.position.2048,0 output.HDMI-A-1.scale.1 output.HDMI-A-1.rotation.none output.HDMI-A-1.priority.2");
        assert_eq!(words_kde(&[all[0].clone(), plug("X", 0, 9, true, false)], &[all[0].set.clone()]).last().unwrap(), "output.X.disable");
    }

    #[test]
    fn what_gnome_says_is_understood() {
        let yes = |name: &str| HashMap::from([(name.to_owned(), zbus::zvariant::OwnedValue::from(true))]);
        let id = |plug: &str| (plug.to_owned(), "GSM".to_owned(), "LG".to_owned(), "1".to_owned());
        let mode = |name: &str, wide, more| (name.to_owned(), wide, 1000, 60.0, 1.0, vec![1.0, 2.0], more);
        let monitors = vec![(id("DP-1"), vec![mode("a", 1000, HashMap::new()), mode("b", 2000, yes("is-current"))], HashMap::new()), (id("DP-2"), vec![mode("c", 800, HashMap::new()), mode("d", 1600, yes("is-preferred"))], HashMap::new())];
        let parts = vec![(0, 0, 2.0, 0, true, vec![id("DP-1")], HashMap::new())];
        let (number, all) = gnome::understood((9, monitors, parts, HashMap::new()));
        assert_eq!((number, all.iter().map(|one| (one.on, one.set.mode.as_str(), one.set.wide, one.set.scale, one.set.main)).collect::<Vec<_>>()), (9, vec![(true, "b", 1000, 2.0, true), (false, "d", 1600, 1.0, false)]));
    }
}
