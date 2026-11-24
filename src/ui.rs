//! Minimal native-Windows GUI for the launcher. No web runtime — real Win32
//! controls via native-windows-gui.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use native_windows_derive as nwd;
use native_windows_gui as nwg;
use nwd::NwgUi;
use nwg::NativeUi;

use crate::core::{self, Config};

#[derive(Default, NwgUi)]
pub struct App {
    /// Saved games mirrored from the list box: (display name, place id).
    games: RefCell<Vec<(String, String)>>,

    /// True while a background thread is watching for the game to close.
    monitor_active: Arc<AtomicBool>,

    #[nwg_control(size: (500, 560), position: (400, 180), title: "robert_lox", flags: "WINDOW|VISIBLE")]
    #[nwg_events( OnWindowClose: [nwg::stop_thread_dispatch()] )]
    window: nwg::Window,

    // Lets the background game-watcher thread wake the GUI thread to restore us.
    #[nwg_control]
    #[nwg_events( OnNotice: [App::on_game_closed] )]
    return_notice: nwg::Notice,

    #[nwg_layout(parent: window, spacing: 3, margin: [10, 10, 10, 10])]
    grid: nwg::GridLayout,

    #[nwg_control(text: "Locating client…")]
    #[nwg_layout_item(layout: grid, row: 0, col: 0, col_span: 5)]
    client_label: nwg::Label,

    #[nwg_control(text: "Games — select one and press Play (or double-click):")]
    #[nwg_layout_item(layout: grid, row: 1, col: 0, col_span: 5)]
    games_label: nwg::Label,

    #[nwg_control]
    #[nwg_layout_item(layout: grid, row: 2, col: 0, col_span: 5, row_span: 3)]
    #[nwg_events( OnListBoxDoubleClick: [App::on_play] )]
    games_list: nwg::ListBox<String>,

    #[nwg_control(text: "Add a game:  name  +  place id or a roblox.com/games/… link")]
    #[nwg_layout_item(layout: grid, row: 5, col: 0, col_span: 5)]
    add_hint: nwg::Label,

    #[nwg_control(flags: "VISIBLE|TAB_STOP", text: "")]
    #[nwg_layout_item(layout: grid, row: 6, col: 0, col_span: 2)]
    name_input: nwg::TextInput,

    #[nwg_control(flags: "VISIBLE|TAB_STOP", text: "")]
    #[nwg_layout_item(layout: grid, row: 6, col: 2, col_span: 1)]
    id_input: nwg::TextInput,

    #[nwg_control(text: "Add")]
    #[nwg_layout_item(layout: grid, row: 6, col: 3, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_add] )]
    add_btn: nwg::Button,

    #[nwg_control(text: "Remove")]
    #[nwg_layout_item(layout: grid, row: 6, col: 4, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_remove] )]
    remove_btn: nwg::Button,

    #[nwg_control(text: "FastFlags  (one  Name = Value  per line):")]
    #[nwg_layout_item(layout: grid, row: 7, col: 0, col_span: 5)]
    fflags_label: nwg::Label,

    #[nwg_control(flags: "VISIBLE|VSCROLL|AUTOVSCROLL|TAB_STOP")]
    #[nwg_layout_item(layout: grid, row: 8, col: 0, col_span: 5, row_span: 3)]
    fflags_box: nwg::TextBox,

    #[nwg_control(text: "Apply FastFlags")]
    #[nwg_layout_item(layout: grid, row: 11, col: 0, col_span: 3)]
    apply_check: nwg::CheckBox,

    #[nwg_control(text: "\u{25B6}  Play")]
    #[nwg_layout_item(layout: grid, row: 11, col: 3, col_span: 2)]
    #[nwg_events( OnButtonClick: [App::on_play] )]
    play_btn: nwg::Button,

    #[nwg_control(text: "")]
    #[nwg_layout_item(layout: grid, row: 12, col: 0, col_span: 5)]
    status_label: nwg::Label,
}

impl App {
    /// Fill the window from the config on disk.
    fn populate(&self) {
        self.apply_check.set_check_state(nwg::CheckBoxState::Checked);

        let cfg_path = core::default_config_path();
        let cfg = if cfg_path.exists() {
            match core::load_config(&cfg_path) {
                Ok(c) => c,
                Err(e) => {
                    self.status_label.set_text(&format!("Config error: {e}"));
                    Config::default()
                }
            }
        } else {
            Config::default()
        };

        // Client line: show the short version-folder name; a full path is too
        // long to render in a single-line label.
        let client_text = match core::resolve_client(&cfg) {
            Ok(p) => {
                let short = p
                    .parent()
                    .and_then(|d| d.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string());
                format!("Client:  {short}  (found)")
            }
            Err(_) => "Client:  not found (install Roblox)".to_string(),
        };
        self.client_label.set_text(&client_text);

        // Games.
        *self.games.borrow_mut() = cfg.games.clone();
        self.refresh_games_list();

        // FastFlags editor.
        let text = if cfg.fflags.is_empty() {
            "# One flag per line, e.g.\r\n# DFIntTaskSchedulerTargetFps = 144".to_string()
        } else {
            core::fflags_to_text(&cfg.fflags)
        };
        self.fflags_box.set_text(&text);
    }

    fn refresh_games_list(&self) {
        let labels: Vec<String> = self
            .games
            .borrow()
            .iter()
            .map(|(name, id)| format!("{name}   (id {id})"))
            .collect();
        self.games_list.set_collection(labels);
    }

