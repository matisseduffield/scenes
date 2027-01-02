//! Whether Windows has just started, as far as anyone notices: whether someone has just signed in.

use crate::NAME;
use windows_sys::Win32::System::{
    DataExchange::{GlobalAddAtomW, GlobalFindAtomW},
    RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOW, WTSQuerySessionInformationW, WTSSessionInfo},
};

/// Windows lets programs wait their turn at the start, and a slow PC takes its time. Later than this it's for another reason.
const LATEST: i64 = 10;

/// True only once after someone signed in, and not if that's a while ago. A new version that takes over, or one that's started again by
/// hand, isn't the first. Windows keeps the word in its table until they sign out.
pub fn first_start() -> bool {
    let word: Vec<u16> = format!("{NAME} has started").encode_utf16().chain([0]).collect();
    let before = unsafe { GlobalFindAtomW(word.as_ptr()) } != 0;
    if !before {
        unsafe { GlobalAddAtomW(word.as_ptr()) };
    }
    !before && minutes().is_none_or(lately)
}

fn lately(minutes: i64) -> bool {
    (0..LATEST).contains(&minutes)
}

/// How many minutes ago they signed in, if Windows says so.
fn minutes() -> Option<i64> {
    let (mut info, mut long) = (std::ptr::null_mut(), 0);
    let done = unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfo, &mut info, &mut long) };
    if done == 0 || info.is_null() {
        return None;
    }
    let times = (long as usize >= size_of::<WTSINFOW>()).then(|| unsafe { info.cast::<WTSINFOW>().read_unaligned() }).map(|info| (info.LogonTime, info.CurrentTime));
    unsafe { WTSFreeMemory(info.cast()) };
    let (then, now) = times.filter(|(then, now)| *then > 0 && *now > 0)?;
    // Windows counts in tenths of a microsecond.
    Some((now - then).div_euclid(600_000_000))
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
