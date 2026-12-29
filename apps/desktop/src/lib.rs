//! The SpiderCraft desktop app. The window is a library so that tests can click through it.

mod ai_view;
pub mod app;
mod appearance;
pub mod assistant;
mod bar;
pub mod changes;
mod charts;
mod crawls;
mod dashboard;
mod detail;
pub mod export;
pub mod findings;
mod fold;
pub mod i18n;
mod insights;
mod phrases;
pub mod picture;
pub mod prefs;
pub mod reader;
mod rule_editor;
pub mod segments;
pub mod settings;
mod sidebar;
pub mod sitemap;
mod table;
pub mod theme;
pub mod views;
pub mod visual;

pub use app::{App, Paths};
