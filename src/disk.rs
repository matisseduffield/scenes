//! Writing files so that there's always a whole one, the way Stash does it.

use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

const CHANGED: &str = "Couldn’t save: the disk didn’t keep what was written.";

/// Virus scanners hold on to a file for a moment, and Windows then refuses to touch it.
pub fn patiently<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for wait in [10, 30, 60, 120, 250, 500] {
        match action() {
            // 5 is access denied, 32 and 33 mean another program has it open.
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(Duration::from_millis(wait)),
            done => return done,
        }
    }
    action()
}

/// Files that are there but couldn't be read. What's in them isn't known, so they aren't written over before there's a copy.
static UNREAD: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub fn unread(path: &Path) -> bool {
    UNREAD.lock().unwrap().iter().any(|one| one == path)
}

/// Whether one that couldn't be read can be now. It never waits.
pub fn back(path: &Path) -> bool {
    let back = unread(path) && !matches!(fs::File::open(path), Err(e) if e.kind() != io::ErrorKind::NotFound);
    if back {
        UNREAD.lock().unwrap().retain(|one| one != path);
    }
    back
}

/// The file's contents, or None if there's no such file or something holds it for longer than some seconds.
pub fn read(path: &Path) -> Option<Vec<u8>> {
    for _ in 0..4 {
        match patiently(|| fs::read(path)) {
            Ok(bytes) => return Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(_) => {}
        }
    }
    UNREAD.lock().unwrap().push(path.to_owned());
    None
}

/// Keeps a copy under another name.
pub fn put_aside(path: &Path) -> io::Result<()> {
    let free = (1..100).map(|n| path.with_extension(format!("unreadable-{n}.json"))).find(|to| !to.exists());
    free.map_or(Ok(()), |to| patiently(|| fs::copy(path, &to)).map(drop))
}

/// Writes beside the target, flushes, checks, then swaps it in: a crash leaves the old file or the new one, never half of one.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |e: io::Error| format!("Couldn’t save: {e}");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    if unread(path) {
        put_aside(path).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(failed)?;
        UNREAD.lock().unwrap().retain(|one| one != path);
    }
    let mut name = path.file_name().ok_or("Couldn’t save: that isn’t a file name.")?.to_owned();
    name.push(".tmp");
    let fresh = path.with_file_name(name);
    let written = patiently(|| fs::File::create(&fresh))
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .map_err(failed)
        .and_then(|()| match patiently(|| fs::read(&fresh)) {
            Ok(back) if back == bytes => Ok(()),
            Ok(_) => Err(CHANGED.to_owned()),
            Err(e) => Err(failed(e)),
        })
        .and_then(|()| patiently(|| fs::rename(&fresh, path)).map_err(failed));
    if written.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    written?;
    match patiently(|| fs::read(path)) {
        Ok(back) if back != bytes => Err(CHANGED.to_owned()),
        _ => Ok(()),
    }
}
