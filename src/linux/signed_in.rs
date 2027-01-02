//! Whether someone has just signed in.

use std::path::PathBuf;

/// Desktops let programs wait their turn at the start, and a slow computer takes its time. Later than this it's for another reason.
const LATEST: i64 = 10;

/// True only once after someone signed in, and not if that's a while ago. A new version that takes over, or one that's started again by
/// hand, isn't the first. The word is kept where the desktop throws everything away once they sign out.
pub fn first_start() -> bool {
    let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|folder| folder.is_dir()) else { return false };
    let mark = folder.join(format!("{}-has-started-{}", crate::NAME.to_lowercase(), std::env::var("XDG_SESSION_ID").unwrap_or_default().replace('/', "")));
    std::fs::File::create_new(mark).is_ok() && minutes().is_none_or(lately)
}

fn lately(minutes: i64) -> bool {
    (0..LATEST).contains(&minutes)
}

/// How many minutes ago they signed in, if the system says so.
fn minutes() -> Option<i64> {
    let line = zbus::blocking::Connection::system().ok()?;
    let said = line.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1/session/auto", Some("org.freedesktop.DBus.Properties"), "Get", &("org.freedesktop.login1.Session", "Timestamp")).ok()?;
    let then = u64::try_from(said.body().deserialize::<zbus::zvariant::OwnedValue>().ok()?).ok().filter(|then| *then > 0)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_micros() as i64;
    Some((now - then as i64).div_euclid(60_000_000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_start_counts() {
        first_start();
        assert!(!first_start());
        assert!(!first_start());
    }

    #[test]
    fn a_while_later_it_is_something_else() {
        assert!(lately(0) && lately(2) && lately(9));
        assert!(!lately(10) && !lately(600) && !lately(-5));
    }
}
