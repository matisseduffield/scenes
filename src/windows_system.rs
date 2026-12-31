//! The real PC: sound through Windows' own audio, screens through its display settings, apps through the Start menu's list.
//! Everything here is asked of Windows politely. Nothing is ever ended by force, and nothing needs an administrator.

use crate::{
    cues::Cue,
    icon,
    scene::{App, Clock, own_file},
    steam,
    windows_desk::{class, cloaked, each_monitor, is_called, owner},
    system::{Ask, Done, Kind, Layout, Output, Sound, System, Trouble},
};
use std::{cell::OnceCell, ffi::c_void, os::windows::process::CommandExt, path::PathBuf, ptr, sync::Mutex, time::Duration};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        Storage::EnhancedStorage::{PKEY_Link_Arguments, PKEY_Link_TargetParsingPath},
        System::Com::*,
        UI::Shell::{BHID_EnumItems, Common::COMDLG_FILTERSPEC, FOLDERID_AppsFolder, FileOpenDialog, FileSaveDialog, IEnumShellItems, IFileDialog, IShellItem, IShellItem2, IVirtualDesktopManager, KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, VirtualDesktopManager},
    },
    core::Interface,
};
use windows_core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, interface, w};
use windows_sys::Win32::{
    Devices::Display::*,
    Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM},
    Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
    System::{
        Diagnostics::ToolHelp::*,
        Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::GetLocalTime,
        Threading::*,
    },
    UI::{
        Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::{EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SW_SHOWNORMAL, WM_CLOSE, WS_EX_TOOLWINDOW},
    },
};

// Windows has no official way to choose the output for everything. This is the one that every program like this uses. The first
// ten aren't used and only keep their places. From Mixer.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text(from: PWSTR) -> String {
    // Windows made it for us, and wants it given back.
    unsafe {
        let text = from.to_string().unwrap_or_default();
        CoTaskMemFree(Some(from.0.cast()));
        text
    }
}

fn failed(why: impl ToString) -> Trouble {
    Trouble::Failed(why.to_string())
}

/// "Headphones (HyperX Cloud Alpha Wireless)" is a HyperX Cloud Alpha Wireless. From Mixer.
pub fn short_name(full: &str) -> String {
    const PLAIN: &[&str] = &["headphones", "headset", "speakers", "speaker", "headset earphone", "digital output", "digital audio", "line out", "output", "earphones", "microphone", "line in"];
    let Some((what, of)) = full.strip_suffix(')').and_then(|rest| rest.split_once(" (")) else { return full.trim().to_owned() };
    // Windows numbers a second one of the same: "Speakers (2- Yeti X)".
    let plain = |text: &str| {
        let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
        if rest.len() == text.len() { text.trim().to_owned() } else { rest.trim_start().strip_prefix('-').map_or(text, str::trim).to_owned() }
    };
    if PLAIN.contains(&plain(what).to_lowercase().as_str()) { plain(of) } else { plain(what) }
}

/// `form` is what Windows says it looks like: three is headphones, five a headset and nine a screen.
pub fn kind(full: &str, form: &str) -> Kind {
    let full = full.to_lowercase();
    let has = |word: &str| full.contains(word);
    if has("sonar") {
        return if has("gaming") { Kind::Gaming } else if has("chat") { Kind::Chat } else { Kind::Other };
    }
    match form {
        _ if ["virtual", "voicemeeter", "vb-audio", "wave link"].iter().any(|word| has(word)) => Kind::Other,
        "3" | "5" => Kind::Headset,
        "9" => Kind::Monitor,
        _ if has("buds") || has("airpods") => Kind::Headset,
        _ => Kind::Other,
    }
}

/// Whether a program's file belongs to an app from the store, such as `Claude_pzs8sxrjxfjjc!Claude`. Its folder has the version in
/// the middle: `C:\Program Files\WindowsApps\Claude_1.2.3.0_x64__pzs8sxrjxfjjc\...`.
pub fn from_store(id: &str, path: &str) -> bool {
    let Some((name, maker)) = id.split_once('!').and_then(|(family, _)| family.rsplit_once('_')) else { return false };
    let path = path.to_lowercase();
    let Some((_, rest)) = path.split_once("\\windowsapps\\") else { return false };
    let folder = rest.split('\\').next().unwrap_or_default();
    folder.starts_with(&format!("{}_", name.to_lowercase())) && folder.ends_with(&format!("_{}", maker.to_lowercase()))
}

