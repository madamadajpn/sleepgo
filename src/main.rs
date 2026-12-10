#![recursion_limit = "256"]

mod aichat;
mod app;
mod autoimport;
mod cli;
mod commands;
mod dap;
mod database;
mod debugger;
mod diagram;
mod diff;
mod docker;
mod editor;
mod fonts;
mod framing;
mod git;
mod gosetup;
mod gotools;
mod highlight;
mod httpclient;
mod icon_assets;
mod icons;
mod intentions;
mod kube;
mod langs;
mod localhistory;
mod lsp;
mod macmenu;
mod markdown;
mod merge;
mod profiler;
mod project;
mod projectwidget;
mod recent;
mod runconfig;
mod runner;
mod search;
mod settings;
mod settings_ui;
mod templates;
mod termglyphs;
mod terminal;
mod textpos;
mod theme;
mod tools;
mod toolwindow;
mod watcher;
mod welcome;
mod workspace;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // `sleepgo [--line N] [path…]`, `sleepgo diff a b`, `sleepgo format …` (see cli.rs).
    // The launcher script passes the terminal's folder in SLEEPGO_CWD.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::var_os("SLEEPGO_CWD").map(PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
    let request = match cli::parse(&args, &cwd) {
        Ok(cli::Parsed::Open(request)) => request,
        Ok(cli::Parsed::Exit(code)) => std::process::exit(code),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    // Like GoLand: when SleepGo is already running, it opens the request.
    if cli::send_to_running(&request) {
        return Ok(());
    }

    tools::augment_path();
    cli::refresh_installed();
    recent::migrate_old_config();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/sleepgo-256.png")).expect("bundled icon");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 880.0])
            .with_min_inner_size([800.0, 500.0])
            .with_title("SleepGo")
            // The toolbar draws into the title bar, as in GoLand's New UI.
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("SleepGo", options, Box::new(move |cc| Ok(Box::new(app::SleepGoApp::new(cc, request)))))
}
