//! Core launcher logic, shared by the GUI and the headless (deep-link) path.
//! Pure std, no UI dependencies.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

#[derive(Default, Clone)]
pub struct Config {
    pub roblox_path: Option<PathBuf>,
    pub fflags: BTreeMap<String, String>,
    /// Saved games: (display name, place id). Launched via the official
    /// `roblox://experiences/start?placeId=...` deep link.
    pub games: Vec<(String, String)>,
    /// Per-place play counts (place id -> times launched).
    pub stats: BTreeMap<String, u32>,
}

/// Built-in FastFlag presets: (label, text to load into the editor).
pub fn fflag_presets() -> Vec<(&'static str, &'static str)> {
    vec![
        ("— pick a preset —", ""),
        ("Unlock FPS (144)", "DFIntTaskSchedulerTargetFps = 144"),
        ("Unlock FPS (240)", "DFIntTaskSchedulerTargetFps = 240"),
        (
            "Prefer Vulkan",
            "FFlagDebugGraphicsPreferVulkan = True\r\nFFlagDebugGraphicsDisableDirect3D11 = True",
        ),
        ("Prefer Direct3D 11", "FFlagDebugGraphicsPreferD3D11 = True"),
        ("Lower quality (faster)", "DFIntDebugFRMQualityLevelOverride = 1"),
        ("Clear all flags", ""),
    ]
}

/// Where the config lives: next to the exe if present, else the current dir.
/// Always returns a usable path (even if it doesn't exist yet) for saving.
pub fn default_config_path() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("robert_lox.conf");
            if p.exists() {
                return p;
            }
        }
    }
    env::current_dir()
        .map(|d| d.join("robert_lox.conf"))
        .unwrap_or_else(|_| PathBuf::from("robert_lox.conf"))
}

pub fn load_config(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("reading config {}: {e}", path.display()))?;

    let mut cfg = Config::default();
    let mut section = String::new();

    for (lineno, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("config line {}: expected `key = value`", lineno + 1))?;
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() {
            return Err(format!("config line {}: empty key", lineno + 1));
        }
        match section.as_str() {
            "fflags" => {
                cfg.fflags.insert(key.to_string(), value.to_string());
            }
            "games" => {
                let id = parse_place_id(value).unwrap_or_else(|| value.to_string());
                cfg.games.push((key.to_string(), id));
            }
            "stats" => {
                if let Ok(n) = value.parse::<u32>() {
                    cfg.stats.insert(key.to_string(), n);
                }
            }
            "" => {
                if key.eq_ignore_ascii_case("roblox_path") {
                    cfg.roblox_path = Some(PathBuf::from(value));
                } else {
                    return Err(format!(
                        "config line {}: unknown key `{key}` outside a section",
                        lineno + 1
                    ));
                }
            }
            // Unknown sections are ignored for forward compatibility.
            _ => {}
        }
    }
    Ok(cfg)
}

pub fn save_config(path: &Path, cfg: &Config) -> Result<(), String> {
    let mut s = String::from("# robert_lox.conf — written by the launcher.\n");
    if let Some(p) = &cfg.roblox_path {
        s.push_str(&format!("roblox_path = {}\n", p.display()));
    }
    s.push_str("\n[games]\n");
    for (name, id) in &cfg.games {
        s.push_str(&format!("{name} = {id}\n"));
    }
    s.push_str("\n[stats]\n");
    for (id, n) in &cfg.stats {
        s.push_str(&format!("{id} = {n}\n"));
    }
    s.push_str("\n[fflags]\n");
    for (k, v) in &cfg.fflags {
        s.push_str(&format!("{k} = {v}\n"));
    }
    fs::write(path, s).map_err(|e| format!("writing config {}: {e}", path.display()))
}

/// Newest RobloxPlayerBeta.exe under %LOCALAPPDATA%\Roblox\Versions.
pub fn find_latest_player() -> Option<PathBuf> {
    let local = env::var_os("LOCALAPPDATA")?;
    let versions = PathBuf::from(local).join("Roblox").join("Versions");
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&versions).ok()?.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let exe = dir.join("RobloxPlayerBeta.exe");
        if !exe.is_file() {
            continue;
        }
        let modified = exe
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        match &best {
            Some((t, _)) if *t >= modified => {}
            _ => best = Some((modified, exe)),
        }
    }
    best.map(|(_, p)| p)
}

pub fn resolve_client(cfg: &Config) -> Result<PathBuf, String> {
    match &cfg.roblox_path {
        Some(p) if p.exists() => Ok(p.clone()),
        Some(p) => Err(format!("configured roblox_path does not exist: {}", p.display())),
        None => find_latest_player().ok_or_else(|| {
            "could not find RobloxPlayerBeta.exe. Install Roblox, or set a path in the config."
                .to_string()
        }),
    }
}

