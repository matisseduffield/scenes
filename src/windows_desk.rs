//! Monitors and windows of the real PC. Reading changes nothing, and `put` only asks.

use crate::{
    dim::Moment,
    glow::{Answer, Glow, Monitor, identity},
    places::{Area, Desk, Fixed, Open, Windows},
    scene::Clock,
    windows_system::{Pc, displays, is_windows_own, path_of, percent, range},
};
use std::{ffi::c_void, ptr};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::{CloseHandle, HWND, LPARAM, RECT},
    Graphics::{
        Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow},
    },
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{
        Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW},
        SystemInformation::GetLocalTime,
        Threading::{GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::*,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text(from: &[u16]) -> String {
    String::from_utf16_lossy(&from[..from.iter().position(|c| *c == 0).unwrap_or(from.len())])
}

/// What the monitor says of itself. Windows writes that down for everyone to read.
fn edid(path: &str) -> Option<Vec<u8>> {
    // \\?\DISPLAY#GSM5CEA#7&1c20019c&0&UID4608#{...}
    let mut parts = path.strip_prefix(r"\\?\")?.split('#');
    let key = format!(r"SYSTEM\CurrentControlSet\Enum\{}\{}\{}\Device Parameters", parts.next()?, parts.next()?, parts.next()?);
    let (key, name) = (wide(&key), wide("EDID"));
    let mut bytes = vec![0_u8; 1024];
    let mut long = bytes.len() as u32;
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), RRF_RT_REG_BINARY, ptr::null_mut(), bytes.as_mut_ptr().cast(), &mut long) };
    bytes.truncate(long as usize);
    (read == 0).then_some(bytes)
}

/// A monitor that's on: what Windows calls the part of the desktop it shows, then its own name and what it's known by.
struct Shown {
    part: String,
    id: String,
    name: String,
}

fn shown() -> Vec<Shown> {
    let Some((paths, _)) = displays(QDC_ONLY_ACTIVE_PATHS) else { return Vec::new() };
    let mut all: Vec<Shown> = Vec::new();
    for path in paths {
        unsafe {
            let mut source: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            (source.header.adapterId, source.header.id) = (path.sourceInfo.adapterId, path.sourceInfo.id);
            let mut target: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            (target.header.adapterId, target.header.id) = (path.targetInfo.adapterId, path.targetInfo.id);
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let plug = text(&target.monitorDevicePath);
            let mut id = edid(&plug).and_then(|edid| identity(&edid, &plug)).unwrap_or_else(|| plug.clone());
            // Two that claim to be the same one.
            if all.iter().any(|s| s.id == id) {
                id = format!("{id} {}", plug.split('#').nth(2).unwrap_or_default());
            }
            let name = Some(text(&target.monitorFriendlyDeviceName)).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Monitor".into());
            all.push(Shown { part: text(&source.viewGdiDeviceName), id, name });
        }
    }
    all
}

struct Part {
    handle: HMONITOR,
    name: String,
    whole: RECT,
    work: RECT,
    main: bool,
}

fn parts() -> Vec<Part> {
    unsafe extern "system" fn add(screen: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> i32 {
        unsafe { (*(all as *mut Vec<HMONITOR>)).push(screen) };
        1
    }
    let mut screens: Vec<HMONITOR> = Vec::new();
    unsafe { EnumDisplayMonitors(ptr::null_mut(), ptr::null(), Some(add), (&raw mut screens) as LPARAM) };
    let part = |handle: HMONITOR| unsafe {
        let mut about: MONITORINFOEXW = std::mem::zeroed();
        about.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let info = about.monitorInfo;
        let _ = info;
        (GetMonitorInfoW(handle, (&raw mut about).cast()) != 0).then(|| Part { handle, name: text(&about.szDevice), whole: about.monitorInfo.rcMonitor, work: about.monitorInfo.rcWork, main: about.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 })
    };
    screens.into_iter().filter_map(part).collect()
}

/// Goes past every monitor that can be talked to.
pub fn each_monitor(what: &mut dyn FnMut(&str, &str, *mut c_void)) {
    let shown = shown();
    for part in parts() {
        let mut many = 0;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(part.handle, &mut many) } == 0 || many == 0 {
            continue;
        }
        let mut real: Vec<PHYSICAL_MONITOR> = vec![unsafe { std::mem::zeroed() }; many as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(part.handle, many, real.as_mut_ptr()) } != 0 {
            // More than one shows the same thing only if they're mirrored, and then Windows lists them in the same order.
            for (one, about) in real.iter().zip(shown.iter().filter(|s| s.part == part.name)) {
                what(&about.id, &about.name, one.hPhysicalMonitor);
            }
            unsafe { DestroyPhysicalMonitors(many, real.as_ptr()) };
        }
    }
}

