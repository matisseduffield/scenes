//! Writes the app's sounds as files, without playing them: `cargo run --example wavs -- sounds`.
use scenes::cues::Cue;

fn main() -> std::io::Result<()> {
    let folder = std::path::PathBuf::from(std::env::args().nth(1).expect("which folder"));
    std::fs::create_dir_all(&folder)?;
    for cue in Cue::EACH {
        std::fs::write(folder.join(format!("{cue:?}.wav").to_lowercase()), cue.file(100))?;
    }
    Ok(())
}
