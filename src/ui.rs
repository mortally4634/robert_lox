//! Native-Windows GUI: a lightweight companion for the official Roblox client.
//! Three tabs — Play (your games), Search (Roblox's public game search), and
//! Tweaks (FastFlags + presets). No web runtime; real Win32 controls.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use native_windows_derive as nwd;
use native_windows_gui as nwg;
use nwd::NwgUi;
use nwg::NativeUi;

use crate::core::{self, Config};
use crate::net;

type SearchSlot = Arc<Mutex<Option<Result<Vec<net::GameInfo>, String>>>>;

#[derive(Default, NwgUi)]
pub struct App {
    games: RefCell<Vec<(String, String)>>,
    stats: RefCell<BTreeMap<String, u32>>,
    results: RefCell<Vec<net::GameInfo>>,
    monitor_active: Arc<AtomicBool>,
    search_slot: SearchSlot,
    icons: RefCell<HashMap<String, Vec<u8>>>,
    image_list: RefCell<Option<nwg::ImageList>>,
    icon_slot: Arc<Mutex<Option<Vec<(String, Vec<u8>)>>>>,
    icon_loading: Arc<AtomicBool>,
    icon_tried: RefCell<HashSet<String>>,

    #[nwg_control(size: (560, 640), position: (380, 140), title: "robert_lox", flags: "WINDOW|VISIBLE")]
    #[nwg_events( OnWindowClose: [nwg::stop_thread_dispatch()] )]
    window: nwg::Window,

    #[nwg_layout(parent: window, spacing: 1, max_row: Some(1), max_column: Some(1))]
    root_layout: nwg::GridLayout,

    #[nwg_control(parent: window)]
    #[nwg_layout_item(layout: root_layout, row: 0, col: 0)]
    tabs: nwg::TabsContainer,

    #[nwg_control(parent: tabs, text: "Play")]
    tab_play: nwg::Tab,
    #[nwg_control(parent: tabs, text: "Search")]
    tab_search: nwg::Tab,
    #[nwg_control(parent: tabs, text: "Tweaks")]
    tab_tweaks: nwg::Tab,

    // Background-thread signals.
    #[nwg_control]
    #[nwg_events( OnNotice: [App::on_game_closed] )]
    return_notice: nwg::Notice,
    #[nwg_control]
    #[nwg_events( OnNotice: [App::on_search_done] )]
    search_notice: nwg::Notice,
    #[nwg_control]
    #[nwg_events( OnNotice: [App::on_icons_loaded] )]
    icons_notice: nwg::Notice,

    // ---- Play tab ----
    #[nwg_layout(parent: tab_play, spacing: 3, margin: [8, 8, 8, 8])]
    play_layout: nwg::GridLayout,

    #[nwg_control(parent: tab_play, text: "Locating client…")]
    #[nwg_layout_item(layout: play_layout, row: 0, col: 0, col_span: 5)]
    client_label: nwg::Label,

    #[nwg_control(parent: tab_play, text: "Your games — double-click a tile to play:")]
    #[nwg_layout_item(layout: play_layout, row: 1, col: 0, col_span: 5)]
    games_label: nwg::Label,

    #[nwg_control(parent: tab_play, list_style: nwg::ListViewStyle::Icon, flags: "VISIBLE|TAB_STOP")]
    #[nwg_layout_item(layout: play_layout, row: 2, col: 0, col_span: 5, row_span: 4)]
    #[nwg_events( OnListViewItemActivated: [App::on_play] )]
    games_view: nwg::ListView,

    #[nwg_control(parent: tab_play, flags: "VISIBLE|TAB_STOP", text: "")]
    #[nwg_layout_item(layout: play_layout, row: 6, col: 0, col_span: 2)]
    name_input: nwg::TextInput,

    #[nwg_control(parent: tab_play, flags: "VISIBLE|TAB_STOP", text: "")]
    #[nwg_layout_item(layout: play_layout, row: 6, col: 2, col_span: 1)]
    id_input: nwg::TextInput,