    /// Build the config to persist from the current window state.
    fn current_config(&self) -> Config {
        let cfg_path = core::default_config_path();
        let roblox_path = if cfg_path.exists() {
            core::load_config(&cfg_path).ok().and_then(|c| c.roblox_path)
        } else {
            None
        };
        let fflags = core::parse_fflags_text(&self.fflags_box.text()).unwrap_or_default();
        Config {
            roblox_path,
            fflags,
            games: self.games.borrow().clone(),
        }
    }

    fn save(&self) {
        let _ = core::save_config(&core::default_config_path(), &self.current_config());
    }

    fn resolve_exe(&self) -> Result<std::path::PathBuf, String> {
        let cfg_path = core::default_config_path();
        let roblox_path = if cfg_path.exists() {
            core::load_config(&cfg_path).ok().and_then(|c| c.roblox_path)
        } else {
            None
        };
        core::resolve_client(&Config {
            roblox_path,
            ..Default::default()
        })
    }

    fn on_add(&self) {
        let raw_id = self.id_input.text();
        let id = match core::parse_place_id(&raw_id) {
            Some(i) => i,
            None => {
                nwg::modal_error_message(
                    &self.window,
                    "Add game",
                    "Enter a numeric place id, or a roblox.com/games/… link.",
                );
                return;
            }
        };
        let name = self.name_input.text().trim().to_string();
        let name = if name.is_empty() { format!("Place {id}") } else { name };

        self.games.borrow_mut().push((name, id));
        self.refresh_games_list();
        self.name_input.set_text("");
        self.id_input.set_text("");
        self.save();
        self.status_label.set_text("Game added.");
    }

    fn on_remove(&self) {
        match self.games_list.selection() {
            Some(ix) => {
                if ix < self.games.borrow().len() {
                    self.games.borrow_mut().remove(ix);
                    self.refresh_games_list();
                    self.save();
                    self.status_label.set_text("Game removed.");
                }
            }
            None => self.status_label.set_text("Select a game to remove."),
        }
    }

    fn on_play(&self) {
        // Validate FastFlags text up front so we can report errors clearly.
        let flags = match core::parse_fflags_text(&self.fflags_box.text()) {
            Ok(m) => m,
            Err(e) => {
                nwg::modal_error_message(&self.window, "FastFlags error", &e);
                return;
            }
        };
        self.save();

        // Apply FastFlags to the detected client version (best effort).
        if self.apply_check.check_state() == nwg::CheckBoxState::Checked && !flags.is_empty() {
            if let Ok(exe) = self.resolve_exe() {
                if let Err(e) = core::write_fflags(&exe, &flags) {
                    nwg::modal_error_message(&self.window, "Writing FastFlags failed", &e);
                    return;
                }
            }
        }

        let launched = match self.games_list.selection() {
            // A game is selected -> launch it via the official deep link.
            Some(ix) => {
                let (name, id) = {
                    let g = self.games.borrow();
                    (g[ix].0.clone(), g[ix].1.clone())
                };
                match core::launch_url(&core::game_url(&id)) {
                    Ok(()) => {
                        self.status_label.set_text(&format!("Launching “{name}”…"));
                        true
                    }
                    Err(e) => {
                        nwg::modal_error_message(&self.window, "Launch failed", &e);
                        false
                    }
                }
            }
            // Nothing selected -> just open the Roblox app.
            None => match self.resolve_exe() {
                Ok(exe) => match core::launch(&exe, &[], false) {
                    Ok(()) => {
                        self.status_label.set_text("Launched Roblox.");
                        true
                    }
                    Err(e) => {
                        nwg::modal_error_message(&self.window, "Launch failed", &e);
                        false
                    }
                },
                Err(e) => {
                    nwg::modal_error_message(&self.window, "Launch failed", &e);
                    false
                }
            },
        };

        // Step aside while the game runs, then come back when it closes.
        if launched {
            self.show_window(winapi::um::winuser::SW_MINIMIZE);
            self.start_game_monitor();
        }
    }

    /// Minimize/restore our own window (only ever our window).
    fn show_window(&self, cmd: i32) {
        if let Some(hwnd) = self.window.handle.hwnd() {
            unsafe {
                winapi::um::winuser::ShowWindow(hwnd, cmd);
            }
        }
    }

    /// Spawn a background thread that waits for the Roblox client to appear and
    /// then exit, and signals the GUI to restore our window. Only one runs.
    fn start_game_monitor(&self) {
        if self.monitor_active.swap(true, Ordering::SeqCst) {
            return; // already watching
        }
        let sender = self.return_notice.sender();
        let active = self.monitor_active.clone();
        std::thread::spawn(move || {
            // Wait up to ~25s for the client to start.
            let mut appeared = false;
            for _ in 0..50 {
                if core::roblox_running() {
                    appeared = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            // Then wait until it's gone (two consecutive misses to ride out the
            // brief gap while Roblox swaps to a newer version).
            if appeared {
                let mut misses = 0;
                loop {
                    std::thread::sleep(Duration::from_millis(1000));
                    if core::roblox_running() {
                        misses = 0;
                    } else {
                        misses += 1;
                        if misses >= 2 {
                            break;
                        }
                    }
                }
            }
            active.store(false, Ordering::SeqCst);
            sender.notice();
        });
    }

    fn on_game_closed(&self) {
        self.show_window(winapi::um::winuser::SW_RESTORE);
        self.status_label.set_text("Welcome back.");
    }
}

pub fn run() {
    nwg::init().expect("Failed to init native Windows GUI");
    let _ = nwg::Font::set_global_family("Segoe UI");
    let app = App::build_ui(Default::default()).expect("Failed to build UI");
    app.populate();
    nwg::dispatch_thread_events();
}
