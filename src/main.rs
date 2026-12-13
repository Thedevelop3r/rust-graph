mod app;
mod cargo_diag;
mod config;
mod export;
mod git;
mod graph;
mod ide;
mod parser;
mod theme;
mod ui;
mod watcher;

use app::RustGraphApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rust-graph — Rust Codebase Visualizer & Explorer")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 620.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "rust-graph",
        options,
        Box::new(|cc| Ok(Box::new(RustGraphApp::new(cc)))),
    )
}
