//! How bright the screens are. The one of a laptop is asked through the system, and others through `ddcutil` if that's there: it speaks to
//! a monitor over its cable, as its own buttons would.

use super::desk::{Shown, is_built_in};
use crate::{glow::identity, system::{Done, Trouble}, windows_system::failed};
use popup::around;
use std::{fs, path::PathBuf, process::{Command, Stdio}};

#[derive(Clone, Debug, PartialEq)]
enum Way {
    /// The folder of a laptop's screen.
    Panel(PathBuf),
    /// The number of the line to a monitor.
    Cable(u32),
}

/// What was found the last time, for as long as the same screens are on. Looking for them takes a second.
#[derive(Default)]
pub struct Lights(Option<(Vec<String>, Vec<(String, Way)>)>);

fn number(path: PathBuf) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// How bright that is from 0 to 100, and back. To the nearest, or it would be a little darker every time it gets back what it had.
fn percent((least, now, most): (u32, u32, u32)) -> u8 {
    ((u64::from(now.clamp(least, most) - least) * 200 / u64::from(most - least) + 1) / 2) as u8
}

fn own_steps(least: u32, most: u32, to: u8) -> u32 {
    least + ((u64::from(most - least) * u64::from(to.min(100)) + 50) / 100) as u32
}

/// The laptop's screen. What the firmware offers comes before the graphics card's own.
fn panel() -> Option<PathBuf> {
    let mut all: Vec<PathBuf> = fs::read_dir("/sys/class/backlight").ok()?.flatten().map(|one| one.path()).collect();
    all.sort_by_key(|at| match fs::read_to_string(at.join("type")).unwrap_or_default().trim() {
        "firmware" => 0,
        "platform" => 1,
        _ => 2,
    });
    all.into_iter().find(|at| number(at.join("max_brightness")).is_some_and(|most| most > 1))
}

fn ddc(words: &[&str]) -> Option<String> {
    around::find_program("ddcutil")?;
    let said = Command::new("ddcutil").args(words).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    said.status.success().then(|| String::from_utf8_lossy(&said.stdout).into_owned())
}

/// The lines to monitors, each with the socket it goes to: `/dev/i2c-5` and `card1-DP-1`.
fn cables(said: &str) -> Vec<(u32, String)> {
    let (mut all, mut line) = (Vec::new(), None);
    for words in said.lines() {
        // One that doesn't answer is listed too, as "Invalid display".
        if !words.starts_with(' ') {
            line = None;
        }
        let Some((what, is)) = words.split_once(':') else { continue };
        match what.trim().to_lowercase().as_str() {
            "i2c bus" => line = is.trim().strip_prefix("/dev/i2c-").and_then(|n| n.parse().ok()),
            "drm connector" | "drm_connector" => all.extend(line.map(|line| (line, is.trim().to_owned()))),
            _ => {}
        }
    }
    all
}

/// "VCP 10 C 75 100": how bright it is, and the most it can be.
fn level(said: &str) -> Option<(u32, u32, u32)> {
    let words: Vec<&str> = said.lines().find(|line| line.starts_with("VCP 10 "))?.split_whitespace().collect();
    let (now, most) = (words.get(3)?.parse().ok()?, words.get(4)?.parse().ok()?);
    (words[2] == "C" && most > 0).then_some((0, now, most))
}

impl Way {
    fn now(&self) -> Option<(u32, u32, u32)> {
        match self {
            Self::Panel(at) => {
                let most = number(at.join("max_brightness"))?;
                // At nought many go out altogether.
                Some(((most / 100).max(1), number(at.join("brightness"))?, most)).filter(|(least, _, most)| most > least)
            }
            Self::Cable(line) => level(&ddc(&["getvcp", "10", "--terse", "--bus", &line.to_string()])?),
        }
    }