fn written(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (mut text, mut long) = ([0u16; 1024], 2048);
    let read = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), text.as_mut_ptr().cast(), &mut long) };
    (read == 0).then(|| String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())]))
}

/// Steam writes down whether each of its games is running. If Steam itself ended in the middle of one, that's never taken back.
fn game_runs(number: u32) -> bool {
    let (mut on, mut long) = (0u32, 4);
    let key = wide(&format!("Software\\Valve\\Steam\\Apps\\{number}"));
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), wide("Running").as_ptr(), RRF_RT_REG_DWORD, ptr::null_mut(), (&raw mut on).cast(), &mut long) };
    read == 0 && on != 0 && processes().iter().any(|p| p.exe == "steam.exe")
}

/// One line of the Start menu's list.
#[derive(Clone, Debug)]
pub struct Listed {
    pub app: App,
    /// The program's file, if Windows says.
    pub path: Option<PathBuf>,
}

/// The one that's meant: the one that was picked, or else the one with that file, or that name.
pub fn meant<'a>(list: &'a [Listed], app: &App) -> Option<&'a Listed> {
    list.iter()
        .find(|l| app.id.is_some() && l.app.id == app.id)
        .or_else(|| list.iter().find(|l| !app.exe.is_empty() && l.app.exe == app.exe))
        .or_else(|| list.iter().find(|l| l.app.name.eq_ignore_ascii_case(&app.name)))
}

struct Process {
    id: u32,
    exe: String,
}

fn processes() -> Vec<Process> {
    let mut all = Vec::new();
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return all;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 {
            let long = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            all.push(Process { id: entry.th32ProcessID, exe: String::from_utf16_lossy(&entry.szExeFile[..long]).to_lowercase() });
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
    }
    all
}

pub(crate) fn path_of(process: u32) -> String {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return String::new();
        }
        let (mut path, mut long) = ([0u16; 1024], 1024);
        let asked = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut long);
        CloseHandle(handle);
        if asked != 0 { String::from_utf16_lossy(&path[..long as usize]) } else { String::new() }
    }
}

/// The desktop and the taskbars belong to File Explorer. Asked to close, they offer to shut Windows down.
pub(crate) fn is_windows_own(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// The inside of a Store app stands on its own only while nobody sees it.
fn unseen(class: &str) -> bool {
    is_windows_own(class) || class == "Windows.UI.Core.CoreWindow"
}

/// The windows someone can see that belong to these, but not those that hang on another window.
fn windows_of(processes: &[u32]) -> Vec<isize> {
    unsafe extern "system" fn add(window: HWND, all: LPARAM) -> i32 {
        unsafe {
            let tool = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null() && !tool {
                (*(all as *mut Vec<(isize, u32)>)).push((window as isize, owner(window)));
            }
        }
        1
    }
    let mut all: Vec<(isize, u32)> = Vec::new();
    unsafe { EnumWindows(Some(add), (&raw mut all) as LPARAM) };
    all.retain(|(window, owner)| processes.contains(owner) && !unseen(&class(*window as HWND)));
    if all.iter().any(|(window, _)| cloaked(*window as HWND)) {
        // On another desktop it's as open as on this one. Hidden on this one, it's a Store app that was closed and is only kept warm.
        let desktops: Option<IVirtualDesktopManager> = unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL) }.ok();
        let elsewhere = |window| desktops.as_ref().is_none_or(|all| unsafe { all.IsWindowOnCurrentVirtualDesktop(windows::Win32::Foundation::HWND(window)) }.is_ok_and(|here| !here.as_bool()));
        all.retain(|(window, _)| !cloaked(*window as HWND) || elsewhere(*window as HWND));
    }
    all.into_iter().map(|(window, _)| window).collect()
}

type Paths = Vec<DISPLAYCONFIG_PATH_INFO>;
type Modes = Vec<DISPLAYCONFIG_MODE_INFO>;

