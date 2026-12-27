#![windows_subsystem = "windows"]

mod app;

use eframe::egui;
use popup::{look, platform};
use scenes::NAME;

fn main() -> eframe::Result {
    let how = app::Start::read(std::env::args().skip(1));
    platform::call_it(how.name());
    if how.quit {
        platform::quit_other();
        return Ok(());
    }
    let (demo, quietly) = (how.demo, how.quietly);
    if !platform::first_instance(quietly) {
        return Ok(());
    }
    if !demo {
        platform::follow_move();
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(how.name())
            .with_app_id(how.name().to_lowercase())
            .with_icon(icon)
            .with_decorations(false)
            .with_has_shadow(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            // Starting with Windows shouldn't take the focus from anything.
            .with_active(!quietly)
            // Off to the side until it knows where it belongs.
            .with_position([-10_000.0, -10_000.0])
            .with_inner_size([look::WIDTH + 2.0 * look::ROOM, 372.0]),
        ..Default::default()
    };
    let result = eframe::run_native(NAME, options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, how)))));
    if let Err(why) = &result {
        platform::alert(&format!("{NAME} couldn't open its window. Updating or reinstalling the graphics driver usually fixes this.\n\n{why}"));
    }
    platform::leave()
}
