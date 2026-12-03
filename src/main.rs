//! Minimal application entry point for Brightness Control.

mod app;
mod backend;
mod domain;
mod state;
mod ui;

use std::sync::Arc;

use app::BrightnessApp;
use backend::BrightnessBackend;
use backend::ddc::DdcBackend;
use backend::mock::MockBackend;

fn main() -> eframe::Result {
    let use_mock = std::env::args().any(|arg| arg == "--mock");
    let backend: Box<dyn BrightnessBackend> = if use_mock {
        Box::new(MockBackend::new())
    } else {
        Box::new(DdcBackend::new())
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Brightness Control")
        .with_inner_size([520.0, 224.0])
        .with_min_inner_size([440.0, 190.0])
        .with_resizable(true);

    if let Some(icon) = ui::icon::load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Brightness Control",
        options,
        Box::new(move |cc| Ok(Box::new(BrightnessApp::new(backend, &cc.egui_ctx)))),
    )
}
