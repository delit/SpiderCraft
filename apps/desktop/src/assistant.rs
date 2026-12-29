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

/// How the assistant is told about SpiderCraft: a text for its settings, or a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connect {
    Settings,
    Command,
}

/// What to do to connect an assistant, step by step, with the text to copy.
pub fn connect(ui: &mut Ui, how: Connect) {
    let (text, copy, then) = match how {
        Connect::Settings => (
            settings_text(),
            tr("Copy the settings text"),
            [
                tr("Open the assistant's settings for MCP servers and paste the text there."),
                tr("Restart the assistant."),
            ],
        ),
        Connect::Command => (
            command_text(),
            tr("Copy the command"),
            [
                tr("Paste it in a terminal and press Enter."),
                tr("Start Claude Code again."),
            ],
        ),
    };
    ui.add_space(6.0);
    step(ui, 1, |ui| {
        ui.scope(|ui| {
            theme::large_buttons(ui);
            let done = ui.make_persistent_id(copy);
            let now = ui.input(|i| i.time);
            if theme::primary(ui, true, copy).clicked() {
                ui.copy_text(text.clone());
                ui.data_mut(|d| d.insert_temp(done, now));
            }
            let at: Option<f64> = ui.data(|d| d.get_temp(done));
            if at.is_some_and(|at| now - at < 3.0) {
                let good = theme::palette(ui).good;
                ui.label(egui::RichText::new(tr("Copied")).color(good));
                ui.request_repaint_after(std::time::Duration::from_secs(1));
            }
        });
    });
    for (n, text) in then.into_iter().enumerate() {
        step(ui, n + 2, |ui| {
            ui.add(egui::Label::new(text).wrap());
        });
    }
    step(ui, 4, |ui| {
        let text = tr(
            "Ask it something, for example: “Crawl example.com with SpiderCraft and tell me what to fix first.”",
        );
        ui.add(egui::Label::new(text).wrap());
    });
    ui.add_space(4.0);
    egui::CollapsingHeader::new(tr("Show the text that is copied"))
        .id_salt("connect-text")
        .show_unindented(ui, |ui| {
            let p = theme::palette(ui);
            egui::Frame::new()
                .fill(p.panel)
                .stroke(egui::Stroke::new(1.0, p.line))
                .corner_radius(8)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // Shown without the user's own folder; what is copied has the whole path.
                    let shown = theme::without_home(&text);
                    ui.add(egui::Label::new(egui::RichText::new(shown).monospace()).wrap());
                });
        });
}

/// A step with its number in a circle.
fn step(ui: &mut Ui, n: usize, add: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui);
    let high = if n == 1 { 36.0 } else { 26.0 };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, high), egui::Sense::hover());
        let font = egui::TextStyle::Name("strong".into()).resolve(ui.style());
        ui.painter().circle_filled(rect.center(), 12.0, p.tint);
        let middle = egui::Align2::CENTER_CENTER;
        ui.painter()
            .text(rect.center(), middle, n.to_string(), font, p.accent);
        ui.add_space(4.0);
        add(ui);
    });
    ui.add_space(4.0);
}