    #[nwg_control(parent: tab_play, text: "Paste link")]
    #[nwg_layout_item(layout: play_layout, row: 6, col: 3, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_paste] )]
    paste_btn: nwg::Button,

    #[nwg_control(parent: tab_play, text: "Add")]
    #[nwg_layout_item(layout: play_layout, row: 6, col: 4, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_add] )]
    add_btn: nwg::Button,

    #[nwg_control(parent: tab_play, text: "Remove")]
    #[nwg_layout_item(layout: play_layout, row: 7, col: 0, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_remove] )]
    remove_btn: nwg::Button,

    #[nwg_control(parent: tab_play, text: "Apply FastFlags")]
    #[nwg_layout_item(layout: play_layout, row: 7, col: 1, col_span: 2)]
    apply_check: nwg::CheckBox,

    #[nwg_control(parent: tab_play, text: "\u{25B6}  Play")]
    #[nwg_layout_item(layout: play_layout, row: 7, col: 3, col_span: 2)]
    #[nwg_events( OnButtonClick: [App::on_play] )]
    play_btn: nwg::Button,

    #[nwg_control(parent: tab_play, text: "")]
    #[nwg_layout_item(layout: play_layout, row: 8, col: 0, col_span: 5)]
    status_label: nwg::Label,

    // ---- Search tab ----
    #[nwg_layout(parent: tab_search, spacing: 3, margin: [8, 8, 8, 8])]
    search_layout: nwg::GridLayout,

    #[nwg_control(parent: tab_search, text: "Search Roblox games by name (public data — no login):")]
    #[nwg_layout_item(layout: search_layout, row: 0, col: 0, col_span: 5)]
    search_hint: nwg::Label,

    #[nwg_control(parent: tab_search, flags: "VISIBLE|TAB_STOP", text: "")]
    #[nwg_layout_item(layout: search_layout, row: 1, col: 0, col_span: 4)]
    search_input: nwg::TextInput,

    #[nwg_control(parent: tab_search, text: "Search")]
    #[nwg_layout_item(layout: search_layout, row: 1, col: 4, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_search] )]
    search_btn: nwg::Button,

    #[nwg_control(parent: tab_search)]
    #[nwg_layout_item(layout: search_layout, row: 2, col: 0, col_span: 5, row_span: 5)]
    #[nwg_events( OnListBoxDoubleClick: [App::on_play_result] )]
    results_list: nwg::ListBox<String>,

    #[nwg_control(parent: tab_search, text: "Add to my games")]
    #[nwg_layout_item(layout: search_layout, row: 7, col: 0, col_span: 2)]
    #[nwg_events( OnButtonClick: [App::on_add_result] )]
    addresult_btn: nwg::Button,

    #[nwg_control(parent: tab_search, text: "\u{25B6}  Play")]
    #[nwg_layout_item(layout: search_layout, row: 7, col: 3, col_span: 2)]
    #[nwg_events( OnButtonClick: [App::on_play_result] )]
    playresult_btn: nwg::Button,

    #[nwg_control(parent: tab_search, text: "")]
    #[nwg_layout_item(layout: search_layout, row: 8, col: 0, col_span: 5)]
    search_status: nwg::Label,

    // ---- Tweaks tab ----
    #[nwg_layout(parent: tab_tweaks, spacing: 3, margin: [8, 8, 8, 8])]
    tweaks_layout: nwg::GridLayout,

    #[nwg_control(parent: tab_tweaks, text: "Preset:")]
    #[nwg_layout_item(layout: tweaks_layout, row: 0, col: 0, col_span: 1)]
    preset_label: nwg::Label,

    #[nwg_control(parent: tab_tweaks)]
    #[nwg_layout_item(layout: tweaks_layout, row: 0, col: 1, col_span: 3)]
    preset_combo: nwg::ComboBox<String>,

    #[nwg_control(parent: tab_tweaks, text: "Use preset")]
    #[nwg_layout_item(layout: tweaks_layout, row: 0, col: 4, col_span: 1)]
    #[nwg_events( OnButtonClick: [App::on_preset_use] )]
    preset_use_btn: nwg::Button,

