pub mod app_setup;
pub mod config;
pub mod cookies;
pub mod manager;
pub mod models;
pub mod parser;
pub mod process;
pub mod pyshim;
pub mod url;

pub use config::AppPaths;
pub use manager::JobManager;
pub use models::*;

pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
