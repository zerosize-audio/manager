//! Zerosize Audio: lists the zerosize-audio synths, installs them and keeps them, and
//! itself, up to date.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod catalog;
mod changelog;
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
            .with_title("Zerosize Audio")
            .with_app_id("zerosize-manager")
            .with_inner_size([1200.0, 860.0])
            .with_min_inner_size([1040.0, 640.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/icon-256.png"))
                    .expect("the icon is a valid PNG"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "Zerosize Audio",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
