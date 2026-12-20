//! Connecting AI assistants: the text for their settings, and the program as their server.

use crate::app::Paths;
use crate::i18n::tr;
use crate::prefs::{Assistant, Prefs};
use crate::theme;
use anyhow::{Context as _, Result};
use eframe::egui::{self, Ui};
use spidercraft_core::files;
use std::path::PathBuf;

/// Started with this word, the program opens no window but answers an assistant.
pub const ARGUMENT: &str = "mcp";

/// Where an assistant may save files.
pub fn folder(a: &Assistant) -> PathBuf {
    a.folder.clone().unwrap_or_else(files::documents_dir)
}

/// Answer an assistant over standard input and output until it hangs up. The settings are read
/// again for every question, so a change in the window counts at once.
pub fn serve(paths: Paths) -> Result<()> {
    let options = move || {
        let p = Prefs::read(&paths.prefs).with_context(|| {
            format!(
                "SpiderCraft's settings can't be read ({})",
                paths.prefs.display()
            )
        })?;
        let lang = p.language.resolve();
        Ok(spidercraft_mcp::Options {
            crawls: paths.crawls.clone(),
            folder: folder(&p.assistant),
            reply_bytes: p.assistant.reply_kb as usize * 1_000,
            max_addresses: p.assistant.max_addresses,
            delimiter: p.delimiter.byte(lang),
            config: p.crawl,
            lang,
        })
    };
    spidercraft_mcp::serve(options, std::io::stdin().lock(), std::io::stdout())
}

/// The program's own file, which the assistant starts.
fn program() -> String {
    std::env::current_exe().map_or("SpiderCraft.exe".into(), |p| p.display().to_string())
}

/// The form most assistants read: a JSON object with their servers by name.
pub fn settings_text() -> String {
    let program = serde_json::Value::from(program());
    format!(
        r#"{{
  "mcpServers": {{
    "spidercraft": {{
      "command": {program},
      "args": ["{ARGUMENT}"]
    }}
  }}
}}"#
    )
}

/// The command that does the same in Claude Code.
pub fn command_text() -> String {
    format!("claude mcp add spidercraft -- \"{}\" {ARGUMENT}", program())
}

/// The texts to copy.
pub fn connect(ui: &mut Ui) {
    for (title, text, copy) in [
        (
            tr("For Claude Desktop, Cursor and others with a settings file"),
            settings_text(),
            tr("Copy the settings text"),
        ),
        (
            tr("For Claude Code, as one line in a terminal"),
            command_text(),
            tr("Copy the command"),
        ),
    ] {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(theme::strong(title));
            let done = ui.make_persistent_id(copy);
            let now = ui.input(|i| i.time);
            if ui.button(copy).clicked() {
                ui.copy_text(text.clone());
                ui.data_mut(|d| d.insert_temp(done, now));
            }
            let at: Option<f64> = ui.data(|d| d.get_temp(done));
            if at.is_some_and(|at| now - at < 3.0) {
                ui.label(tr("Copied"));
                ui.request_repaint_after(std::time::Duration::from_secs(1));
            }
        });
        let p = theme::palette(ui);
        egui::Frame::new()
            .fill(p.sheet)
            .stroke(egui::Stroke::new(1.0, p.line))
            .corner_radius(5)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Shown without the user's own folder; what is copied has the whole path.
                let shown = theme::without_home(&text);
                ui.add(egui::Label::new(egui::RichText::new(shown).monospace()).wrap());
            });
    }
}