    #[nwg_control(parent: tab_tweaks, text: "FastFlags  (one  Name = Value  per line):")]
    #[nwg_layout_item(layout: tweaks_layout, row: 1, col: 0, col_span: 5)]
    fflags_label: nwg::Label,

    #[nwg_control(parent: tab_tweaks, flags: "VISIBLE|VSCROLL|AUTOVSCROLL|TAB_STOP")]
    #[nwg_layout_item(layout: tweaks_layout, row: 2, col: 0, col_span: 5, row_span: 6)]
    fflags_box: nwg::TextBox,

    #[nwg_control(parent: tab_tweaks, text: "Written only when “Apply FastFlags” (Play tab) is ticked.")]
    #[nwg_layout_item(layout: tweaks_layout, row: 8, col: 0, col_span: 5)]
    tweaks_note: nwg::Label,
}

impl App {
    fn populate(&self) {
        self.apply_check.set_check_state(nwg::CheckBoxState::Checked);

        let labels: Vec<String> = core::fflag_presets()
            .iter()
            .map(|(name, _)| name.to_string())
            .collect();
        self.preset_combo.set_collection(labels);
        self.preset_combo.set_selection(Some(0));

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

        *self.stats.borrow_mut() = cfg.stats.clone();
        *self.games.borrow_mut() = cfg.games.clone();
        self.refresh_games_list();

        let text = if cfg.fflags.is_empty() {
            "# One flag per line, e.g.\r\n# DFIntTaskSchedulerTargetFps = 144".to_string()
        } else {
            core::fflags_to_text(&cfg.fflags)
        };
        self.fflags_box.set_text(&text);
    }

    fn game_label(&self, name: &str, id: &str) -> String {
        let plays = self.stats.borrow().get(id).copied().unwrap_or(0);
        if plays > 0 {
            format!("{name}   (id {id} • {plays} plays)")
        } else {
            format!("{name}   (id {id})")
        }
    }

    fn refresh_games_list(&self) {
        {
            let stats = self.stats.borrow();
            self.games.borrow_mut().sort_by(|a, b| {
                let pa = stats.get(&a.1).copied().unwrap_or(0);
                let pb = stats.get(&b.1).copied().unwrap_or(0);
                pb.cmp(&pa).then_with(|| a.0.cmp(&b.0))
            });
        }

        let mut il = nwg::ImageList::default();
        let _ = nwg::ImageList::builder().size((96, 96)).build(&mut il);
        let mut img_for: HashMap<String, i32> = HashMap::new();
        {
            let icons = self.icons.borrow();
            for (_, id) in self.games.borrow().iter() {
                if img_for.contains_key(id) {
                    continue;
                }
                if let Some(bmp) = icons.get(id).and_then(|b| decode_bitmap(b)) {
                    img_for.insert(id.clone(), il.add_bitmap(&bmp));
                }
            }
        }
        self.games_view
            .set_image_list(Some(&il), nwg::ListViewImageListType::Normal);
        *self.image_list.borrow_mut() = Some(il);

        self.games_view.clear();
        for (i, (name, id)) in self.games.borrow().iter().enumerate() {
            self.games_view.insert_item(nwg::InsertListViewItem {
                index: Some(i as i32),
                column_index: 0,
                text: Some(self.game_label(name, id)),
                image: img_for.get(id).copied(),
            });
        }
        self.maybe_load_icons();
    }

    /// Fetch thumbnails for games we don't have yet, in the background. Each id
    /// is tried once so a missing/failed icon never retries in a loop.
    fn maybe_load_icons(&self) {
        let missing: Vec<String> = {
            let icons = self.icons.borrow();
            let mut tried = self.icon_tried.borrow_mut();
            self.games
                .borrow()
                .iter()
                .map(|(_, id)| id.clone())
                .filter(|id| !icons.contains_key(id) && tried.insert(id.clone()))
                .collect()
        };
        if missing.is_empty() || self.icon_loading.swap(true, Ordering::SeqCst) {
            return;
        }
        let slot = self.icon_slot.clone();
        let sender = self.icons_notice.sender();
        std::thread::spawn(move || {
            let out: Vec<(String, Vec<u8>)> = missing
                .into_iter()
                .filter_map(|id| net::fetch_icon_png(&id).ok().map(|b| (id, b)))
                .collect();
            if let Ok(mut g) = slot.lock() {
                *g = Some(out);
            }
            sender.notice();
        });
    }