/// The name that versions before this one gave to what's now known as `id`.
pub fn is_called(id: &str, wanted: &str) -> bool {
    id == wanted || wanted.strip_suffix(" 0").is_some_and(|old| old.starts_with(r"\\.\") && shown().iter().any(|s| s.id == id && s.part == old))
}

fn area(from: RECT) -> Area {
    Area { left: from.left, top: from.top, right: from.right, bottom: from.bottom }
}

impl Glow for Pc {
    fn monitors(&mut self) -> Vec<Monitor> {
        let mut all: Vec<Monitor> = Vec::new();
        each_monitor(&mut |id, name, handle| {
            let answer = range(handle).map_or(Answer::Silent, |range| Answer::Ready(percent(range)));
            all.push(Monitor { id: id.into(), name: name.into(), answer });
        });
        // Those that can't even be talked to.
        for one in shown() {
            if all.iter().all(|m| m.id != one.id) {
                all.push(Monitor { id: one.id, name: one.name, answer: Answer::Silent });
            }
        }
        all
    }

    fn present(&mut self) -> Vec<String> {
        shown().into_iter().map(|s| s.id).collect()
    }

    fn moment(&mut self) -> Moment {
        let mut now = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut now) };
        let day = Clock::new(now.wYear.into(), now.wMonth.into(), now.wDay.into(), 0).day;
        Moment { day, second: u32::from(now.wHour) * 3600 + u32::from(now.wMinute) * 60 + u32::from(now.wSecond) }
    }
}

/// Whether Windows lets a normal program move this one's windows.
fn out_of_reach(process: u32) -> bool {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return true;
        }
        let (mut token, mut about, mut long) = (ptr::null_mut(), TOKEN_ELEVATION { TokenIsElevated: 1 }, 0);
        if OpenProcessToken(handle, TOKEN_QUERY, &mut token) != 0 {
            if GetTokenInformation(token, TokenElevation, (&raw mut about).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut long) == 0 {
                about.TokenIsElevated = 1;
            }
            CloseHandle(token);
        }
        CloseHandle(handle);
        about.TokenIsElevated != 0
    }
}

pub(crate) fn class(window: HWND) -> String {
    let mut name = [0_u16; 128];
    unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    text(&name)
}

/// There, but kept out of sight by Windows.
pub(crate) fn cloaked(window: HWND) -> bool {
    let mut hidden = 0_u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED as u32, (&raw mut hidden).cast(), 4) };
    hidden != 0
}

/// A Store app's window belongs to Windows, with the app's own inside.
pub(crate) fn owner(window: HWND) -> u32 {
    let mut process = 0;
    unsafe {
        GetWindowThreadProcessId(window, &mut process);
        if class(window) == "ApplicationFrameWindow" {
            let inside = FindWindowExW(window, ptr::null_mut(), wide("Windows.UI.Core.CoreWindow").as_ptr(), ptr::null());
            if !inside.is_null() {
                GetWindowThreadProcessId(inside, &mut process);
            }
        }
    }
    process
}

/// The app that a program's windows belong to.
fn app_exe(path: &str) -> String {
    let exe = path.rsplit('\\').next().unwrap_or_default().to_lowercase();
    match exe.as_str() {
        "steamwebhelper.exe" => "steam.exe".into(),
        _ => exe,
    }
}

impl Windows for Pc {
    fn desks(&mut self) -> Vec<Desk> {
        let shown = shown();
        let desk = |part: Part| {
            let id = shown.iter().find(|s| s.part == part.name)?.id.clone();
            Some(Desk { id, whole: area(part.whole), work: area(part.work), main: part.main })
        };
        let mut all: Vec<Desk> = parts().into_iter().filter_map(desk).collect();
        all.sort_by_key(|d| (d.whole.left, d.whole.top));
        all
    }

