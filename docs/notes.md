# Notes on Scenes

One click switches the sound, the screens and the open apps for Play, Work or Night. A taskbar popup for Windows 11.

- **Try it safely:** `scenes.exe --demo` uses a made-up PC, with its own files. Nothing real is switched. Add `--stubborn` to see an app that won't close. Add `--sounds` to start with its sounds on, `--dims` to see Night dim, and `--one` or `--missing` for a desk with one monitor or with one that isn't there now. It can run beside the real one, and `scenes.exe --demo --quit` stops only the demo.
- **Sounds:** off until switched on in General. They are made in `src/cues.rs`; `cargo run --example wavs -- sounds` writes them to files.
- **For real:** `scenes.exe`. The first switch changes the real sound, screens and apps.
- **Files:** `scenes.json` (the scenes) and `now.json` (what's on, and the way back).
- **By itself:** a scene can come with keys, at a set time or when an app starts. One that comes by itself closes nothing until it's told to. With none of these in use, nothing runs in between.
- **An end, if it's chosen:** a scene that came at its set time goes again at its end, and what it changed is as it was before. Apps stay as they are. Whatever was changed by hand meanwhile stays, and switching or going back by hand means the end does nothing. An end that was missed because the PC was off or asleep is made up for once it's on, unless it's the scene's time again by then. If a second scene comes during the first, the later one counts, and its end leads back past every scene that's over by then. Without an end a scene stays. This is in `src/ending.rs`, and what's waiting is in `now.json`.
- A scene file (Settings, General, Advanced options) is checked before it's taken, and only opens apps that are in the Start menu.
- Apps are asked to close, never forced. No admin, and online only to look for new versions if that's switched on.

## Windows' own taskbar, and others

`popup/src/taskbar.rs` finds out whose bar is in use. With Windows' own the popup stays 8 px from it, also on a small screen, from under the ^ arrow, and with a bar that hides by itself or sits on another edge. White parts of the icon turn dark on a light bar. If the icon is under the ^ arrow, one message says so, once ever (`tip-shown` beside the settings). With another bar, such as Smooth, none of that counts: the popup stands on the bar and the icon stays as it was.

`popup/src/watch.rs`: a popup that Windows never gave the focus goes when someone clicks beside it or another program comes to the front. It looks only until it has the focus or is closed.

## Screens

- `src/glow.rs`: how bright each monitor is. A monitor is known by its model and its serial number, scrambled. One that's away keeps its value.
- `src/dim.rs`: scenes that dim by themselves and slow fades. What the monitors had before is in `night.json` until they have it back. A change by hand wins until the time is over.
- `src/keeper.rs`: the one thread that talks to monitors outside of a switch, for the sliders and for dimming. It sleeps when there's nothing to do.
- `src/places.rs` and `src/windows_desk.rs`: where windows go, as shares of a monitor, by app and never by title. Full-screen and administrator windows are left alone, and that's said.
- **Rarer:** one app can be left out of the saved windows, all of them can be forgotten, and a scene can copy its screens from another. Dimming times are never copied, or two would dim at once.
- `src/app/settings/desk.rs`: the Screens part of a scene's page. All of it is off until it's chosen.

Test with `cargo test --workspace --lib --bins --tests`. Plain `cargo test` also builds the examples.

## Building

    cargo test --workspace --lib --bins --tests
    cargo build --release

Pictures without a window: `SCENES_PICTURES=<folder> cargo test --offline --bin scenes -- --ignored pictures` (`SCENES_SCALE=1` for a screen at 100%).

In the moving picture on the page, the app's own code drew its windows, with made-up content. The desktop, pointer and captions were drawn around them, and some waits are shorter than in real life. It isn't a recording of a screen.

## New versions

Off until someone switches on "Tell me about new versions" on the About page. While it's off nothing is ever asked. Switched on it asks
GitHub right away and then once a day, for one small text beside the newest release, `update.txt`. GitHub sees the name Scenes and an
address, as with any download, and nothing else.

- `renew/` does the work and has no window code: looking, getting, checking, putting in place. `popup/src/notice.rs` is what's seen: a
  dot on the icon, a badge on the popup's corner, the page it opens, a line in the menu, and the card and switch on the About page.
  Both are the same in every app.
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