pub fn version_dir(exe: &Path) -> Result<PathBuf, String> {
    exe.parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "client path has no parent directory".to_string())
}

/// Write FastFlags to the client's own ClientAppSettings.json. Returns the path.
pub fn write_fflags(exe: &Path, flags: &BTreeMap<String, String>) -> Result<PathBuf, String> {
    let dir = version_dir(exe)?.join("ClientSettings");
    let file = dir.join("ClientAppSettings.json");
    fs::create_dir_all(&dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    fs::write(&file, fflags_to_json(flags)).map_err(|e| format!("writing {}: {e}", file.display()))?;
    Ok(file)
}

pub fn launch(exe: &Path, forward: &[String], wait: bool) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    cmd.args(forward);
    if let Ok(vd) = version_dir(exe) {
        cmd.current_dir(vd);
    }
    if wait {
        cmd.status().map(|_| ()).map_err(|e| format!("launching client: {e}"))
    } else {
        cmd.spawn().map(|_| ()).map_err(|e| format!("launching client: {e}"))
    }
}

pub fn fflags_to_json(flags: &BTreeMap<String, String>) -> String {
    let mut out = String::from("{\n");
    for (i, (k, v)) in flags.iter().enumerate() {
        out.push_str("  ");
        push_json_string(&mut out, k);
        out.push_str(": ");
        push_json_string(&mut out, v);
        if i + 1 < flags.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Parse the GUI's FastFlags text box (one `Name = Value` per line).
pub fn parse_fflags_text(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut m = BTreeMap::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| format!("line {}: expected `Name = Value`", i + 1))?;
        let k = k.trim();
        if k.is_empty() {
            return Err(format!("line {}: empty flag name", i + 1));
        }
        m.insert(k.to_string(), v.trim().to_string());
    }
    Ok(m)
}

/// Render FastFlags back into text-box lines (CRLF for native text boxes).
pub fn fflags_to_text(flags: &BTreeMap<String, String>) -> String {
    flags
        .iter()
        .map(|(k, v)| format!("{k} = {v}"))
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// Headless path: used for browser deep links and command-line flags.
/// Applies saved FastFlags (unless --no-fflags) and launches, forwarding args.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    let mut config_override: Option<PathBuf> = None;
    let mut no_fflags = false;
    let mut wait = false;
    let mut forward: Vec<String> = Vec::new();

    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--no-fflags" => no_fflags = true,
            "--wait" => wait = true,
            "--config" => {
                config_override = Some(PathBuf::from(
                    it.next().ok_or("--config needs a path argument")?,
                ));
            }
            "--" => {
                forward.extend(it.cloned());
                break;
            }
            other => forward.push(other.to_string()),
        }
    }

    let cfg_path = config_override.unwrap_or_else(default_config_path);
    let cfg = if cfg_path.exists() {
        load_config(&cfg_path)?
    } else {
        Config::default()
    };

    let exe = resolve_client(&cfg)?;
    if !no_fflags && !cfg.fflags.is_empty() {
        write_fflags(&exe, &cfg.fflags)?;
    }
    launch(&exe, &forward, wait)
}

/// Extract a Roblox place id from user input: a bare numeric id, a
/// `roblox.com/games/<id>/...` link, or a `...placeId=<id>...` URL.
pub fn parse_place_id(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return Some(s.to_string());
    }
    let lower = s.to_ascii_lowercase();
    for marker in ["/games/", "placeid="] {
        if let Some(pos) = lower.find(marker) {
            let id: String = s[pos + marker.len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    // Fallback: the first run of at least 3 digits.
    let mut run = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            run.push(c);
        } else {
            if run.len() >= 3 {
                return Some(run);
            }
            run.clear();
        }
    }
    (run.len() >= 3).then_some(run)
}

/// The official deep link that launches an experience by place id.
pub fn game_url(place_id: &str) -> String {
    format!("roblox://experiences/start?placeId={place_id}")
}

/// Read-only check of whether the official Roblox client is currently running.
/// Only inspects the process list (like Task Manager) — it never opens, reads,
/// or modifies the Roblox process.
pub fn roblox_running() -> bool {
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::tlhelp32::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut found = false;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case("RobloxPlayerBeta.exe") {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

/// Open a URL (e.g. a `roblox://` deep link) via its registered handler —
/// the official Roblox client, which handles authentication and joining.
pub fn launch_url(url: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(once(0)).collect()
    }

    let verb = wide("open");
    let file = wide(url);
    let result = unsafe {
        winapi::um::shellapi::ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            winapi::um::winuser::SW_SHOWNORMAL,
        )
    };
    // ShellExecute returns a value > 32 on success.
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!("could not open {url} (error {})", result as isize))
    }
}
