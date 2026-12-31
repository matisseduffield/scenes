//! The games Steam has here, whether each is running, and whether it has a logo. It only reads. `cargo run --example games`
use scenes::{system::System, windows_system::Pc};

fn main() {
    let mut pc = Pc::new();
    let started = std::time::Instant::now();
    let games = pc.games();
    println!("{} games in {:.1} ms", games.len(), started.elapsed().as_secs_f64() * 1000.0);
    for game in &games {
        let logo = pc.picture(game).map_or_else(|| "no logo".into(), |logo| format!("logo {}", logo.width()));
        println!("{:<12} {:<44} {logo}{}", game.id.as_deref().unwrap_or_default(), game.name, if pc.running(game) { ", RUNNING" } else { "" });
    }
    if let Some(game) = games.first() {
        let started = std::time::Instant::now();
        let _ = (0..100).filter(|_| pc.running(game)).count();
        println!("a look takes {:.2} ms", started.elapsed().as_secs_f64() * 10.0);
    }
}
