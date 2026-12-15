#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod desktop;
mod editor;
mod frame;
mod native;
mod paint;
mod resident;
mod shell;
mod shortcuts;
mod storage;
mod ui;
mod window_capture;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

fn main() {
    if let Err(error) = native::run() {
        shell::error(None, &format!("{error:#}"));
        std::process::exit(1);
    }
}
