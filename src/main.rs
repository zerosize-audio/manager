//! Zerosize Manager: lists the zerosize-audio synths, installs them and keeps them, and
//! itself, up to date.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod catalog;
mod github;
mod http;
mod install;
mod platform;
mod privileged;
mod selfupdate;
mod state;
mod style;
mod version;
mod worker;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Zerosize Manager")
            .with_app_id("zerosize-manager")
            .with_inner_size([1200.0, 860.0])
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Zerosize Manager",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