pub(crate) fn displays(which: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<(Paths, Modes)> {
    unsafe {
        // The screens may change between the two questions.
        for _ in 0..3 {
            let (mut many, mut modes) = (0, 0);
            if GetDisplayConfigBufferSizes(which, &mut many, &mut modes) != 0 {
                return None;
            }
            let mut paths: Paths = vec![std::mem::zeroed(); many as usize];
            let mut all: Modes = vec![std::mem::zeroed(); modes as usize];
            if QueryDisplayConfig(which, &mut many, paths.as_mut_ptr(), &mut modes, all.as_mut_ptr(), ptr::null_mut()) == 0 {
                paths.truncate(many as usize);
                all.truncate(modes as usize);
                return Some((paths, all));
            }
        }
    }
    None
}

/// Windows isn't told to remember it (SDC_SAVE_TO_DATABASE), so that a restart always brings back the screens there were, whatever
/// went wrong here.
fn apply(paths: &Paths, modes: &Modes) -> Done {
    let flags = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
    let done = unsafe { SetDisplayConfig(paths.len() as u32, paths.as_ptr(), modes.len() as u32, modes.as_ptr(), flags) };
    if done == 0 { Ok(()) } else { Err(failed(done)) }
}

/// Only the paths that show the desktop's own corner, which is what makes a screen the main one, and the modes they use.
fn main_part(paths: &Paths, modes: &Modes) -> (Paths, Modes) {
    let mut out = (Vec::new(), Vec::new());
    for path in paths {
        let source = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
        let target = unsafe { path.targetInfo.Anonymous.modeInfoIdx } as usize;
        let Some(mode) = modes.get(source).filter(|mode| mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) else { continue };
        let at = unsafe { mode.Anonymous.sourceMode.position };
        if (at.x, at.y) != (0, 0) {
            continue;
        }
        let mut path = *path;
        path.sourceInfo.Anonymous.modeInfoIdx = out.1.len() as u32;
        out.1.push(*mode);
        if let Some(mode) = modes.get(target) {
            path.targetInfo.Anonymous.modeInfoIdx = out.1.len() as u32;
            out.1.push(*mode);
        }
        out.0.push(path);
    }
    out
}

fn to_hex<T>(all: &[T]) -> String {
    let bytes = unsafe { std::slice::from_raw_parts(all.as_ptr().cast::<u8>(), size_of_val(all)) };
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `T` has to be made of plain numbers, as those two of Windows are.
fn from_hex<T: Copy>(text: &str) -> Option<Vec<T>> {
    let bytes: Vec<u8> = (0..text.len() / 2).map(|i| text.get(2 * i..2 * i + 2).and_then(|two| u8::from_str_radix(two, 16).ok())).collect::<Option<_>>()?;
    let exact = !bytes.is_empty() && text.len().is_multiple_of(2) && bytes.len().is_multiple_of(size_of::<T>());
    exact.then(|| bytes.chunks_exact(size_of::<T>()).map(|one| unsafe { one.as_ptr().cast::<T>().read_unaligned() }).collect())
}

pub struct Pc {
    /// Windows' part for sound. It's only loaded once sound is asked about, which looking at the clock never does.
    devices: OnceCell<Option<IMMDeviceEnumerator>>,
    list: Option<Vec<Listed>>,
}

impl Pc {
    /// For the thread it's made on.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        unsafe {
            // Already done on this thread is fine too.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        Self { devices: OnceCell::new(), list: None }
    }

    fn devices(&self) -> Option<&IMMDeviceEnumerator> {
        self.devices.get_or_init(|| unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()).as_ref()
    }

    fn default(&self, role: ERole) -> Option<String> {
        self.default_of(eRender, role)
    }

    /// Everything that plays or listens, also what's switched off. It only reads.
    fn all(&self, flow: EDataFlow) -> Vec<Output> {
        let Some(devices) = self.devices() else { return Vec::new() };
        unsafe {
            let Ok(all) = devices.EnumAudioEndpoints(flow, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0)) else { return Vec::new() };
            let one = |i| -> windows_core::Result<Output> {
                let device = all.Item(i)?;
                let store = device.OpenPropertyStore(STGM_READ)?;
                let ask = |key: &PROPERTYKEY| store.GetValue(key).map(|value| value.to_string()).unwrap_or_default();
                let full = ask(&PKEY_Device_FriendlyName);
                let kind = if flow == eCapture { Kind::Mic } else { kind(&full, &ask(&PKEY_AudioEndpoint_FormFactor)) };
                Ok(Output { id: text(device.GetId()?), name: short_name(&full), kind, off: device.GetState()? != DEVICE_STATE_ACTIVE })
            };
            (0..all.GetCount().unwrap_or(0)).filter_map(|i| one(i).ok()).collect()
        }
    }

    fn default_of(&self, flow: EDataFlow, role: ERole) -> Option<String> {
        unsafe { self.devices()?.GetDefaultAudioEndpoint(flow, role).and_then(|device| device.GetId()) }.ok().map(text)
    }

    /// All of it or nothing.
    fn choose(&self, flow: EDataFlow, to: &Sound) -> Done {
        let (before, now) = (self.default_of(flow, eConsole), self.default_of(flow, eMultimedia));
        let policy: IPolicyConfig = unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }.map_err(failed)?;
        let set = |to: &str, role| unsafe { policy.set_default_endpoint(PCWSTR(wide(to).as_ptr()), role) }.is_ok();
        // It's undocumented, so its word isn't enough.
        let done = set(&to.main, eConsole) && set(&to.main, eMultimedia) && self.default_of(flow, eMultimedia).as_ref() == Some(&to.main);
        if !done {
            for (was, role) in [(before, eConsole), (now, eMultimedia)] {
                if let Some(was) = was.filter(|was| self.default_of(flow, role).as_ref() != Some(was)) {
                    set(&was, role);
                }
            }
            return Err(failed("Windows kept the old one"));
        }
        set(&to.calls, eCommunications);
        Ok(())
    }

    fn loudness(&self, output: &str) -> Option<IAudioEndpointVolume> {
        unsafe { self.devices()?.GetDevice(PCWSTR(wide(output).as_ptr())).and_then(|device| device.Activate(CLSCTX_ALL, None)) }.ok()
    }

    pub fn list(&mut self) -> &[Listed] {
        self.list.get_or_insert_with(|| start_menu().unwrap_or_default())
    }

    /// Its processes: those with its file's name, or for an app from the store those from its folder.
    fn processes_of(&mut self, app: &App) -> Vec<u32> {
        if steam::number(app).is_some() {
            return Vec::new();
        }
        let found = meant(self.list(), app).map(|l| l.app.clone()).unwrap_or_else(|| app.clone());
        let all = processes();
        match &found.id {
            Some(id) if id.contains('!') => {
                // Asking every process where it lives takes a moment, and most have another name.
                all.iter().filter(|p| app.exe.is_empty() || p.exe == app.exe).filter(|p| from_store(id, &path_of(p.id))).map(|p| p.id).collect()
            }
            // The list may know it by another file, such as one that only starts it.
            _ => all.iter().filter(|p| !p.exe.is_empty() && (p.exe == app.exe || p.exe == found.exe)).map(|p| p.id).collect(),
        }
    }
}

