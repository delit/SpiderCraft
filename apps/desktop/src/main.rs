// No console window behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use spidercraft_desktop::{App, Paths, app, assistant, prefs::Prefs, theme};
use std::path::PathBuf;

fn paths() -> anyhow::Result<Paths> {
    Ok(Paths {
        crawls: spidercraft_core::files::crawls_dir()?,
        prefs: Prefs::default_file()?,
    })
}

fn main() -> eframe::Result {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == assistant::ARGUMENT)
    {
        if let Err(e) = paths().and_then(assistant::serve) {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    // A crawl to open can be given, for example by dropping its file on the program.
    let crawl = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| app::is_crawl(p));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SpiderCraft")
            // On Linux, the name of the desktop file, so that the desktop shows its icon.
            .with_app_id("spidercraft")
            .with_icon(theme::icon())
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([860.0, 520.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "SpiderCraft",
        options,
        Box::new(|cc| {
            let mut app = App::new(&cc.egui_ctx, paths()?)?;
            if let Some(path) = crawl {
                app.open_crawl(path);
            }
            Ok(Box::new(app))
        }),
    )
}
