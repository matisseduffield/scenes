//! Going to a scene and back again. What doesn't work is left out and said, and never stops the rest.

use crate::{
    dim::Earlier,
    glow::Answer,
    places::{self, Place},
    scene::{App, Back, Kept, Now, Scene, Screens, Speaker},
    system::{Kind, Layout, Output, Sound, System, Trouble},
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How things were.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Before {
    pub sound: Option<Sound>,
    /// Every output whose volume may change has its own.
    pub volumes: Vec<(String, u8)>,
    pub layout: Option<Layout>,
    #[serde(default)]
    pub mic: Option<Sound>,
    #[serde(default)]
    pub bright: Vec<(String, u8)>,
    #[serde(default)]
    pub earlier: Earlier,
    #[serde(default)]
    pub windows: Vec<Place>,
    /// The switch this was written down for hasn't got to its end.
    #[serde(default)]
    pub half: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Closing(String),
    Sound,
    Screens,
    Opening(String),
    Windows,
}

impl Step {
    /// Which of the three parts of the bar this is in.
    pub fn part(&self) -> usize {
        match self {
            Self::Closing(_) => 0,
            Self::Sound | Self::Screens => 1,
            Self::Opening(_) | Self::Windows => 2,
        }
    }

    pub fn says(&self) -> String {
        match self {
            Self::Closing(name) => format!("Closing {name}"),
            Self::Sound => "Changing sound".into(),
            Self::Screens => "Changing screens".into(),
            Self::Opening(name) => format!("Opening {name}"),
            Self::Windows => "Placing windows".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// What was left out, in plain words.
    pub skipped: Vec<String>,
    /// Those that were asked to close and are still there.
    pub still: Vec<App>,
    /// Those that were opened just now, and whose windows still have to be put in their places.
    pub late: Vec<App>,
}

/// Steam says goodbye to its servers first, so it gets at least this long.
pub const STEAM: Duration = Duration::from_secs(20);
const LOOK_AGAIN: Duration = Duration::from_millis(200);
/// How long a screen is left alone before it's asked or told again, and how often it is. One that has only just come on may take some
/// seconds before it listens.
const WAKES: Duration = Duration::from_millis(700);
const TIMES: usize = 3;
const SLEEPY: usize = 12;
/// How long the sound of a monitor may take to be there after that has come on.
const SOUNDS: Duration = Duration::from_secs(3);

/// The outputs that could be meant by the headset or the speakers. `chosen` is the one picked by hand: if that's unplugged there's
/// none. Without it, the headset is Sonar and never the headset behind it, and the speakers are the monitor.
pub fn could_be<'a>(outputs: &'a [Output], which: Speaker, chosen: Option<&str>) -> Vec<&'a Output> {
    let kind = if which == Speaker::Headset { Kind::Gaming } else { Kind::Monitor };
    let all: Vec<_> = outputs.iter().filter(|o| chosen.map_or(o.kind == kind, |id| o.id == id)).collect();
    // Of two monitors with one switched off in Windows, it's clear which one plays.
    if all.iter().any(|o| !o.off) { all.into_iter().filter(|o| !o.off).collect() } else { all }
}

/// The one that's meant, if that's clear.
pub fn find<'a>(outputs: &'a [Output], which: Speaker, chosen: Option<&str>) -> Option<&'a Output> {
    match could_be(outputs, which, chosen)[..] {
        [one] => Some(one),
        _ => None,
    }
}

/// Where to send the sound, or why there's nowhere.
fn target(outputs: &[Output], which: Speaker, chosen: Option<&str>) -> Result<Sound, &'static str> {
    let headset = which == Speaker::Headset;
    match could_be(outputs, which, chosen)[..] {
        [] => Err(if headset { "No headset found" } else { "No speakers found" }),
        // They're either all off or none is.
        [one, ..] if one.off => Err(if headset { popup::here("Headset is off in Windows", "Headset is off") } else { popup::here("Speakers are off in Windows", "Speakers are off") }),
        [one] => {
            // Sonar has an output of its own for calls.
            let calls = outputs.iter().find(|o| one.kind == Kind::Gaming && o.kind == Kind::Chat && !o.off).unwrap_or(one);
            Ok(Sound { main: one.id.clone(), calls: calls.id.clone() })
        }
        _ => Err(if headset { "Choose a headset in General" } else { "Choose speakers in General" }),
    }
}