/// The least, what it is now and the most, for a screen whose brightness can be changed.
pub(crate) fn range(screen: *mut c_void) -> Option<(u32, u32, u32)> {
    let (mut least, mut now, mut most) = (0, 0, 0);
    let there = unsafe { GetMonitorBrightness(screen, &mut least, &mut now, &mut most) } != 0;
    (there && most > least).then(|| (least, now.clamp(least, most), most))
}

/// How bright that is from 0 to 100, and back. To the nearest, or a monitor that counts to something else would be a little darker
/// every time it gets back what it had.
pub(crate) fn percent((least, now, most): (u32, u32, u32)) -> u8 {
    ((u64::from(now - least) * 200 / u64::from(most - least) + 1) / 2) as u8
}

fn own_steps(least: u32, most: u32, to: u8) -> u32 {
    least + ((u64::from(most - least) * u64::from(to.min(100)) + 50) / 100) as u32
}

/// Heard on whatever plays now. That isn't changed, and nor is its volume.
pub fn play(cue: Cue, volume: u8) {
    // It plays on after this, so the sound has to stay where it is until the next one.
    static SOUND: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let mut sound = SOUND.lock().unwrap();
    unsafe {
        // Lets go of the last one before that's thrown away.
        PlaySoundW(ptr::null(), ptr::null_mut(), 0);
        *sound = cue.file(volume);
        PlaySoundW(sound.as_ptr().cast(), ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// The same window for the demo, which has nothing else of this. Its thread may not have used any COM yet.
pub fn pick(what: Ask) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    ask_file(what).ok()
}

fn ask_file(what: Ask) -> windows_core::Result<PathBuf> {
    let save = what == Ask::Save;
    let pictures: Vec<String> = crate::backdrop::KINDS.iter().map(|kind| format!("*.{kind}")).collect();
    let pictures = windows_core::HSTRING::from(pictures.join(";"));
    let kinds = [if what == Ask::Picture {
        COMDLG_FILTERSPEC { pszName: w!("Pictures"), pszSpec: windows_core::PCWSTR(pictures.as_ptr()) }
    } else {
        COMDLG_FILTERSPEC { pszName: w!("Scenes"), pszSpec: w!("*.json") }
    }];
    unsafe {
        // In front of the settings, if they're what's being used.
        let front = GetForegroundWindow();
        let mut whose = 0;
        GetWindowThreadProcessId(front, &mut whose);
        let over = (whose == std::process::id()).then_some(windows::Win32::Foundation::HWND(front));
        let window: IFileDialog = CoCreateInstance(if save { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_ALL)?;
        window.SetFileTypes(&kinds)?;
        if what != Ask::Picture {
            window.SetDefaultExtension(w!("json"))?;
        }
        if save {
            window.SetFileName(w!("My scenes"))?;
        }
        window.Show(over)?;
        Ok(PathBuf::from(text(window.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?)))
    }
}

fn start_menu() -> windows_core::Result<Vec<Listed>> {
    let mut all: Vec<Listed> = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut one = [None];
            if items.Next(&mut one, None).is_err() {
                break;
            }
            let [Some(item)] = one else { break };
            let (Ok(name), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY).map(text), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(text)) else { continue };
            let path = item.cast::<IShellItem2>().and_then(|item| item.GetString(&PKEY_Link_TargetParsingPath)).ok().map(text).filter(|path| !path.is_empty());
            let args = item.cast::<IShellItem2>().and_then(|item| item.GetString(&PKEY_Link_Arguments)).ok().map(text);
            if let Some(app) = worth_listing(&name, &id, path.as_deref(), args.as_deref())
                && !all.iter().any(|l| l.app.name == app.name)
            {
                all.push(Listed { app, path: path.map(PathBuf::from) });
            }
        }
    }
    all.sort_by_key(|l| l.app.name.to_lowercase());
    Ok(all)
}

