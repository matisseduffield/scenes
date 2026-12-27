//! The app's own sounds, worked out from a formula: two soft notes at most, all from the same few, so that they belong together.
//! Each is made as the bytes of a sound file.

/// The notes that are used. They sound well together in any order.
const LOW: f32 = 493.9;
const MID: f32 = 659.3;
const HIGH: f32 = 987.8;

const RATE: u32 = 44_100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    /// The popup opens.
    Open,
    /// A scene starts to come.
    Switch,
    /// It's on.
    Done,
    /// Going back to how it was.
    Back,
    /// It's on, and the windows are in their places.
    Placed,
    /// The windows have been saved.
    Saved,
    /// The screens begin to dim.
    Dim,
    /// Someone has to look.
    Look,
    /// All of them after each other, to hear what they're like.
    All,
}

impl Cue {
    pub const EACH: [Self; 8] = [Self::Open, Self::Switch, Self::Done, Self::Placed, Self::Back, Self::Saved, Self::Dim, Self::Look];

    /// When each note starts, how high it is, how loud, and how quickly it dies away.
    fn notes(self) -> Vec<(f32, f32, f32, f32)> {
        match self {
            Self::Open => vec![(0.0, MID, 0.5, 26.0)],
            Self::Switch => vec![(0.0, LOW, 0.7, 17.0), (0.07, MID, 0.7, 17.0)],
            Self::Done => vec![(0.0, MID, 0.9, 11.0), (0.09, HIGH, 0.9, 11.0)],
            Self::Back => vec![(0.0, MID, 0.7, 15.0), (0.08, LOW, 0.8, 13.0)],
            // The last one lands softly.
            Self::Placed => vec![(0.0, MID, 0.9, 13.0), (0.09, HIGH, 0.9, 13.0), (0.2, MID, 0.6, 15.0)],
            Self::Saved => vec![(0.0, HIGH, 0.5, 34.0), (0.05, MID, 0.6, 24.0)],
            Self::Dim => vec![(0.0, MID, 0.45, 12.0), (0.14, LOW, 0.55, 9.0)],
            Self::Look => vec![(0.0, HIGH, 0.7, 20.0), (0.15, HIGH, 0.7, 14.0)],
            Self::All => Self::EACH.iter().enumerate().flat_map(|(at, cue)| cue.notes().into_iter().map(move |(from, pitch, loud, fast)| (from + at as f32 * 0.6, pitch, loud, fast))).collect(),
        }
    }

    /// How long it lasts in seconds.
    pub fn long(self) -> f32 {
        match self {
            Self::Open => 0.2,
            Self::Switch => 0.34,
            Self::Done => 0.5,
            Self::Back => 0.42,
            Self::Placed | Self::Dim => 0.5,
            Self::Saved => 0.26,
            Self::Look => 0.46,
            Self::All => 0.6 * (Self::EACH.len() - 1) as f32 + 0.46,
        }
    }

    /// `volume` goes from 0 to 100.
    pub fn file(self, volume: u8) -> Vec<u8> {
        let notes = self.notes();
        let many = (self.long() * RATE as f32) as u32;
        // Ears hear half the volume as louder than half.
        let volume = (f32::from(volume.min(100)) / 100.0).powi(2) * 0.42;
        let mut sound = Vec::with_capacity(44 + many as usize * 2);
        sound.extend(b"RIFF");
        sound.extend((36 + many * 2).to_le_bytes());
        sound.extend(b"WAVEfmt ");
        sound.extend(16u32.to_le_bytes());
        sound.extend([1, 0, 1, 0]);
        sound.extend(RATE.to_le_bytes());
        sound.extend((RATE * 2).to_le_bytes());
        sound.extend([2, 0, 16, 0]);
        sound.extend(b"data");
        sound.extend((many * 2).to_le_bytes());
        for i in 0..many {
            let (at, left) = (i as f32 / RATE as f32, (many - 1 - i) as f32 / RATE as f32);
            let sum: f32 = notes.iter().map(|(from, pitch, loud, fast)| tone(*pitch, at - from, *fast) * loud).sum();
            // It starts and ends in silence, or that would click.
            let loud = sum * volume * (left * 40.0).min(1.0);
            sound.extend(((loud.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).to_le_bytes());
        }
        sound
    }
}

/// A round tone with a little of the one above it, like a small bell in felt.
fn tone(pitch: f32, since: f32, fast: f32) -> f32 {
    if since < 0.0 {
        return 0.0;
    }
    let wave = |times: f32| (since * pitch * times * std::f32::consts::TAU).sin();
    let rise = (since / 0.008).min(1.0);
    (wave(1.0) + 0.18 * wave(2.0) * (-since * fast).exp()) * rise * rise * (3.0 - 2.0 * rise) * (-since * fast).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(file: &[u8]) -> Vec<i16> {
        file[44..].chunks(2).map(|two| i16::from_le_bytes([two[0], two[1]])).collect()
    }

    #[test]
    fn each_is_a_whole_sound_file() {
        for cue in Cue::EACH.into_iter().chain([Cue::All]) {
            let sound = cue.file(50);
            assert_eq!((&sound[..4], &sound[8..12], &sound[36..40]), (&b"RIFF"[..], &b"WAVE"[..], &b"data"[..]));
            assert_eq!(u32::from_le_bytes(sound[4..8].try_into().unwrap()) as usize, sound.len() - 8);
            assert_eq!(u32::from_le_bytes(sound[40..44].try_into().unwrap()) as usize, sound.len() - 44);
        }
    }

    #[test]
    fn they_are_short_and_soft_and_do_not_click() {
        for cue in Cue::EACH {
            let loud = samples(&cue.file(100));
            let most = loud.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((3000..24_000).contains(&most), "{cue:?} {most}");
            assert_eq!((loud[0], loud[loud.len() - 1]), (0, 0), "{cue:?}");
            let jump = loud.windows(2).map(|two| (i32::from(two[1]) - i32::from(two[0])).abs()).max().unwrap();
            assert!(jump < 3500, "{cue:?} {jump}");
            assert!(cue.long() <= 0.5);
        }
    }

    #[test]
    fn the_volume_counts_and_each_is_its_own() {
        let most = |volume| samples(&Cue::Done.file(volume)).iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert_eq!(most(0), 0);
        assert!(most(20) < most(50) && most(50) < most(100));
        for (at, cue) in Cue::EACH.iter().enumerate() {
            assert!(Cue::EACH[..at].iter().all(|other| other.file(50) != cue.file(50)));
        }
    }
}
