#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod env;
mod envtext;
mod generate;
mod installer;
mod kit;
mod launch;
mod live;
mod modules;
mod pages;
mod prompt;
mod setup;
mod theme;
mod transfer;
mod update;
mod vault;

use eframe::egui;

fn main() -> eframe::Result {
    // `tern env …` switches env files from a terminal without opening the window.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "env") {
        std::process::exit(env::cli(&args[1..]));
    }
    let quiet = args.iter().any(|a| a == "--quiet");
    if installer::is_setup() {
        std::process::exit(installer::setup(quiet));
    }
    if args.first().is_some_and(|a| a == "uninstall") {
        std::process::exit(installer::uninstall(quiet));
    }
    update::clean_up();
    installer::refresh();
    let icon = image::load_from_memory(include_bytes!("../assets/tern-256.png"))
        .map(|img| {
            let img = img.to_rgba8();
            egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
        })
        .ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Tern")
        .with_inner_size([1240.0, 800.0])
        .with_min_inner_size([960.0, 600.0])
        .with_decorations(false)
        .with_transparent(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, persist_window: true, ..Default::default() };
    eframe::run_native("Tern", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
