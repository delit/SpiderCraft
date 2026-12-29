//! SpiderCraft core: crawl configuration, URL rules, robots.txt, fetching and the crawl engine.
//!
//! This crate has no user-interface code; the CLI, desktop and Android apps build on it.

pub mod browser;
pub mod config;
pub mod engine;
pub mod fetch;
pub mod files;
pub mod login;
pub mod robots;
pub mod search;
mod sitemaps;
pub mod throttle;
pub mod urls;

pub use config::CrawlConfig;
pub use engine::{CrawlHandle, CrawlInput, Crawler, Progress, RunState, StartMoved, Summary};
pub use spidercraft_rules as rules;