    fn set(&self, to: u32) -> bool {
        match self {
            Self::Panel(at) => {
                let name = at.file_name().unwrap_or_default().to_string_lossy().into_owned();
                // Whoever sits at the computer may do this, without being asked for a password.
                let asked = zbus::blocking::Connection::system().and_then(|line| line.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1/session/auto", Some("org.freedesktop.login1.Session"), "SetBrightness", &("backlight", name, to)));
                asked.is_ok() || fs::write(at.join("brightness"), to.to_string()).is_ok()
            }
            Self::Cable(line) => ddc(&["setvcp", "10", &to.to_string(), "--bus", &line.to_string()]).is_some(),
        }
    }
}

fn find(shown: &[Shown]) -> Vec<(String, Way)> {
    let mut all: Vec<(String, Way)> = Vec::new();
    if let Some((one, at)) = shown.iter().find(|one| is_built_in(&one.plug)).zip(panel()) {
        all.push((one.id.clone(), Way::Panel(at)));
    }
    if shown.iter().any(|one| !is_built_in(&one.plug)) {
        for (line, socket) in cables(&ddc(&["detect", "--terse"]).unwrap_or_default()) {
            let plug = socket.split_once('-').map_or("", |(_, plug)| plug);
            // The screen's own word for a socket may be another one than the system's, so what the monitor says of itself counts.
            let its = fs::read(format!("/sys/class/drm/{socket}/edid")).ok().and_then(|edid| identity(&edid, plug));
            if let Some(one) = shown.iter().find(|one| Some(&one.id) == its.as_ref()).or_else(|| shown.iter().find(|one| one.plug == plug)) {
                all.push((one.id.clone(), Way::Cable(line)));
            }
        }
    }
    all
}

impl Lights {
    fn known(&mut self, shown: &[Shown]) -> &[(String, Way)] {
        let ids: Vec<String> = shown.iter().map(|one| one.id.clone()).collect();
        if self.0.as_ref().is_none_or(|(before, _)| *before != ids) {
            self.0 = Some((ids, find(shown)));
        }
        self.0.as_ref().map_or(&[], |(_, all)| all)
    }

    pub fn all(&mut self, shown: &[Shown]) -> Vec<(String, u8)> {
        let all: Vec<_> = self.known(shown).iter().filter_map(|(id, way)| Some((id.clone(), percent(way.now()?)))).collect();
        // One that has only just come on may not answer yet, and is looked for again.
        if all.len() < self.0.as_ref().map_or(0, |(_, known)| known.len()) {
            self.0 = None;
        }
        all
    }

    pub fn set(&mut self, shown: &[Shown], id: &str, to: u8) -> Done {
        let (_, way) = self.known(shown).iter().find(|(known, _)| known == id).cloned().ok_or(Trouble::Missing)?;
        match way.now() {
            Some((least, _, most)) if way.set(own_steps(least, most, to)) => Ok(()),
            _ => Err(failed("it doesn't listen")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ddcutil_says_is_understood() {
        let said = "Display 1\n   I2C bus:          /dev/i2c-5\n   DRM connector:    card1-DP-1\n   Monitor:          GSM:LG ULTRAGEAR+:404NTAB1C234\n\nInvalid display\n   I2C bus:          /dev/i2c-7\n   Monitor:          BOE::\n\nDisplay 2\n   I2C bus:          /dev/i2c-6\n   DRM connector:    card1-HDMI-A-1\n";
        assert_eq!(cables(said), [(5, "card1-DP-1".into()), (6, "card1-HDMI-A-1".into())]);
        assert_eq!(level("VCP 10 C 75 100\n"), Some((0, 75, 100)));
        assert!(level("VCP 10 ERR\n").is_none() && level("").is_none() && level("VCP 10 C 75 0").is_none());
    }

    #[test]
    fn a_screen_that_counts_differently_never_drifts() {
        for (least, most) in [(0, 100), (0, 255), (1, 15), (9, 937), (0, 10), (656, 65_535), (1, 2)] {
            for to in 0..=100 {
                let told = own_steps(least, most, to);
                assert!((least..=most).contains(&told));
                assert_eq!(percent((least, own_steps(least, most, percent((least, told, most))), most)), percent((least, told, most)), "{to} of {least} to {most}");
            }
            assert_eq!((percent((least, least, most)), percent((least, most, most)), percent((least, 0, most))), (0, 100, 0));
        }
    }
}