    fn windows(&mut self) -> Vec<Open> {
        unsafe extern "system" fn add(window: HWND, all: LPARAM) -> i32 {
            unsafe { (*(all as *mut Vec<HWND>)).push(window) };
            1
        }
        let mut all: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(add), (&raw mut all) as LPARAM) };
        let (parts, shown, own) = (parts(), shown(), unsafe { GetCurrentProcessId() });
        let open = |window: HWND| unsafe {
            if IsWindowVisible(window) == 0 || !GetWindow(window, GW_OWNER).is_null() {
                return None;
            }
            let (style, more) = (GetWindowLongW(window, GWL_STYLE) as u32, GetWindowLongW(window, GWL_EXSTYLE) as u32);
            // On another desktop, or an app that Windows has put to sleep.
            if cloaked(window) || more & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 || is_windows_own(&class(window)) {
                return None;
            }
            let process = owner(window);
            let exe = app_exe(&path_of(process));
            if process == own || exe.is_empty() {
                return None;
            }
            let part = parts.iter().find(|p| p.handle == MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST))?;
            let (mut now, mut about): (RECT, WINDOWPLACEMENT) = (std::mem::zeroed(), std::mem::zeroed());
            about.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowRect(window, &mut now) == 0 || GetWindowPlacement(window, &mut about) == 0 {
                return None;
            }
            let (big, small) = (IsZoomed(window) != 0, IsIconic(window) != 0);
            let mut place = area(now);
            if big || small {
                // Counted from where the taskbar leaves off.
                let (x, y) = (part.work.left - part.whole.left, part.work.top - part.whole.top);
                let at = area(about.rcNormalPosition);
                place = Area { left: at.left + x, top: at.top + y, right: at.right + x, bottom: at.bottom + y };
            }
            if place.wide() < 40 || place.high() < 40 {
                return None;
            }
            let covers = now.left <= part.whole.left && now.top <= part.whole.top && now.right >= part.whole.right && now.bottom >= part.whole.bottom;
            let full = covers && !small && (!big || style & WS_CAPTION != WS_CAPTION);
            let fixed = if out_of_reach(process) { Some(Fixed::Admin) } else { full.then_some(Fixed::Full) };
            let desk = shown.iter().find(|s| s.part == part.name).map(|s| s.id.clone());
            Some(Open { window: window as isize, exe, area: place, desk, big: big || small && about.flags & WPF_RESTORETOMAXIMIZED != 0, small, sizes: style & WS_THICKFRAME != 0, fixed })
        };
        all.into_iter().filter_map(open).collect()
    }

    fn put(&mut self, open: &Open, to: Area, big: bool) {
        let window = open.window as HWND;
        unsafe {
            if open.small {
                // It stays where it is in the taskbar, and comes back at the right place.
                let mut about: WINDOWPLACEMENT = std::mem::zeroed();
                about.length = size_of::<WINDOWPLACEMENT>() as u32;
                if GetWindowPlacement(window, &mut about) != 0 {
                    let middle = |a: Area| ((a.left + a.right) / 2, (a.top + a.bottom) / 2);
                    let (x, y) = middle(to);
                    let part = parts().into_iter().find(|p| (p.whole.left..p.whole.right).contains(&x) && (p.whole.top..p.whole.bottom).contains(&y));
                    let (x, y) = part.map_or((0, 0), |p| (p.work.left - p.whole.left, p.work.top - p.whole.top));
                    about.rcNormalPosition = RECT { left: to.left - x, top: to.top - y, right: to.right - x, bottom: to.bottom - y };
                    about.showCmd = SW_SHOWMINNOACTIVE as u32;
                    about.flags = WPF_ASYNCWINDOWPLACEMENT | if big { WPF_RESTORETOMAXIMIZED } else { 0 };
                    SetWindowPlacement(window, &about);
                }
                return;
            }
            if open.big {
                ShowWindowAsync(window, SW_SHOWNOACTIVATE);
            }
            SetWindowPos(window, ptr::null_mut(), to.left, to.top, to.wide(), to.high(), SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER);
            if big {
                ShowWindowAsync(window, SW_MAXIMIZE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::System;
    use std::time::Duration;

    #[test]
    fn windows_belong_to_the_app_and_not_its_helper() {
        assert_eq!(app_exe(r"C:\Program Files (x86)\Steam\bin\cef\cef.win7x64\steamwebhelper.exe"), "steam.exe");
        assert_eq!(app_exe(r"C:\Program Files\Google\Chrome\Application\Chrome.EXE"), "chrome.exe");
        assert_eq!(app_exe(""), "");
    }

    /// Only looks. Run it by name.
    #[test]
    #[ignore]
    fn this_pc() {
        let mut pc = Pc::new();
        let since = std::time::Instant::now();
        println!("{:#?} in {:?}", pc.monitors(), since.elapsed());
        let since = std::time::Instant::now();
        println!("{:?} in {:?}, {:?}", pc.present(), since.elapsed(), pc.moment());
        println!("{:#?}", pc.desks());
        for open in pc.windows() {
            println!("{open:?}");
        }
    }

    // The two below change something real, if only for a moment. They do nothing unless they're told exactly what they may touch.

    /// Puts a monitor back however the test ends.
    struct Back(String, u8);

    impl Drop for Back {
        fn drop(&mut self) {
            for _ in 0..5 {
                let done = Pc::new().set_brightness(&self.0, self.1);
                std::thread::sleep(Duration::from_millis(400));
                if done.is_ok() && Pc::new().brightness().contains(&(self.0.clone(), self.1)) {
                    return;
                }
            }
            println!("NOT BACK: {} should be {}", self.0, self.1);
        }
    }

    /// `SCENES_REAL_MONITOR=GSM5CEA`: that one goes from 100 to 90 and back. It has to be the only one, and at 100.
    #[test]
    #[ignore = "changes a real monitor"]
    fn one_small_step_and_back() {
        let Ok(model) = std::env::var("SCENES_REAL_MONITOR") else { return println!("nothing was done") };
        let mut pc = Pc::new();
        let all = pc.monitors();
        let [one] = &all[..] else { panic!("not exactly one monitor: {all:?}") };
        assert!(!model.is_empty() && one.id.starts_with(&format!("{model}-")) && one.answer == Answer::Ready(100), "{one:?}");
        let back = Back(one.id.clone(), 100);
        assert!(pc.set_brightness(&one.id, 90).is_ok());
        std::thread::sleep(Duration::from_millis(1500));
        let there = pc.brightness();
        drop(back);
        let after = pc.brightness();
        println!("100, then {there:?}, then {after:?}");
        assert_eq!((there, after), (vec![(one.id.clone(), 90)], vec![(one.id.clone(), 100)]));
    }

    /// `SCENES_REAL_WINDOW=mspaint.exe`: that app's only window is moved and put back in its place. Every other window has to stay.
    #[test]
    #[ignore = "moves a real window"]
    fn one_window_and_back() {
        let Ok(exe) = std::env::var("SCENES_REAL_WINDOW") else { return println!("nothing was done") };
        let mut pc = Pc::new();
        let all = pc.windows();
        let mine: Vec<Open> = all.iter().filter(|w| w.exe == exe).cloned().collect();
        let [mine] = &mine[..] else { panic!("not exactly one window of {exe}") };
        assert!(!mine.big && !mine.small && mine.sizes && mine.fixed.is_none(), "{mine:?}");
        let (mut places, _) = crate::places::save(&mut pc, &[]);
        places.retain(|p| p.exe == exe);
        assert_eq!(places.len(), 1);
        let area = |pc: &mut Pc, window: isize| pc.windows().into_iter().find(|w| w.window == window).map(|w| w.area);
        let to = Area::new(mine.area.left + 120, mine.area.top + 90, mine.area.wide() - 160, mine.area.high() - 120);
        pc.put(mine, to, false);
        std::thread::sleep(Duration::from_millis(1000));
        let moved = area(&mut pc, mine.window);
        let words = crate::places::put(&mut pc, &places, &[], &[], crate::places::SOON, &|| true);
        let after = area(&mut pc, mine.window);
        println!("{:?}, then {moved:?}, then {after:?}, {words:?}", mine.area);
        assert_ne!(moved, Some(mine.area));
        assert_eq!((after, words.len()), (Some(mine.area), 0));
        for other in all.iter().filter(|w| w.exe != exe) {
            assert!(area(&mut pc, other.window).is_none_or(|now| now == other.area), "{} moved", other.exe);
        }
    }
}
