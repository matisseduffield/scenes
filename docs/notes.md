# Notes on Scenes

One click switches the sound, the screens and the open apps for Play, Work or Night. A taskbar popup for Windows 10 and 11.

- **Try it safely:** `scenes.exe --demo` uses a made-up PC, with its own files. Nothing real is switched. Add `--stubborn` to see an app that won't close. Add `--sounds` to start with its sounds on, `--dims` to see Night dim, and `--one` or `--missing` for a desk with one monitor or with one that isn't there now. It can run beside the real one, and `scenes.exe --demo --quit` stops only the demo.
- **Sounds:** off until switched on in General. They are made in `src/cues.rs`; `cargo run --example wavs -- sounds` writes them to files.
- **For real:** `scenes.exe`. The first switch changes the real sound, screens and apps.
- **Someone new** (none of the three files is there) gets scenes that only open what's on that PC. They close nothing, and leave sound and screens alone until that's switched on. A scene with nothing in it says "Choose what it does", and a click opens its page. Whoever has a file keeps the scenes they had. "Bring back the first scenes" brings back the ones someone began with (`gentle` in `scenes.json`). `scenes.exe --demo --new` shows it.
- **Files:** `scenes.json` (the scenes) and `now.json` (what's on, and the way back). One that another program has open at the start is never written over: it's tried again every few seconds, and counts as soon as it can be read.
- **By itself:** a scene can come with keys, at a set time, when Windows starts, or when an app or a Steam game does. One that comes by itself closes nothing until it's told to. With none of these in use, nothing runs in between.
- **Sound and screens:** a second screen comes on before the sound changes and goes off after it, as a monitor's speakers are only there while it's on. Its sound is waited for for up to 3 seconds and its brightness for up to 8. An output that's off or muted in Windows is left like that, and that's said.
- **Random use:** `src/app/monkey_tests.rs` presses anything in any order and spoils the files, `tests/there_and_back.rs` goes to any scene and back. `MONKEYS=500` makes the first ones long.
- **The way back** is on the card of the scene that's on. If there is none, because the first switch was cut short or that scene was removed, it has a row under the cards.
- If going back leaves something out, such as a screen that's away, that way back can be tried again until the next switch. Scenes from a file that's opened during a switch are taken in once it's over.
- **A time** counts from when it was chosen. If the clock jumps an hour ahead, as in spring, scenes with a time in that hour still come.
- A file with something broken in it is copied to `….unreadable-1.json` before it's written over.
- Undo after removing a scene keeps what was changed since. After "Bring back the first scenes" or loading a file it goes once something is changed.
- **An end, if it's chosen:** a scene that came at its set time goes again at its end, and what it changed is as it was before. Apps stay as they are. Whatever was changed by hand meanwhile stays, and switching or going back by hand means the end does nothing. An end that was missed because the PC was off or asleep is made up for once it's on, unless it's the scene's time again by then. If a second scene comes during the first, the later one counts, and its end leads back past every scene that's over by then. Without an end a scene stays. This is in `src/ending.rs`, and what's waiting is in `now.json`.
- **Going with an app:** a scene that came because an app started goes again once that's closed, if "Go back when it closes" is on. It's on for an app that's picked anew, and off for whoever chose one before 0.6. The rules are those of an end: apps stay as they are, whatever was changed by hand stays, and switching by hand means it does nothing. The app has to be closed for 8 seconds, as some start themselves anew, and it's looked at every 5. In the tray it's still open. If it's the scene's own set time as well, that counts from then on. If another scene came over it, that one stays, and later leads back past it.
- **Steam games** (`src/steam.rs`) are read from Steam's own lists, as most aren't in the Start menu. Steam writes down in the registry which of them is running. They're only offered under "When an app starts".
- A scene file (Settings, General) is checked before it's taken, and only opens apps that are in the Start menu.
- Apps are asked to close, never forced. No admin, and online only to look for new versions if that's switched on. One that has no window, as it sits in the tray, counts as closed, and gets its window back when a scene opens it. Steam is told to stop wherever it is.

## Windows' own taskbar, and others

`popup/src/taskbar.rs` finds out whose bar is in use. With Windows' own the popup stays 8 px from it, also on a small screen, from under the ^ arrow, and with a bar that hides by itself or sits on another edge. White parts of the icon turn dark on a light bar. If the icon is under the ^ arrow, one message says so, once ever (`tip-shown` beside the settings). With another bar, such as Smooth, none of that counts: the popup stands on the bar and the icon stays as it was.

`popup/src/watch.rs`: a popup that Windows never gave the focus goes when someone clicks beside it or another program comes to the front. It looks only until it has the focus or is closed.

## What a scene looks like

The round picture button on a scene's page opens `src/app/settings/picture.rs`: one of seven drawings in nine colours, or a picture of someone's own, chosen, dropped on the window or pasted. An own one can be moved and made larger.

- `pictures/` is apart from the rest because it works out every dot: it's made for speed, and the rest for size.
- `pictures/src/scenery.rs` works the drawings out by formula, so they're sharp at any size. While one moves, only the parts that can move are worked out and sent to the graphics card again. `cargo run --release --example speed` says how long that takes. `cargo run --example look -- <file.png>` puts all of them on one sheet.
- `pictures/src/backdrop.rs` takes own pictures in (PNG, JPG, WebP, BMP, GIF). They're read with limits and drawn anew as a JPEG of at most 1.5 million dots, so nothing else from the file is kept. Up to 13 are kept, inside `scenes.json`, so a copy of that one file has them, and a scene file has those its scenes show.
- What's written on an own picture has to be readable, so it's darkened under that by as much as it needs. A test does it with white, yellow and light blue.
- Versions before 0.5 show the nearest of their five drawings, and drop own pictures once they save the file.

## Screens

- `src/glow.rs`: how bright each monitor is. A monitor is known by its model and its serial number, scrambled. One that's away keeps its value.
- `src/dim.rs`: scenes that dim by themselves and slow fades. What the monitors had before is in `night.json` until they have it back. A change by hand wins until the time is over.
- `src/keeper.rs`: the one thread that talks to monitors outside of a switch, for the sliders and for dimming. It sleeps when there's nothing to do.
- `src/places.rs` and `src/windows_desk.rs`: where windows go, as shares of a monitor, by app and never by title. Full-screen and administrator windows are left alone, and that's said. Turning a screen off is only for now as far as Windows is concerned, so after a restart, or when a monitor is plugged in again, both may be on.
- **Rarer:** one app can be left out of the saved windows, all of them can be forgotten, and a scene can copy its screens from another. Dimming times are never copied, or two would dim at once.
- `src/app/settings/desk.rs`: the Screens part of a scene's page. All of it is off until it's chosen.

When the settings close, everything goes that only they showed. What's on the popup stays, so that it opens at once. Windows' part for sound
is only loaded once sound is asked about. `cargo run --release --example rest` shows what each question to Windows costs in memory.

The window is drawn with Direct3D 11 (`popup/src/run.rs` and `d3d.rs`, the same in all the apps). 20 seconds after it went away the
graphics card is let go of, and pointing at the icon gets it ready again. Where the icon was pressed is only written down once the popup
has closed, so that it never waits for a save.

On a low screen, such as 1920 x 1080 at 200%, everything in the settings is drawn smaller, so that all of it is in reach. Names in other
scripts use Windows' own fonts, each read only once there's a letter for it.

Test with `cargo test --workspace --lib --bins --tests`. Plain `cargo test` also builds the examples.

## Building

    cargo test --workspace --lib --bins --tests
    cargo build --release

Pictures without a window: `SCENES_PICTURES=<folder> cargo test --offline --bin scenes -- --ignored pictures` (`SCENES_SCALE=1` for a screen at 100%).

In the moving picture on the page, the app's own code drew its windows, with made-up content. The desktop, pointer and captions were drawn around them, and some waits are shorter than in real life. It isn't a recording of a screen.

## What's new

`CHANGELOG.md` has every version, newest first. It's written once and used three times: About shows the line below the newest heading,
GitHub's release has the whole entry, and `update.txt` gets its short lines from it.

- The heading is `## 0.0.0 · 1 January 2027`, and the line below it says the main thing in at most 60 characters, without markdown.
- Then what someone notices, a line each, about five at most. New things first.
- Small faults aren't listed one by one: "Bug fixes and improvements" covers them. One gets its own line only if people ran into it, or have to do something.

## New versions

A card above the popup asks once how someone wants them: automatically, only to be told, or not at all. Until there's an answer, and after a
no, GitHub is never asked for anything. The About page has a switch for each, and resetting the settings brings the card back. Someone who
answered in Kit isn't asked again here, and a copy from the Microsoft Store has neither card nor switches. With either switch on it asks
GitHub right away and then once a day, for one small text beside the newest release, `update.txt`. GitHub sees the name Scenes and an
address, as with any download, and nothing else. Without internet the About page says so, and it asks again every hour.

- `renew/` does the work and has no window code: looking, getting, checking, putting in place. `popup/src/notice.rs` is what's seen: a
  dot on the icon, a badge on the popup's corner, the page it opens, a line in the menu, and the card and switch on the About page.
  Both are the same in every app.
- With "Update automatically" on, a new version is got and put in place by itself, but only while nothing of it can be seen, and not over a
  game or a film. Without internet it tries again later without a word. A version that didn't start isn't tried a second time by itself.
  Kit leaves an app that's running and does this alone, so the two never do it at once.
- Leaving the badge alone changes nothing. **Later** hides it for that version; the menu and the About page still have the update. The
  badge comes back with the next version.
- `update.txt` says the version, the size and the SHA-256 of the program, and is signed (ECDSA, P-256, by Windows' own code). The public
  half of the key is `KEYS` in `renew/src/lib.rs`. The other half is only on the PC that makes the releases, where Windows doesn't give
  it out. Another app's text, an older version, or a text or program with one bit changed is refused before anything is run. Windows'
  virus scanner sees it too.
- The new program is put beside the old one, the settings are copied to `previous`, and the two change names. If the new one doesn't say
  within a minute that it has started, the old one and its files come back. Otherwise the old one stays as `Scenes (previous).exe`.
- Scenes brings the day back and lets go of its keys and timers before the new one starts. It waits for a switch that's going on.

A release, on the PC with the key:

1. The tag `v0.4.0` makes GitHub test, build and put up a draft, which nobody else sees. The build's log has the SHA-256 of `Scenes.exe`.
2. Download `Scenes.exe` from the draft and compare: `Get-FileHash Scenes.exe` has to say the same as the log.
3. Sign it with the tool there, which writes `update.txt`, and upload that to the draft.
4. Only then publish the draft as the latest release. Apps look at the latest one only, and one without `update.txt` tells nobody anything.

`cargo test -p renew --features renew/trial` runs the whole of it with programs that take each other's place. With that feature
`RENEW_FROM` and `RENEW_KEY` say whom to ask and which key counts; the real program doesn't have it.

## The links in About

Below the version are the app's page on taskbar.cc, its source code and an address to write to (`popup/src/links.rs`, the same file in every app).
The app itself doesn't go online for them: a press hands the address to the browser, or to whatever someone writes mail with. As not every
PC has that, the button then shows the address for a few seconds.

The row below them says what the newest version brought: the first line of `CHANGELOG.md`, which is built into the program. A press
opens the whole list on GitHub. A test holds that the list starts with the version in `Cargo.toml`. While a new version waits, its card
has that place.

## Linux

- `popup/src/linux` is the part all the apps share (the icon, the window, keys, the clipboard, the keyring), and `src/linux.rs` is this app's own. Windows' code is as it was: everything else sits behind `cfg`. Words that differ go through `here(windows, linux)`, and the tests see those of Windows.
- The window goes through X11, also on Wayland: only there may a program put its popup beside the bar. Started once more, the app opens its popup, so any desktop can put it on a key.
- Keys are locked with the desktop's keyring (Secret Service). Without one nothing secret is written.
- `linux/pack.py` makes the `.deb` and the `.tar.gz`, `linux/try.sh` installs one and starts it, and `linux/THIRD-PARTY.txt` lists what's built into the program there.
- A release has a tag of its own, `linux-v` and the version, and is never marked as the latest: that's where the apps on Windows look for theirs. GitHub makes a draft with the text in `linux/news.md`. The link in the README goes to that release, so it changes along.

### New versions on Linux

The card, the switches and the code are the same as on Windows, and so is the key. What's different is in `renew/src/linux`:

- The signed text is in this repository: `linux/new/deb.txt` for the package and `linux/new/tar.txt` for the archive. It's only put there
  once the release is public. Without it nobody is told anything.
- Each text names what it's for, "Scenes for Linux" or "Scenes for Linux, deb", so none of them goes for the other, for another app or for Windows.
- Unpacked somewhere you may write, Scenes swaps its own program, as on Windows. The old one stays beside it as `scenes (previous)`.
- The `.deb` is the system's. It brings a small program, `renew-scenes`, which the system runs as its administrator through `pkexec`. That
  one trusts nothing it's handed: it checks the signature and the sum once more, takes only this app's package and nothing older than
  what's there, and lets `apt-get` install it. As it can do nothing else, whoever sits at the computer isn't asked for a password
  (`allow_active` in the rule that `linux/pack.py` writes). Anyone else is.
- A copy that came some other way, such as a package somebody else made, has neither card nor switches.
- By itself it only happens while nothing of Scenes can be seen, nothing fills the screen, and what was copied here last isn't needed anymore.

A release for Linux: the draft's two files are compared with the build's log and signed, each for its own name:
`sign "Scenes for Linux" 0.10.1 Scenes-0.10.1-linux.tar.gz` and `sign "Scenes for Linux, deb" 0.10.1 Scenes-0.10.1.deb`. Publish the release, never as the
latest, and only then commit the two texts to `linux/new`.
