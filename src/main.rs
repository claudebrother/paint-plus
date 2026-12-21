// В релизной сборке не показываем чёрное окно консоли.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod doc;
mod i18n;
mod logo;
mod render;
mod settings;
#[cfg(test)]
mod testkit;
mod ui;
mod view;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = egui::IconData { rgba: logo::icon_rgba(64), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Paint+")
            .with_icon(icon)
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([900.0, 500.0])
            // Для картинок, брошенных из Проводника.
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Paint+", options, Box::new(|cc| Ok(Box::new(app::PaintPlus::new(cc)))))
}