/// Whether there's something to close. In the tray it's as closed as its own cross makes it. Steam is told to stop in its own way, so
/// that counts until it has.
fn is_open(system: &mut dyn System, app: &App) -> bool {
    if app.exe == "steam.exe" { system.running(app) } else { system.shows(app) }
}

/// The outputs, as soon as `all` are there. Not for long, as one may not come at all.
fn awaited(system: &mut dyn System, all: impl Fn(&[Output]) -> bool) -> Vec<Output> {
    let mut waited = Duration::ZERO;
    loop {
        let outputs = system.outputs();
        if waited >= SOUNDS || all(&outputs) {
            return outputs;
        }
        system.wait(LOOK_AGAIN);
        waited += LOOK_AGAIN;
    }
}

/// Waits for these to close, all at once. Gives back those that didn't.
fn wait_for(system: &mut dyn System, mut asked: Vec<App>, patience: u8, say: &mut dyn FnMut(Step)) -> Vec<App> {
    let mut gone = Duration::ZERO;
    let patience = Duration::from_secs(patience.into());
    let limit = |app: &App| if app.exe == "steam.exe" { STEAM.max(patience) } else { patience };
    loop {
        asked.retain(|app| is_open(system, app));
        let Some(first) = asked.iter().find(|app| gone < limit(app)) else { return asked };
        say(Step::Closing(first.name.clone()));
        system.wait(LOOK_AGAIN);
        gone += LOOK_AGAIN;
    }
}

/// Those of them that are open now.
pub fn open_ones(system: &mut dyn System, apps: &[App]) -> Vec<App> {
    apps.iter().filter(|app| is_open(system, app)).cloned().collect()
}

/// Asks these to close and waits. The second time round for those that stayed open too.
pub fn close(system: &mut dyn System, apps: &[App], patience: u8, say: &mut dyn FnMut(Step)) -> Outcome {
    let mut out = Outcome::default();
    let mut asked = Vec::new();
    for app in apps {
        if !is_open(system, app) {
            continue;
        }
        say(Step::Closing(app.name.clone()));
        // Also if asking failed: it's still open, and that's what counts.
        let _ = system.ask_to_close(app);
        asked.push(app.clone());
    }
    out.still = wait_for(system, asked, patience, say);
    out
}

/// How things are now, as far as this scene would change them.
fn look(system: &mut dyn System, scene: &Scene, target: Option<&str>) -> Before {
    let mut before = Before::default();
    if scene.sound {
        before.sound = system.sound();
        let main = before.sound.as_ref().map(|s| s.main.clone());
        for id in main.as_deref().into_iter().chain(target) {
            if before.volumes.iter().all(|(known, _)| known != id)
                && let Some(volume) = system.volume(id)
            {
                before.volumes.push((id.to_owned(), volume));
            }
        }
    }
    if scene.display {
        before.layout = system.layout();
    }
    if scene.mic.is_some() {
        before.mic = system.mic();
    }
    if scene.bright.is_some() {
        before.bright = system.brightness();
    }
    if scene.puts {
        before.windows = places::before(system, &scene.windows());
    }
    before
}

