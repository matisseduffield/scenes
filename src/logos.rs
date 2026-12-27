//! Logos of programs that make sound: some of Stash's, or else the program's own icon.
//! `assets/logos.txt` has a line per logo: where its picture (lossless WebP) lies in `logos.bin`, its length and its name.

pub const SIZE: u32 = 52;

static LOGOS: &[u8] = include_bytes!("../assets/logos.bin");

/// Programs whose file isn't called what their logo is.
const CALLED: &[(&str, &str)] = &[
    ("chrome", "googlechrome"),
    ("msedge", "microsoftedge"),
    ("ms-teams", "microsoftteams"),
    ("teams", "microsoftteams"),
    ("obs64", "obsstudio"),
    ("cs2", "counterstrike"),
    ("epicgameslauncher", "epicgames"),
    ("battle.net", "battledotnet"),
    ("riotclientux", "riotgames"),
    ("riotclientservices", "riotgames"),
    ("riot client", "riotgames"),
    ("valorant-win64-shipping", "valorant"),
    ("leagueclientux", "leagueoflegends"),
    ("league of legends", "leagueoflegends"),
    ("fortniteclient-win64-shipping", "fortnite"),
    ("robloxplayerbeta", "roblox"),
    ("parsecd", "parsec"),
    ("signal-desktop", "signal"),
    ("whatsapp.root", "whatsapp"),
    ("ts3client_win64", "teamspeak"),
    ("discordptb", "discord"),
    ("discordcanary", "discord"),
    ("applemusic", "applemusic"),
    ("plex media player", "plex"),
];

/// The logo for a program's file, such as `discord.exe`.
pub fn find(key: &str) -> Option<&'static str> {
    let stem = key.strip_suffix(".exe").unwrap_or(key);
    let name = CALLED.iter().find(|(file, _)| *file == stem).map_or(stem, |(_, logo)| logo);
    names().find(|logo| *logo == name)
}

fn lines() -> impl Iterator<Item = (usize, usize, &'static str)> {
    include_str!("../assets/logos.txt").lines().filter_map(|line| {
        let mut words = line.split(' ');
        Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?, words.next()?))
    })
}

pub fn names() -> impl Iterator<Item = &'static str> {
    lines().map(|(.., name)| name)
}

/// Its pixels as RGBA, `SIZE` by `SIZE`.
pub fn pixels(name: &str) -> Option<image::RgbaImage> {
    let (start, long, _) = lines().find(|(.., logo)| *logo == name)?;
    image::load_from_memory(LOGOS.get(start..start + long)?).ok().map(image::DynamicImage::into_rgba8)
}
