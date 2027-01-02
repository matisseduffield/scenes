//! What this app hears and asks for on Linux. All of the work is in `desk`.

pub use crate::desk::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event { Opened { menu: bool }, Shown, Closed, Beside, Middle, Due, Keys(usize), Quit }

fn heard(what: Heard) -> Option<Event> {
    Some(match what {
        Heard::Opened { menu } => Event::Opened { menu },
        Heard::Again => Event::Opened { menu: false },
        Heard::Shown => Event::Shown,
        Heard::Closed => Event::Closed,
        Heard::Beside => Event::Beside,
        Heard::Middle => Event::Middle,
        Heard::Due => Event::Due,
        Heard::Keys(at) => Event::Keys(at),
        Heard::Quit => Event::Quit,
        _ => return None,
    })
}

pub fn start_shell(window: Window, tell: impl Fn(Event) + Send + Sync + 'static) {
    keys_open(false);
    start(window, move |what| _ = heard(what).map(&tell));
}

/// Asks for `Event::Keys` whenever these are pressed anywhere. Gives back those that another program has.
pub fn set_keys(keys: Vec<(u32, u32)>) -> Vec<usize> {
    set_all_keys(&keys.into_iter().map(Some).collect::<Vec<_>>())
}