/// Goes to a scene. Only with `closing` are its apps closed. `keep` is given how things were before anything changes, and if it can't keep that nothing does.
pub fn to_scene(system: &mut dyn System, scene: &Scene, kept: &Kept, closing: bool, keep: &mut dyn FnMut(&Before) -> Result<(), String>, say: &mut dyn FnMut(Step)) -> Result<Outcome, String> {
    let outputs = if scene.sound { system.outputs() } else { Vec::new() };
    let chosen = match scene.speaker {
        Speaker::Headset => kept.headset.as_deref(),
        Speaker::Speakers => kept.speakers.as_deref(),
    };
    let mut to = target(&outputs, scene.speaker, chosen);
    let mut before = look(system, scene, to.as_ref().ok().map(|to| to.main.as_str()));
    keep(&before)?;

    let mut out = if closing { close(system, &scene.closes, kept.patience, say) } else { Outcome::default() };
    // A monitor's sound is only there while it's on: one comes on before the sound changes, and goes off after that.
    let wakes = scene.display && scene.screens == Screens::Both && system.layout().is_some_and(|now| now.screens < 2);
    let lit = if wakes { system.present() } else { Vec::new() };
    let mut woken = false;
    if wakes {
        say(Step::Screens);
        woken = change_screens(system, scene.screens, &mut out);
    }
    let mut sound = scene.sound;
    if sound && woken && to.is_err() {
        // One that's switched off in Windows may not be the one that's coming.
        let there = |all: &[Output]| could_be(all, scene.speaker, chosen).iter().any(|o| !o.off || chosen.is_some());
        to = target(&awaited(system, there), scene.speaker, chosen);
        // How loud that one was is only known now, and is written down before it changes.
        if let Ok(Sound { main, .. }) = &to
            && before.volumes.iter().all(|(id, _)| id != main)
            && let Some(volume) = system.volume(main)
        {
            before.volumes.push((main.clone(), volume));
            if let Err(why) = keep(&before) {
                out.skipped.push(why);
                sound = false;
            }
        }
    }
    if sound {
        say(Step::Sound);
        match to {
            Ok(to) => {
                change_sound(system, &to, scene.volume, &mut out);
                // Someone did that, so it stays, as one that's off does.
                if scene.volume > 0 && system.muted(&to.main) {
                    out.skipped.push(if scene.speaker == Speaker::Headset { popup::here("Headset is muted in Windows", "Headset is muted") } else { popup::here("Speakers are muted in Windows", "Speakers are muted") }.into());
                }
            }
            Err(why) => out.skipped.push(why.into()),
        }
    }
    if scene.display && !wakes {
        say(Step::Screens);
        change_screens(system, scene.screens, &mut out);
    }
    if let Some(mic) = &scene.mic {
        say(Step::Sound);
        match system.mics().iter().find(|m| m.id == *mic) {
            None => out.skipped.push("No microphone found".into()),
            Some(m) if m.off => out.skipped.push(popup::here("Microphone is off in Windows", "Microphone is off").into()),
            Some(_) => {
                let to = Sound { main: mic.clone(), calls: mic.clone() };
                if system.mic().as_ref() != Some(&to) && system.set_mic(&to).is_err() {
                    out.skipped.push(popup::here("Windows kept the old microphone", "The microphone didn’t change").into());
                }
            }
        }
    }
    if let Some(bright) = scene.bright {
        let fresh = |id: &str| woken && lit.iter().all(|l| l != id) && kept.monitors.iter().all(|k| k.id != id || k.answers);
        let mut here = system.monitors();
        for _ in 1..SLEEPY {
            if here.iter().all(|m| m.answer != Answer::Silent || !fresh(&m.id)) {
                break;
            }
            system.wait(WAKES);
            here = system.monitors();
        }
        // How bright one was that has only come on now is written down before it changes, as with the sound.
        let later: Vec<(String, u8)> = here.iter().filter_map(|m| if let Answer::Ready(now) = m.answer { Some((m.id.clone(), now)) } else { None }).filter(|(id, _)| woken && before.bright.iter().all(|(known, _)| known != id)).collect();
        if !later.is_empty() {
            before.bright.extend(later);
            if let Err(why) = keep(&before) {
                out.skipped.push(why);
                here.clear();
            }
        }
        let (ready, silent): (Vec<_>, Vec<_>) = here.into_iter().partition(|m| m.answer != Answer::Silent);
        let screens: Vec<(String, u8)> = ready.into_iter().map(|m| (scene.level(&m.id).unwrap_or(bright), m.id)).map(|(to, id)| (id, to)).collect();
        if screens.is_empty() || !change_brightness(system, &screens, &fresh).is_empty() {
            out.skipped.push("The brightness didn’t change".into());
        } else {
            // Only of one that was given a value of its own is it expected.
            let meant = silent.into_iter().filter(|m| scene.levels.iter().any(|(id, _)| *id == m.id));
            out.skipped.extend(meant.map(|m| format!("{} didn’t change its brightness", m.name)));
        }
    }
    for app in &scene.opens {
        // One without a window brings it back when it's opened again.
        if system.shows(app) {
            continue;
        }
        say(Step::Opening(app.name.clone()));
        match system.open(app) {
            // One without a file is only known by its window.
            Ok(()) if scene.puts && scene.windows().iter().any(|p| p.exe == app.exe || app.exe.is_empty()) => out.late.push(app.clone()),
            Ok(()) => {}
            Err(Trouble::Missing) => out.skipped.push(format!("{} isn’t installed", app.name)),
            Err(Trouble::Failed(_)) => out.skipped.push(format!("{} didn’t open", app.name)),
        }
    }
    if scene.puts && !scene.windows().is_empty() {
        say(Step::Windows);
        if scene.display {
            places::steady(system);
        }
        let there: Vec<Place> = scene.windows().into_iter().filter(|p| out.late.iter().all(|app| app.exe != p.exe)).collect();
        // Turned off by this very scene, it isn't news.
        if !(scene.display && scene.screens == Screens::Main) && places::astray(system, &there) {
            out.skipped.push("A monitor isn’t on, so its windows went to the main one".into());
        }
        out.skipped.extend(places::put(system, &there, &[], &scene.opens, places::SOON, &|| true));
    }
    Ok(out)
}

