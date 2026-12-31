//! The games Steam has on this PC, for scenes that come and go with one. This only reads.

use crate::{scene::App, vdf};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// What games share, which has a list like a game's.
const SHARED: u32 = 228_980;

/// A game goes by Steam's own number, as Steam says whether that's running.
pub fn app(number: u32, name: &str) -> App {
    App { name: name.into(), exe: String::new(), id: Some(format!("steam:{number}")) }
}

/// The number of a game, or None if it's any other app.
pub fn number(app: &App) -> Option<u32> {
    app.id.as_ref()?.strip_prefix("steam:")?.parse().ok()
}

/// Every folder Steam puts games in.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    let mut all = vec![steam.to_path_buf()];
    if let Ok(text) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        let pairs = vdf::read(&text).unwrap_or_default();
        for pair in vdf::block(&pairs, &["libraryfolders"]) {
            if let vdf::Item::Block(inside) = &pair.item
                && let Some(path) = vdf::value(&text, inside, &["path"]).map(PathBuf::from)
                && !all.iter().any(|known| known.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
            {
                all.push(path);
            }
        }
    }
    all
}

/// The game a list is about, if it's here and can be played.
fn game(list: &Path) -> Option<App> {
    const HERE: u32 = 4;
    let text = fs::read_to_string(list).ok()?;
    let pairs = vdf::read(&text)?;
    let value = |name| vdf::value(&text, &pairs, &["AppState", name]);
    let (number, name) = (value("appid")?.parse().ok()?, value("name")?);
    let here = value("StateFlags").and_then(|flags| flags.parse::<u32>().ok()).is_some_and(|flags| flags & HERE != 0);
    // Steam goes on listing one whose folder was thrown away by hand.
    let folder = value("installdir").is_none_or(|folder| list.with_file_name("common").join(folder).is_dir());
    (here && folder && number != SHARED && !name.trim().is_empty()).then(|| app(number, name.trim()))
}

/// One broken list takes away nothing from the others.
pub fn games(steam: &Path) -> Vec<App> {
    let lists = libraries(steam).into_iter().filter_map(|library| fs::read_dir(library.join("steamapps")).ok()).flatten().flatten().map(|file| file.path());
    let named = |path: &PathBuf| path.file_name().map(|name| name.to_string_lossy().to_lowercase()).is_some_and(|name| name.starts_with("appmanifest_") && name.ends_with(".acf"));
    let mut all: Vec<App> = lists.filter(named).filter_map(|list| game(&list)).collect();
    all.sort_by_key(|game| (game.name.to_lowercase(), game.id.clone()));
    all.dedup_by(|a, b| a.id == b.id);
    all
}

/// Apps and games as one list. A game that's also in the Start menu is only there once, as the game.
pub fn together(apps: &[App], games: &[App]) -> Vec<App> {
    let mut all: Vec<App> = apps.iter().filter(|app| games.iter().all(|game| !game.name.eq_ignore_ascii_case(&app.name))).chain(games).cloned().collect();
    all.sort_by_key(|app| app.name.to_lowercase());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(number: u32, name: &str, flags: u32) -> String {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{number}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"installdir\"\t\t\"Game {number}\"\n\t\"UserConfig\"\n\t{{\n\t\t\"language\"\t\t\"english\"\n\t}}\n}}\n")
    }

    #[test]
    fn games_are_read_from_every_library() {
        let folder = std::env::temp_dir().join(format!("scenes-steam-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let (steam, other) = (folder.join("Steam"), folder.join("Other"));
        for library in [&steam, &other] {
            for number in [7, 8, 12, SHARED] {
                fs::create_dir_all(library.join(format!("steamapps/common/Game {number}"))).unwrap();
            }
        }
        let write = |library: &Path, number: u32, text: &str| fs::write(library.join("steamapps").join(format!("appmanifest_{number}.acf")), text).unwrap();
        let there = other.to_string_lossy().replace('\\', "\\\\");
        fs::write(steam.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{there}\" }} \"1\" {{ \"path\" \"Q:\\\\gone\" }} }}")).unwrap();
        write(&steam, 12, &list(12, "Orbiter", 4));
        // An update is waiting, which doesn't keep anyone from playing. The third isn't here yet.
        write(&other, 7, &list(7, "Aqua \\\"Deep\\\"", 6));
        write(&other, 8, &list(8, "Half There", 1026));
        write(&steam, 11, &list(11, "Thrown Away", 4));
        write(&steam, SHARED, &list(SHARED, "Steamworks Common Redistributables", 4));
        write(&other, 12, &list(12, "Orbiter", 4));
        write(&other, 9, "broken {");
        write(&other, 10, "");
        assert_eq!(games(&steam), [app(7, "Aqua \"Deep\""), app(12, "Orbiter")]);
        assert!(games(&folder.join("nowhere")).is_empty());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_a_game_has_a_number() {
        assert_eq!(number(&app(440, "Hats")), Some(440));
        for id in ["Chrome", "steam:", "steam:x", "steam:-1", "steam://rungameid/440", "steam:99999999999"] {
            assert_eq!(number(&App { id: Some(id.into()), ..App::new("Hats", "") }), None, "{id}");
        }
        assert_eq!(number(&App::new("steam:440", "steam.exe")), None);
    }

    #[test]
    fn a_game_that_is_in_the_start_menu_too_is_there_once() {
        let apps = [App::new("Zoom", "zoom.exe"), App::new("orbiter", "orbiter.exe")];
        assert_eq!(together(&apps, &[app(12, "Orbiter")]), [app(12, "Orbiter"), apps[0].clone()]);
    }
}
