//! What each question to Windows costs in memory, and what's left of it once the thread that asked has gone. It only reads.
//!
//! `cargo run --release --example rest -- end` also closes COM on each thread and lets go of what nobody uses.
use scenes::{glow::Glow, places::Windows, system::System, windows_system::Pc};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoFreeUnusedLibrariesEx, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::{ProcessStatus::*, Threading::GetCurrentProcess};

fn held() -> [usize; 3] {
    unsafe {
        let mut now: PROCESS_MEMORY_COUNTERS_EX2 = std::mem::zeroed();
        now.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut now).cast(), now.cb);
        [now.WorkingSetSize, now.PrivateWorkingSetSize, now.PrivateUsage]
    }
}

fn main() {
    let end = std::env::args().any(|word| word == "end");
    let mut last = held();
    let mut say = |what: &str, took: Duration| {
        std::thread::sleep(Duration::from_millis(1500));
        let now = held();
        let kb = |at: usize| (now[at] as isize - last[at] as isize) / 1024;
        println!("{what:34} all {:6} KB ({:+6})  own {:6} KB ({:+6})  promised {:6} KB ({:+6})  {took:?}", now[0] / 1024, kb(0), now[1] / 1024, kb(1), now[2] / 1024, kb(2));
        last = now;
    };
    // The window's own thread has COM for as long as the app runs, so what's loaded isn't dropped with the last asker.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    say("at the start", Duration::ZERO);
    let mut ask = |what: &str, how: fn(&mut Pc)| {
        let from = Instant::now();
        std::thread::spawn(move || {
            how(&mut Pc::new());
            if end {
                unsafe { CoUninitialize() };
            }
        })
        .join()
        .unwrap();
        let took = from.elapsed();
        if end {
            unsafe {
                CoFreeUnusedLibrariesEx(0, None);
                std::thread::sleep(Duration::from_millis(100));
                CoFreeUnusedLibrariesEx(0, None);
            }
        }
        say(what, took);
    };
    ask("clock", |pc| {
        pc.clock();
    });
    ask("outputs and mics", |pc| drop((pc.outputs(), pc.mics())));
    ask("outputs again", |pc| drop(pc.outputs()));
    ask("monitors", |pc| drop((pc.desks(), pc.connected(), pc.monitors())));
    ask("the Start menu's list", |pc| println!("{} apps", pc.apps().len()));
    ask("the Start menu's list again", |pc| drop(pc.apps()));
    ask("three icons", |pc| {
        for app in pc.apps().iter().take(3) {
            drop(pc.picture(app));
        }
    });
    ask("three icons again", |pc| {
        for app in pc.apps().iter().take(3) {
            drop(pc.picture(app));
        }
    });
}