/// The windows of apps that were only just opened. This may take a while, and stops as soon as `go` says no.
pub fn late(system: &mut dyn System, scene: &Scene, late: &[App], go: &dyn Fn() -> bool) -> Vec<String> {
    let places: Vec<Place> = scene.windows().into_iter().filter(|p| late.iter().any(|app| app.exe == p.exe || app.exe.is_empty())).collect();
    places::put(system, &places, late, &scene.opens, places::LATE, go)
}

fn change_sound(system: &mut dyn System, to: &Sound, volume: u8, out: &mut Outcome) {
    let there = system.sound().is_some_and(|now| now.main == to.main);
    // The volume first, so that nothing is loud for a moment.
    let loud = system.set_volume(&to.main, volume);
    // Calls stay where they are if the sound is there already.
    if !there && system.set_sound(to).is_err() {
        out.skipped.push(popup::here("Windows kept the old sound output", "The sound output didn’t change").into());
    } else if loud.is_err() {
        out.skipped.push("The volume didn’t change".into());
    }
}

/// True if a screen has come on.
fn change_screens(system: &mut dyn System, to: Screens, out: &mut Outcome) -> bool {
    let on = system.layout().map_or(0, |l| l.screens);
    let done = match to {
        Screens::Both if on >= 2 => Ok(()),
        Screens::Both if system.connected() < 2 => Err(Trouble::Missing),
        Screens::Both => system.all_screens(),
        Screens::Main if on == 1 => Ok(()),
        Screens::Main => system.main_only(),
    };
    match done {
        Ok(()) => return to == Screens::Both && on < 2,
        Err(Trouble::Missing) => out.skipped.push("No second screen found".into()),
        Err(Trouble::Failed(_)) => out.skipped.push("The screens didn’t change".into()),
    }
    false
}

/// A screen may not listen at once, so it's told a few times, and more often if it's a `fresh` one. Gives back those that didn't.
fn change_brightness(system: &mut dyn System, to: &[(String, u8)], fresh: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut left = to.to_vec();
    for again in 0..SLEEPY {
        if again >= TIMES && !left.iter().any(|(screen, _)| fresh(screen)) {
            break;
        }
        if again > 0 {
            system.wait(WAKES);
        }
        left.retain(|(screen, bright)| system.set_brightness(screen, *bright).is_err());
        if left.is_empty() {
            break;
        }
    }
    left.into_iter().map(|(screen, _)| screen).collect()
}

/// Puts sound, volume and screens back. Apps stay how they are.
pub fn back(system: &mut dyn System, before: &Before, say: &mut dyn FnMut(Step)) -> Outcome {
    let mut out = Outcome::default();
    // As above, a screen comes on before the sound changes and goes off after that.
    let wakes = before.layout.as_ref().is_some_and(|to| system.layout().is_some_and(|now| now.screens < to.screens));
    let lit = if wakes { system.present() } else { Vec::new() };
    let woken = wakes && screens_back(system, before, say, &mut out);
    if before.sound.is_some() || !before.volumes.is_empty() {
        sound_back(system, before, woken, say, &mut out);
    }
    if !wakes {
        // One that goes off now has to be told while it's still on.
        bright_back(system, before, &|_| false, &mut out);
        screens_back(system, before, say, &mut out);
    }
    if let Some(mic) = &before.mic
        && system.mic().as_ref() != Some(mic)
        && system.set_mic(mic).is_err()
    {
        out.skipped.push("The old microphone isn’t there".into());
    }
    if wakes {
        bright_back(system, before, &|id| woken && lit.iter().all(|l| l != id), &mut out);
    }
    if !before.windows.is_empty() {
        say(Step::Windows);
        if before.layout.is_some() {
            places::steady(system);
        }
        out.skipped.extend(places::put(system, &before.windows, &[], &[], places::SOON, &|| true));
    }
    out
}

/// It's no news of a `fresh` one, as nobody changed how bright that is while it was off.
fn bright_back(system: &mut dyn System, before: &Before, fresh: &dyn Fn(&str) -> bool, out: &mut Outcome) {
    if change_brightness(system, &before.bright, fresh).iter().any(|id| !fresh(id)) {
        out.skipped.push("The brightness didn’t go back".into());
    }
}

