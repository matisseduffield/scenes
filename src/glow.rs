//! How bright each monitor is. A monitor is known by its model and serial number, so it's the same one wherever it's plugged in.

use crate::{
    dim::Moment,
    places::{Area, Desk},
    scene::{Kept, Scene},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Ready(u8),
    /// It's connected, but asleep, or it doesn't let its brightness be changed.
    Silent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub answer: Answer,
}

pub trait Glow {
    /// The monitors that are on, with how bright each says it is. Every one takes a moment to answer.
    fn monitors(&mut self) -> Vec<Monitor>;
    /// Only which ones are on, which is quick.
    fn present(&mut self) -> Vec<String>;
    fn moment(&mut self) -> Moment;
}

/// A monitor that has been here, so that it still has a name while it's away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub id: String,
    pub name: String,
    /// Whether it has ever said how bright it is.
    #[serde(default)]
    pub answers: bool,
    /// The part of the desktop it had when it was last here, for drawing it.
    #[serde(default)]
    pub area: Option<Area>,
    #[serde(default)]
    pub main: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Ready(u8),
    /// It answered before, so it's asleep or busy.
    Asleep,
    /// It never has.
    Locked,
    Away,
}

/// One slider. Anything but `Ready` is greyed out, and keeps its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub state: State,
}

/// The monitors to show: those that are here first, in Windows' order, then those that were.
pub fn rows(known: &[Known], here: &[Monitor]) -> Vec<Row> {
    let answered = |id: &str| known.iter().any(|k| k.id == id && k.answers);
    let near = here.iter().map(|m| Row {
        id: m.id.clone(),
        name: m.name.clone(),
        state: match m.answer {
            Answer::Ready(now) => State::Ready(now),
            Answer::Silent if answered(&m.id) => State::Asleep,
            Answer::Silent => State::Locked,
        },
    });
    let gone = known.iter().filter(|k| here.iter().all(|m| m.id != k.id)).map(|k| Row { id: k.id.clone(), name: k.name.clone(), state: State::Away });
    near.chain(gone).collect()
}

impl Kept {
    /// Remembers these monitors. True if that's news and has to be saved.
    pub fn meet(&mut self, here: &[Monitor]) -> bool {
        let was = self.monitors.clone();
        for one in here {
            let answers = matches!(one.answer, Answer::Ready(_));
            match self.monitors.iter_mut().find(|k| k.id == one.id) {
                Some(known) => (known.name, known.answers) = (one.name.clone(), known.answers || answers),
                None => self.monitors.push(Known { id: one.id.clone(), name: one.name.clone(), answers, area: None, main: false }),
            }
        }
        was != self.monitors
    }

    /// Remembers where these are on the desk, and puts those that are here in front of those that were. True if that's news.
    pub fn seat(&mut self, desks: &[Desk]) -> bool {
        let was = self.monitors.clone();
        for desk in desks {
            if let Some(known) = self.monitors.iter_mut().find(|k| k.id == desk.id) {
                (known.area, known.main) = (Some(desk.whole), desk.main);
            }
        }
        self.monitors.sort_by_key(|k| desks.iter().all(|d| d.id != k.id));
        was != self.monitors
    }
}

impl Scene {
    /// How bright this scene wants a monitor. One without a value of its own gets the one for all of them, which is also all that
    /// files from before have.
    pub fn level(&self, monitor: &str) -> Option<u8> {
        self.bright.map(|all| level(&self.levels, monitor).unwrap_or(all))
    }

    /// Turns its brightness on. Every monitor starts from how it is now, so that nothing jumps.
    pub fn light(&mut self, here: &[Monitor]) {
        if self.bright.is_some() {
            return;
        }
        let mut first = None;
        for (id, now) in here.iter().filter_map(|m| if let Answer::Ready(now) = m.answer { Some((&m.id, now)) } else { None }) {
            if level(&self.levels, id).is_none() {
                put_level(&mut self.levels, id, now);
            }
            first = first.or(level(&self.levels, id));
        }
        self.bright = first.or(Some(60));
    }