/// The Start menu also has web pages, manuals and ways to remove things.
pub fn worth_listing(name: &str, id: &str, path: Option<&str>, args: Option<&str>) -> Option<App> {
    let low = name.to_lowercase();
    let file = path.map(|path| path.rsplit('\\').next().unwrap_or(path).to_lowercase());
    let program = match &file {
        Some(file) => file.ends_with(".exe"),
        None => id.contains('!'),
    };
    // A folder in the Start menu says that it's File Explorer, and closing it would close every folder.
    if file.as_deref() == Some("explorer.exe") && id != "Microsoft.Windows.Explorer" {
        return None;
    }
    if !program || id.starts_with("http") || ["uninstall", "readme", "manual", "release notes"].iter().any(|word| low.contains(word)) {
        return None;
    }
    let name = if low == "google chrome" { "Chrome" } else { name };
    Some(App { name: name.to_owned(), exe: file.map(|file| own_file(&file, id, args)).unwrap_or_default(), id: Some(id.to_owned()) })
}

impl System for Pc {
    fn outputs(&mut self) -> Vec<Output> {
        self.all(eRender)
    }

    fn sound(&mut self) -> Option<Sound> {
        let main = self.default(eMultimedia)?;
        Some(Sound { calls: self.default(eCommunications).unwrap_or_else(|| main.clone()), main })
    }

    fn set_sound(&mut self, to: &Sound) -> Done {
        self.choose(eRender, to)
    }

    fn volume(&mut self, output: &str) -> Option<u8> {
        let part = unsafe { self.loudness(output)?.GetMasterVolumeLevelScalar() }.ok()?;
        Some((part * 100.0).round().clamp(0.0, 100.0) as u8)
    }

    fn set_volume(&mut self, output: &str, to: u8) -> Done {
        let volume = self.loudness(output).ok_or(Trouble::Missing)?;
        unsafe { volume.SetMasterVolumeLevelScalar(f32::from(to.min(100)) / 100.0, ptr::null()) }.map_err(failed)
    }

    fn muted(&mut self, output: &str) -> bool {
        self.loudness(output).and_then(|volume| unsafe { volume.GetMute() }.ok()).is_some_and(|muted| muted.as_bool())
    }

    fn mics(&mut self) -> Vec<Output> {
        self.all(eCapture)
    }

    fn mic(&mut self) -> Option<Sound> {
        let main = self.default_of(eCapture, eMultimedia)?;
        Some(Sound { calls: self.default_of(eCapture, eCommunications).unwrap_or_else(|| main.clone()), main })
    }

    fn set_mic(&mut self, to: &Sound) -> Done {
        self.choose(eCapture, to)
    }

    fn brightness(&mut self) -> Vec<(String, u8)> {
        let mut all = Vec::new();
        each_monitor(&mut |name, _, screen| {
            if let Some(range) = range(screen) {
                all.push((name.to_owned(), percent(range)));
            }
        });
        all
    }