fn sound_back(system: &mut dyn System, before: &Before, woken: bool, say: &mut dyn FnMut(Step), out: &mut Outcome) {
    say(Step::Sound);
    let main = before.sound.as_ref().map(|s| &s.main);
    let outputs = if woken { awaited(system, |all| before.volumes.iter().map(|(id, _)| id).chain(main).all(|id| all.iter().any(|o| o.id == *id))) } else { system.outputs() };
    let there: Vec<String> = outputs.into_iter().filter(|o| !o.off).map(|o| o.id).collect();
    // The one that plays now comes last, or it would be loud until the sound has moved.
    let (first, rest): (Vec<_>, Vec<_>) = before.volumes.iter().filter(|(id, _)| there.contains(id)).partition(|(id, _)| Some(id) == main);
    let mut failed = first.into_iter().any(|(id, volume)| system.set_volume(id, *volume).is_err());
    if let Some(sound) = &before.sound
        && system.sound().as_ref() != Some(sound)
    {
        if there.contains(&sound.main) {
            // Where calls went may have been unplugged since.
            let calls = if there.contains(&sound.calls) { &sound.calls } else { &sound.main };
            failed |= system.set_sound(&Sound { main: sound.main.clone(), calls: calls.clone() }).is_err();
        } else {
            out.skipped.push("The old sound output isn’t there".into());
        }
    }
    for (id, volume) in rest {
        failed |= system.set_volume(id, *volume).is_err();
    }
    if failed {
        out.skipped.push("The sound didn’t go back".into());
    }
}

/// True if they did.
fn screens_back(system: &mut dyn System, before: &Before, say: &mut dyn FnMut(Step), out: &mut Outcome) -> bool {
    let Some(layout) = before.layout.as_ref().filter(|to| system.layout().as_ref() != Some(to)) else { return false };
    say(Step::Screens);
    if layout.screens > system.connected() {
        out.skipped.push("No second screen found".into());
        return false;
    }
    if system.set_layout(layout).is_err() {
        // Windows gives everything other numbers when it restarts. How many screens there were still counts.
        let done = if layout.screens > 1 { system.all_screens() } else { system.main_only() };
        if done.is_err() {
            out.skipped.push("The screens didn’t go back".into());
            return false;
        }
    }
    true
}

impl Before {
    /// Takes over what isn't known yet. What was there first stays, as that's what the way back leads to.
    pub fn fill(&mut self, more: &Before) {
        self.sound = self.sound.take().or(more.sound.clone());
        self.layout = self.layout.take().or(more.layout.clone());
        self.mic = self.mic.take().or(more.mic.clone());
        let news = |known: &[(String, u8)], more: &[(String, u8)]| more.iter().filter(|(id, _)| known.iter().all(|(k, _)| k != id)).cloned().collect::<Vec<_>>();
        self.volumes.extend(news(&self.volumes, &more.volumes));
        let bright = news(&self.bright, &more.bright);
        if self.bright.is_empty() {
            self.earlier.held |= more.earlier.held;
        }
        let days = news(&self.earlier.days, &more.earlier.days);
        self.earlier.days.extend(days.into_iter().filter(|(id, _)| bright.iter().any(|(b, _)| b == id)));
        self.bright.extend(bright);
        let windows: Vec<Place> = more.windows.iter().filter(|w| self.windows.iter().all(|k| k.window != w.window)).cloned().collect();
        self.windows.extend(windows);
    }
}

/// What's kept once this scene is chosen. Choosing the one that's on again keeps the way back, and only adds what it changes now and
/// didn't the first time. So does choosing any after a switch that was cut short: how things are now is only half of one.
pub fn after(now: &Now, scene: &str, before: &Before) -> Now {
    let back = match &now.back {
        Some(back) if now.active.as_deref() == Some(scene) || back.before.half => {
            let mut back = back.clone();
            back.before.fill(before);
            back.before.half = false;
            back
        }
        _ => Back { scene: now.active.clone(), before: before.clone() },
    };
    Now { active: Some(scene.into()), back: Some(back), timed: None }
}

/// What's written down before anything changes. The scene only counts as on once it's done.
pub fn begun(now: &Now, next: &Now) -> Now {
    let mut back = next.back.clone();
    if let Some(back) = &mut back {
        back.before.half = true;
    }
    Now { active: now.active.clone(), back, timed: None }
}