    fn on_icons_loaded(&self) {
        if let Some(list) = self.icon_slot.lock().ok().and_then(|mut g| g.take()) {
            let mut icons = self.icons.borrow_mut();
            for (id, bytes) in list {
                icons.insert(id, bytes);
            }
        }
        self.icon_loading.store(false, Ordering::SeqCst);
        self.refresh_games_list();
    }

    fn current_config(&self) -> Config {
        let cfg_path = core::default_config_path();
        let roblox_path = if cfg_path.exists() {
            core::load_config(&cfg_path).ok().and_then(|c| c.roblox_path)
        } else {
            None
        };
        Config {
            roblox_path,
            fflags: core::parse_fflags_text(&self.fflags_box.text()).unwrap_or_default(),
            games: self.games.borrow().clone(),
            stats: self.stats.borrow().clone(),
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

    fn apply_selected_fflags(&self) -> bool {
        if self.apply_check.check_state() != nwg::CheckBoxState::Checked {
            return true;
        }
        match core::parse_fflags_text(&self.fflags_box.text()) {
            Ok(flags) => {
                if !flags.is_empty() {
                    if let Ok(exe) = self.resolve_exe() {
                        if let Err(e) = core::write_fflags(&exe, &flags) {
                            nwg::modal_error_message(&self.window, "Writing FastFlags failed", &e);
                            return false;
                        }
                    }
                }
                true
            }
            Err(e) => {
                nwg::modal_error_message(&self.window, "FastFlags error", &e);
                false
            }
        }
    }

    fn bump_stat(&self, id: &str) {
        *self.stats.borrow_mut().entry(id.to_string()).or_insert(0) += 1;
        self.refresh_games_list();
        self.save();
    }

    fn play_place(&self, name: &str, place_id: &str) {
        if !self.apply_selected_fflags() {
            return;
        }
        self.bump_stat(place_id);
        match core::launch_url(&core::game_url(place_id)) {
            Ok(()) => {
                self.status_label.set_text(&format!("Launching “{name}”…"));
                self.show_window(winapi::um::winuser::SW_MINIMIZE);
                self.start_game_monitor();
            }
            Err(e) => {
                nwg::modal_error_message(&self.window, "Launch failed", &e);
            }
        }
    }

    // ----- Play tab events -----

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
        match self.games_view.selected_item() {
            Some(ix) if ix < self.games.borrow().len() => {
                self.games.borrow_mut().remove(ix);
                self.refresh_games_list();
                self.save();
                self.status_label.set_text("Game removed.");
            }
            _ => self.status_label.set_text("Select a game to remove."),
        }
    }

    fn on_paste(&self) {
        match nwg::Clipboard::data_text(&self.window) {
            Some(text) => match core::parse_place_id(&text) {
                Some(id) => {
                    self.id_input.set_text(&id);
                    self.status_label.set_text("Pasted place id from clipboard.");
                }
                None => self.status_label.set_text("Clipboard has no Roblox link or id."),
            },
            None => self.status_label.set_text("Clipboard is empty."),
        }
    }

    fn on_play(&self) {
        match self.games_view.selected_item() {
            Some(ix) => {
                let (name, id) = {
                    let g = self.games.borrow();
                    (g[ix].0.clone(), g[ix].1.clone())
                };
                self.play_place(&name, &id);
            }
            None => {
                if !self.apply_selected_fflags() {
                    return;
                }
                match self.resolve_exe() {
                    Ok(exe) => match core::launch(&exe, &[], false) {
                        Ok(()) => {
                            self.status_label.set_text("Launched Roblox.");
                            self.show_window(winapi::um::winuser::SW_MINIMIZE);
                            self.start_game_monitor();
                        }
                        Err(e) => {
                            nwg::modal_error_message(&self.window, "Launch failed", &e);
                        }
                    },
                    Err(e) => {
                        nwg::modal_error_message(&self.window, "Launch failed", &e);
                    }
                }
            }
        }
    }

    // ----- Search tab events -----

    fn on_search(&self) {
        let query = self.search_input.text();
        if query.trim().is_empty() {
            self.search_status.set_text("Type a game name to search.");
            return;
        }
        self.search_status.set_text("Searching…");
        let slot = self.search_slot.clone();
        let sender = self.search_notice.sender();
        std::thread::spawn(move || {
            let r = net::search_games(&query);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(r);
            }
            sender.notice();
        });
    }

