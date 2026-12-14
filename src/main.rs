mod cad;
mod render;
mod ui;

use eframe::egui;
use ui::app::NeuroDeskApp;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("NeuroDesk CAD v0.1.0 — 3D Моделирование и Чертежи ЕСКД (Rust)")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 640.0]),
        depth_buffer: 24,
        multisampling: 4,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "NeuroDesk CAD",
        native_options,
        Box::new(|cc| Ok(Box::new(NeuroDeskApp::new(cc)))),
    )
}