    fn set_brightness(&mut self, wanted: &str, to: u8) -> Done {
        let mut done = Err(Trouble::Missing);
        each_monitor(&mut |name, _, screen| {
            if is_called(name, wanted) {
                done = match range(screen) {
                    Some((least, _, most)) if unsafe { SetMonitorBrightness(screen, own_steps(least, most, to)) } != 0 => Ok(()),
                    _ => Err(failed("it doesn't listen")),
                };
            }
        });
        done
    }

    fn clock(&mut self) -> Clock {
        let mut now = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut now) };
        Clock::new(now.wYear.into(), now.wMonth.into(), now.wDay.into(), now.wHour * 60 + now.wMinute)
    }

    fn play(&mut self, cue: Cue, volume: u8) {
        play(cue, volume);
    }

    fn ask_file(&mut self, what: Ask) -> Option<PathBuf> {
        ask_file(what).ok()
    }

    fn layout(&mut self) -> Option<Layout> {
        let (paths, modes) = displays(QDC_ONLY_ACTIVE_PATHS)?;
        Some(Layout { screens: paths.len(), details: format!("{}/{}", to_hex(&paths), to_hex(&modes)) })
    }

    fn connected(&mut self) -> usize {
        let Some((paths, _)) = displays(QDC_ALL_PATHS) else { return 0 };
        let mut there: Vec<_> = paths.iter().filter(|p| p.targetInfo.targetAvailable != 0).map(|p| (p.targetInfo.adapterId.HighPart, p.targetInfo.adapterId.LowPart, p.targetInfo.id)).collect();
        there.sort_unstable();
        there.dedup();
        there.len()
    }

    fn all_screens(&mut self) -> Done {
        // Windows remembers how these screens stood next to each other the last time, with how fast each was.
        let done = unsafe { SetDisplayConfig(0, ptr::null(), 0, ptr::null(), SDC_APPLY | SDC_TOPOLOGY_EXTEND) };
        if done == 0 { Ok(()) } else { Err(failed(done)) }
    }

    fn main_only(&mut self) -> Done {
        let (paths, modes) = displays(QDC_ONLY_ACTIVE_PATHS).ok_or_else(|| failed("Windows didn't say"))?;
        let (paths, modes) = main_part(&paths, &modes);
        // Never none at all.
        if paths.is_empty() { Err(failed("no main screen")) } else { apply(&paths, &modes) }
    }

    fn set_layout(&mut self, to: &Layout) -> Done {
        let (paths, modes) = to.details.split_once('/').and_then(|(paths, modes)| Some((from_hex(paths)?, from_hex(modes)?))).ok_or_else(|| failed("unreadable"))?;
        apply(&paths, &modes)
    }

    fn running(&mut self, app: &App) -> bool {
        match steam::number(app) {
            Some(number) => game_runs(number),
            None => !self.processes_of(app).is_empty(),
        }
    }

    fn shows(&mut self, app: &App) -> bool {
        let mut its = self.processes_of(app);
        if app.exe == "steam.exe" && !its.is_empty() {
            // Its windows belong to a helper.
            its.extend(processes().iter().filter(|p| p.exe == "steamwebhelper.exe").map(|p| p.id));
        }
        !its.is_empty() && !windows_of(&its).is_empty()
    }

    fn file(&mut self, app: &App) -> Option<String> {
        let its = self.processes_of(app);
        let whose = owner(*windows_of(&its).first()? as HWND);
        processes().into_iter().find(|p| p.id == whose).map(|p| p.exe)
    }

    fn open(&mut self, app: &App) -> Done {
        let id = meant(self.list(), app).and_then(|l| l.app.id.clone()).ok_or(Trouble::Missing)?;
        let (verb, file) = (wide("open"), wide(&format!("shell:AppsFolder\\{id}")));
        let mut about: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        about.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        about.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
        (about.lpVerb, about.lpFile, about.nShow) = (verb.as_ptr(), file.as_ptr(), SW_SHOWNORMAL);
        if unsafe { ShellExecuteExW(&mut about) } != 0 { Ok(()) } else { Err(failed(std::io::Error::last_os_error())) }
    }

    fn ask_to_close(&mut self, app: &App) -> Done {
        if app.exe == "steam.exe" {
            let path = meant(self.list(), app).and_then(|l| l.path.clone()).ok_or(Trouble::Missing)?;
            const NO_CONSOLE: u32 = 0x0800_0000;
            return std::process::Command::new(path).arg("-shutdown").creation_flags(NO_CONSOLE).spawn().map(drop).map_err(failed);
        }
        let windows = windows_of(&self.processes_of(app));
        let mut asked = false;
        for window in windows {
            asked |= unsafe { PostMessageW(window as *mut c_void, WM_CLOSE, 0, 0) } != 0;
        }
        if asked { Ok(()) } else { Err(failed("no window to ask")) }
    }

    fn apps(&mut self) -> Vec<App> {
        self.list().iter().map(|l| l.app.clone()).collect()
    }

    fn games(&mut self) -> Vec<App> {
        written(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath").map(|at| steam::games(&PathBuf::from(at.replace('/', "\\")))).unwrap_or_default()
    }

    fn picture(&mut self, app: &App) -> Option<image::RgbaImage> {
        if let Some(number) = steam::number(app) {
            let file = written(HKEY_LOCAL_MACHINE, &format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Steam App {number}"), "DisplayIcon").filter(|file| file.to_lowercase().ends_with(".ico"))?;
            return icon::of_file(&file);
        }
        let id = meant(self.list(), app)?.app.id.clone()?;
        icon::of_app(&id)
    }

    fn wait(&mut self, long: Duration) {
        std::thread::sleep(long);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_survives_being_written_down() {
        let mut path: DISPLAYCONFIG_PATH_INFO = unsafe { std::mem::zeroed() };
        path.targetInfo.id = 0xDEAD_BEEF;
        let back: Paths = from_hex(&to_hex(&[path, path])).unwrap();
        assert_eq!((back.len(), back[1].targetInfo.id), (2, 0xDEAD_BEEF));
        assert!(from_hex::<DISPLAYCONFIG_PATH_INFO>("abcd").is_none());
        assert!(from_hex::<DISPLAYCONFIG_PATH_INFO>("").is_none());
        assert!(from_hex::<u8>("zz").is_none());
    }

    #[test]
    fn main_only_keeps_the_screen_at_the_corner() {
        let mode = |x: i32| {
            let mut mode: DISPLAYCONFIG_MODE_INFO = unsafe { std::mem::zeroed() };
            mode.infoType = DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE;
            mode.Anonymous.sourceMode.position.x = x;
            mode
        };
        let mut target: DISPLAYCONFIG_MODE_INFO = unsafe { std::mem::zeroed() };
        target.infoType = DISPLAYCONFIG_MODE_INFO_TYPE_TARGET;
        let path = |id, source, target| {
            let mut path: DISPLAYCONFIG_PATH_INFO = unsafe { std::mem::zeroed() };
            path.targetInfo.id = id;
            path.sourceInfo.Anonymous.modeInfoIdx = source;
            path.targetInfo.Anonymous.modeInfoIdx = target;
            path
        };
        let (paths, modes) = main_part(&vec![path(1, 0, 1), path(2, 2, 3)], &vec![mode(-1920), target, mode(0), target]);
        assert_eq!((paths.len(), modes.len()), (1, 2));
        assert_eq!(paths[0].targetInfo.id, 2);
        assert_eq!(unsafe { (paths[0].sourceInfo.Anonymous.modeInfoIdx, paths[0].targetInfo.Anonymous.modeInfoIdx) }, (0, 1));
    }

    #[test]
    fn a_monitor_that_counts_differently_never_drifts() {
        for (least, most) in [(0, 100), (0, 255), (0, 10), (10, 60), (0, 70), (0, 1000), (0, 65_535), (1, 2)] {
            for to in 0..=100 {
                let told = own_steps(least, most, to);
                assert!((least..=most).contains(&told));
                // What it says of itself, written down and given back, is the very same.
                assert_eq!(percent((least, own_steps(least, most, percent((least, told, most))), most)), percent((least, told, most)), "{to} of {least} to {most}");
            }
            assert_eq!((percent((least, least, most)), percent((least, most, most))), (0, 100));
        }
        // One with fewer steps gets back the very step it was on.
        assert!((0..=70).all(|now| own_steps(0, 70, percent((0, now, 70))) == now));
    }

    #[test]
    fn closing_file_explorer_leaves_the_desktop_and_the_taskbar() {
        assert!(["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].into_iter().all(is_windows_own));
        assert!(!is_windows_own("CabinetWClass") && !is_windows_own(""));
    }

    #[test]
    fn store_apps_are_told_from_others_of_the_same_name() {
        let id = "Claude_pzs8sxrjxfjjc!Claude";
        assert!(from_store(id, r"C:\Program Files\WindowsApps\Claude_20.1.0.0_x64__pzs8sxrjxfjjc\app\claude.exe"));
        assert!(!from_store(id, r"C:\Users\someone\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\claude-code\claude.exe"));
        assert!(!from_store("Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
    }

    #[test]
    fn the_list_has_programs_only() {
        assert_eq!(worth_listing("Google Chrome", "Chrome", Some(r"C:\Google\chrome.exe"), None).unwrap(), App { name: "Chrome".into(), exe: "chrome.exe".into(), id: Some("Chrome".into()) });
        assert!(worth_listing("Steam Support Center", "http://support.example/", Some("http://support.example/"), None).is_none());
        assert!(worth_listing("Uninstall Thing", "x", Some(r"C:\Thing\unins000.exe"), None).is_none());
        assert!(worth_listing("Claude", "Claude_pzs8sxrjxfjjc!Claude", None, None).is_some());
        assert!(worth_listing("Notes", "notes", Some(r"C:\notes.pdf"), None).is_none());
        // A folder that some program put in the Start menu, and File Explorer itself.
        assert!(worth_listing("Development Kit", "Kit.Folder", Some(r"C:\Windows\explorer.exe"), Some(r"C:\Kits")).is_none());
        assert!(worth_listing("File Explorer", "Microsoft.Windows.Explorer", Some(r"C:\Windows\explorer.exe"), None).is_some());
    }

    #[test]
    fn an_app_started_by_its_updater_is_known_by_its_own_file() {
        let update = Some(r"C:\Users\x\AppData\Local\Discord\Update.exe");
        assert_eq!(worth_listing("Discord", "com.squirrel.Discord.Discord", update, None).unwrap().exe, "discord.exe");
        assert_eq!(worth_listing("Discord", "Discord", update, Some("--processStart Discord.exe")).unwrap().exe, "discord.exe");
        assert_eq!(worth_listing("Two Words", "x", update, Some("--processStart \"Two Words.exe\" --process-start-args \"--quiet\"")).unwrap().exe, "two words.exe");
        assert_eq!(worth_listing("Updates", "x", update, None).unwrap().exe, "", "it could be anyone's");
        assert_eq!(worth_listing("Battle.net", "x", Some(r"C:\Battle.net\Battle.net Launcher.exe"), None).unwrap().exe, "battle.net.exe");
    }

    #[test]
    fn apps_that_come_along_are_found_by_file_or_name() {
        let listed = |name: &str, exe: &str, id: &str| Listed { app: App { name: name.into(), exe: exe.into(), id: Some(id.into()) }, path: None };
        let list = [listed("Google Chrome", "chrome.exe", "Chrome"), listed("Claude", "", "Claude_x!Claude")];
        assert_eq!(meant(&list, &App::new("Chrome", "chrome.exe")).unwrap().app.id.as_deref(), Some("Chrome"));
        assert_eq!(meant(&list, &App::new("Claude", "claude.exe")).unwrap().app.id.as_deref(), Some("Claude_x!Claude"));
        assert!(meant(&list, &App::new("Spotify", "spotify.exe")).is_none());
    }

    #[test]
    fn outputs_have_short_names() {
        assert_eq!(short_name("Headphones (HyperX Cloud Alpha Wireless)"), "HyperX Cloud Alpha Wireless");
        assert_eq!(short_name("Speakers (2- Yeti X)"), "Yeti X");
        assert_eq!(short_name("1 - LG ULTRAGEAR+ (AMD High Definition Audio Device)"), "LG ULTRAGEAR+");
    }

    #[test]
    fn outputs_are_told_apart() {
        for (full, form, is) in [
            ("SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)", "3", Kind::Gaming),
            ("SteelSeries Sonar - Chat (SteelSeries Sonar Virtual Audio Device)", "5", Kind::Chat),
            ("SteelSeries Sonar - Media (SteelSeries Sonar Virtual Audio Device)", "3", Kind::Other),
            ("Headphones (HyperX Cloud Alpha Wireless)", "3", Kind::Headset),
            ("1 - LG ULTRAGEAR+ (AMD High Definition Audio Device)", "9", Kind::Monitor),
            ("Speakers (Yeti X)", "1", Kind::Other),
        ] {
            assert_eq!(kind(full, form), is, "{full}");
        }
    }
}
