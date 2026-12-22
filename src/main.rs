// Rustamic (Dynamic Rust)
// Copyright (C) 2026 AndrewNg (AndrewQng) <https://github.com/AndrewQng/DynamicRust>
// SPDX-License-Identifier: GPL-3.0-only

#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(not(target_os = "windows"))]
compile_error!("Rustamic (Dynamic Rust) only supports Windows 10/11.");

mod audio;
mod backdrop;
mod config;
mod display;
mod i18n;
mod ime;
mod lyrics;
mod media;
mod notifications;
mod perf;
mod renderer;
mod shortcuts;
mod system;
mod tray;
mod ui;
mod win_app;

fn main() {
    win_app::run();
}
