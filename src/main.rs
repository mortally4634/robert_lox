//! robert_lox — a tiny, lightweight launcher for the OFFICIAL Roblox client.
//!
//! Double-click the exe  -> opens the native UI (edit FastFlags, press Play).
//! Launched with args     -> headless: applies saved flags and launches,
//!                           forwarding the args (this is how browser "Play"
//!                           deep links work).
//!
//! It only ever drives the official Roblox engine. No custom client, no hooks.

// Don't attach a console window for the GUI; deep-link launches won't flash one.
#![windows_subsystem = "windows"]

mod core;
mod net;
mod ui;

use std::env;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() {
        // No arguments: show the launcher window.
        ui::run();
    } else {
        // Arguments present (deep link / CLI): run headless.
        if let Err(e) = core::run_cli(&args) {
            // No console under the windows subsystem; surface errors in a dialog.
            native_windows_gui::message(&native_windows_gui::MessageParams {
                title: "robert_lox",
                content: &e,
                buttons: native_windows_gui::MessageButtons::Ok,
                icons: native_windows_gui::MessageIcons::Error,
            });
            std::process::exit(1);
        }
    }
}
