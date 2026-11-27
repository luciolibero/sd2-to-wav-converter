#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use sd2_converter::cli::{print_cli_usage, run_cli_mode};
use sd2_converter::ui::SD2GuiApp;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_cli_usage();
        return;
    }

    if args.iter().any(|a| a == "--cli") {
        let code = run_cli_mode(&args);
        std::process::exit(code);
    }

    let initial_paths: Vec<PathBuf> = args
        .into_iter()
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .collect();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SD2 to WAV Converter — Lucio Ardito Edition")
            .with_inner_size([980.0, 620.0])
            .with_min_inner_size([920.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    if let Err(err) = eframe::run_native(
        "SD2 to WAV Converter — Lucio Ardito Edition",
        native_options,
        Box::new(|cc| Ok(Box::new(SD2GuiApp::new(cc, initial_paths)))),
    ) {
        eprintln!("Failed to launch GUI: {}", err);
        std::process::exit(1);
    }
}