    pub fn set_level(&mut self, monitor: &str, to: u8) {
        self.bright.get_or_insert(to);
        put_level(&mut self.levels, monitor, to);
    }
}

pub(crate) fn level(all: &[(String, u8)], monitor: &str) -> Option<u8> {
    all.iter().find(|(id, _)| id == monitor).map(|(_, to)| *to)
}

pub(crate) fn put_level(all: &mut Vec<(String, u8)>, monitor: &str, to: u8) {
    match all.iter_mut().find(|(id, _)| id == monitor) {
        Some((_, was)) => *was = to.min(100),
        None => all.push((monitor.to_owned(), to.min(100))),
    }
}

/// A name for the monitor that describes itself like this. The serial number only goes in scrambled, as scenes can be saved to a
/// file and given to someone. A monitor without one is told apart by `plug`, where it's plugged in.
pub fn identity(edid: &[u8], plug: &str) -> Option<String> {
    if edid.len() < 128 || edid[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return None;
    }
    let maker = u16::from_be_bytes([edid[8], edid[9]]);
    let letter = |by: u16| char::from(b'@' + (maker >> by & 31) as u8);
    let model = format!("{}{}{}{:04X}", letter(10), letter(5), letter(0), u16::from_le_bytes([edid[10], edid[11]]));
    let number = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    let text = [54, 72, 90, 108].into_iter().map(|at| &edid[at..at + 18]).find(|d| d[..5] == [0, 0, 0, 0xFF, 0]).map(|d| d[5..].split(|b| *b == b'\n').next().unwrap_or_default().trim_ascii());
    let mut own = edid[12..18].to_vec();
    own.extend(text.unwrap_or_default());
    if matches!(number, 0 | 0x0101_0101) && text.is_none_or(|t| t.iter().all(|b| *b == b'0')) {
        own.extend(plug.to_lowercase().bytes());
    }
    // FNV, which is the same in every version of Rust.
    let mixed = own.iter().fold(0xCBF2_9CE4_8422_2325_u64, |all, b| (all ^ u64::from(*b)).wrapping_mul(0x0100_0000_01B3));
    Some(format!("{model}-{mixed:016x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid(number: u32, text: Option<&str>) -> Vec<u8> {
        let mut all = vec![0; 128];
        all[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        // GSM, 5CEA.
        all[8..12].copy_from_slice(&[0x1E, 0x6D, 0xEA, 0x5C]);
        all[12..16].copy_from_slice(&number.to_le_bytes());
        (all[16], all[17]) = (12, 35);
        if let Some(text) = text {
            all[90..95].copy_from_slice(&[0, 0, 0, 0xFF, 0]);
            all[95..95 + text.len()].copy_from_slice(text.as_bytes());
            all[95 + text.len()] = b'\n';
        }
        all
    }

    #[test]
    fn a_monitor_is_the_same_one_in_another_plug() {
        let one = identity(&edid(77, Some("404NTAB1C234")), "here").unwrap();
        assert!(one.starts_with("GSM5CEA-"), "{one}");
        assert_eq!(identity(&edid(77, Some("404NTAB1C234")), "there").unwrap(), one);
        assert!(!one.contains("404NT"), "the serial number itself isn't in it");
        assert_ne!(identity(&edid(78, Some("404NTAB1C234")), "here").unwrap(), one);
        assert_ne!(identity(&edid(77, Some("404NTAB1C235")), "here").unwrap(), one);
        assert_eq!(identity(&edid(77, None), "here"), identity(&edid(77, None), "there"));
    }

    #[test]
    fn two_without_a_number_are_told_apart_by_their_plug() {
        for none in [edid(0, None), edid(0x0101_0101, None), edid(0, Some("000000"))] {
            assert_ne!(identity(&none, "here"), identity(&none, "there"));
            assert_eq!(identity(&none, "HERE"), identity(&none, "here"));
        }
        assert_eq!(identity(&[0; 128], "here"), None);
        assert_eq!(identity(&edid(1, None)[..100], "here"), None);
    }
}