    fn on_search_done(&self) {
        let taken = self.search_slot.lock().ok().and_then(|mut g| g.take());
        match taken {
            Some(Ok(list)) => {
                let msg = if list.is_empty() {
                    "No results.".to_string()
                } else {
                    format!("{} results.", list.len())
                };
                self.search_status.set_text(&msg);
                let labels: Vec<String> = list
                    .iter()
                    .map(|g| {
                        format!(
                            "{}   —   {} playing   (id {})",
                            g.name,
                            fmt_num(g.playing),
                            g.place_id
                        )
                    })
                    .collect();
                self.results_list.set_collection(labels);
                *self.results.borrow_mut() = list;
            }
            Some(Err(e)) => self.search_status.set_text(&format!("Search failed: {e}")),
            None => {}
        }
    }

    fn selected_result(&self) -> Option<(String, String)> {
        let ix = self.results_list.selection()?;
        let r = self.results.borrow();
        r.get(ix).map(|g| (g.name.clone(), g.place_id.clone()))
    }

    fn on_play_result(&self) {
        match self.selected_result() {
            Some((name, id)) => self.play_place(&name, &id),
            None => self.search_status.set_text("Select a result to play."),
        }
    }

    fn on_add_result(&self) {
        match self.selected_result() {
            Some((name, id)) => {
                let exists = self.games.borrow().iter().any(|(_, gid)| gid == &id);
                if exists {
                    self.search_status.set_text("Already in your games.");
                } else {
                    self.games.borrow_mut().push((name, id));
                    self.refresh_games_list();
                    self.save();
                    self.search_status.set_text("Added to your games (Play tab).");
                }
            }
            None => self.search_status.set_text("Select a result to add."),
        }
    }

    // ----- Tweaks tab events -----

    fn on_preset_use(&self) {
        if let Some(ix) = self.preset_combo.selection() {
            let presets = core::fflag_presets();
            if let Some((name, value)) = presets.get(ix) {
                if name.starts_with('—') {
                    return;
                }
                self.fflags_box.set_text(value);
                self.status_label.set_text(&format!("Loaded preset: {name}"));
            }
        }
    }

    // ----- Window / hub helpers -----

    fn show_window(&self, cmd: i32) {
        if let Some(hwnd) = self.window.handle.hwnd() {
            unsafe {
                winapi::um::winuser::ShowWindow(hwnd, cmd);
            }
        }
    }

    fn start_game_monitor(&self) {
        if self.monitor_active.swap(true, Ordering::SeqCst) {
            return;
        }
        let sender = self.return_notice.sender();
        let active = self.monitor_active.clone();
        std::thread::spawn(move || {
            let mut appeared = false;
            for _ in 0..50 {
                if core::roblox_running() {
                    appeared = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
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

fn decode_bitmap(bytes: &[u8]) -> Option<nwg::Bitmap> {
    let mut bmp = nwg::Bitmap::default();
    nwg::Bitmap::builder()
        .source_bin(Some(bytes))
        .build(&mut bmp)
        .ok()?;
    Some(bmp)
}

fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::new();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*b as char);
    }
    out
}

pub fn run() {
    nwg::init().expect("Failed to init native Windows GUI");
    let _ = nwg::Font::set_global_family("Segoe UI");
    let app = App::build_ui(Default::default()).expect("Failed to build UI");
    app.populate();
    nwg::dispatch_thread_events();
}
