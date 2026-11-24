//! robert_lox — a tiny launcher wrapper for the OFFICIAL Roblox client.
//!
//! It does three things and nothing more:
//!   1. Locates the installed RobloxPlayerBeta.exe (auto-detect or configured path).
//!   2. Optionally applies your preferred FastFlags via the client's own
//!      ClientSettings\ClientAppSettings.json (the supported config file).
//!   3. Launches the official client, forwarding any extra arguments through
//!      (e.g. a `roblox-player:...` deep link when launched from a browser).
//!
//! Zero dependencies, std-only. No cheats, no hooks, no protocol work — it just
//! starts the real client with your settings.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

const HELP: &str = "\
robert_lox — minimal launcher wrapper for the official Roblox client

USAGE:
    robert_lox [OPTIONS] [-- <args passed through to RobloxPlayerBeta.exe>]

OPTIONS:
    --config <path>   Use a specific config file (default: robert_lox.conf next
                      to this exe, then in the current directory).
    --no-fflags       Do not write FastFlags, just launch.
    --dry-run         Show what would happen without writing files or launching.
    --wait            Wait for the Roblox client to exit before returning.
    -h, --help        Show this help.

Any arguments after `--` (or any unrecognized argument) are forwarded to the
Roblox client unchanged. This is how browser deep links work, e.g.:
    robert_lox -- roblox-player:1+launchmode:play+...

CONFIG FILE FORMAT (robert_lox.conf):
    # Optional: force a specific client path. If omitted, the newest installed
    # version under %LOCALAPPDATA%\\Roblox\\Versions is used automatically.
    roblox_path = C:\\Users\\you\\AppData\\Local\\Roblox\\Versions\\version-xxxx\\RobloxPlayerBeta.exe

    [fflags]
    DFIntTaskSchedulerTargetFps = 144
    FFlagDebugGraphicsPreferVulkan = True
";

struct Config {
    roblox_path: Option<PathBuf>,
    fflags: BTreeMap<String, String>,
}

struct Args {
    config: Option<PathBuf>,
    no_fflags: bool,
    dry_run: bool,
    wait: bool,
    forward: Vec<String>,
}

fn main() {
    match run() {
        Ok(()) => {}
        Err(e) => {
            eprintln!("robert_lox: error: {e}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;

    // Resolve and load config (if present).
    let config_path = match &args.config {
        Some(p) => Some(p.clone()),
        None => default_config_path(),
    };
    let config = match &config_path {
        Some(p) if p.exists() => load_config(p)?,
        _ => Config { roblox_path: None, fflags: BTreeMap::new() },
    };

    // Find the client.
    let exe = match &config.roblox_path {
        Some(p) => {
            if !p.exists() {
                return Err(format!("configured roblox_path does not exist: {}", p.display()));
            }
            p.clone()
        }
        None => find_latest_player()
            .ok_or_else(|| "could not find RobloxPlayerBeta.exe. Install Roblox, or set \
                            roblox_path in the config file.".to_string())?,
    };
    println!("Client:  {}", exe.display());

    let version_dir = exe
        .parent()
        .ok_or_else(|| "client path has no parent directory".to_string())?
        .to_path_buf();

    // Apply FastFlags.
    if !args.no_fflags && !config.fflags.is_empty() {
        let settings_dir = version_dir.join("ClientSettings");
        let settings_file = settings_dir.join("ClientAppSettings.json");
        let json = fflags_to_json(&config.fflags);
        if args.dry_run {
            println!("Would write {} FastFlag(s) to {}", config.fflags.len(), settings_file.display());
            println!("{json}");
        } else {
            fs::create_dir_all(&settings_dir)
                .map_err(|e| format!("creating {}: {e}", settings_dir.display()))?;
            fs::write(&settings_file, &json)
                .map_err(|e| format!("writing {}: {e}", settings_file.display()))?;
            println!("FFlags:  wrote {} flag(s) to {}", config.fflags.len(), settings_file.display());
        }
    }

    // Launch.
    if args.dry_run {
        println!("Would launch: {} {}", exe.display(), args.forward.join(" "));
        return Ok(());
    }

    let mut cmd = Command::new(&exe);
    cmd.args(&args.forward);
    cmd.current_dir(&version_dir);

    if args.wait {
        let status = cmd
            .status()
            .map_err(|e| format!("launching client: {e}"))?;
        println!("Client exited with: {status}");
    } else {
        cmd.spawn().map_err(|e| format!("launching client: {e}"))?;
        println!("Launched.");
    }
    Ok(())
}

fn parse_args() -> Result<Args, String> {
    let mut config = None;
    let mut no_fflags = false;
    let mut dry_run = false;
    let mut wait = false;
    let mut forward = Vec::new();

    let mut it = env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "--no-fflags" => no_fflags = true,
            "--dry-run" => dry_run = true,
            "--wait" => wait = true,
            "--config" => {
                let p = it.next().ok_or("--config needs a path argument")?;
                config = Some(PathBuf::from(p));
            }
            // Everything after `--` is forwarded verbatim.
            "--" => {
                forward.extend(it.by_ref());
                break;
            }
            // Unknown args are forwarded to the client (e.g. deep-link URIs).
            other => forward.push(other.to_string()),
        }
    }

    Ok(Args { config, no_fflags, dry_run, wait, forward })
}

fn default_config_path() -> Option<PathBuf> {
    // Prefer a config next to the executable; fall back to the current directory.
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("robert_lox.conf");
            if p.exists() {
                return Some(p);
            }
        }
    }
    let cwd = env::current_dir().ok()?.join("robert_lox.conf");
    Some(cwd)
}

fn load_config(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("reading config {}: {e}", path.display()))?;

    let mut roblox_path = None;
    let mut fflags = BTreeMap::new();
    let mut in_fflags = false;

    for (lineno, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            in_fflags = section == "fflags";
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("config line {}: expected `key = value`", lineno + 1))?;
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() {
            return Err(format!("config line {}: empty key", lineno + 1));
        }
        if in_fflags {
            fflags.insert(key.to_string(), value.to_string());
        } else if key.eq_ignore_ascii_case("roblox_path") {
            roblox_path = Some(PathBuf::from(value));
        } else {
            return Err(format!(
                "config line {}: unknown key `{key}` outside [fflags] section",
                lineno + 1
            ));
        }
    }

    Ok(Config { roblox_path, fflags })
}

/// Find the most recently modified RobloxPlayerBeta.exe under
/// %LOCALAPPDATA%\Roblox\Versions.
fn find_latest_player() -> Option<PathBuf> {
    let local = env::var_os("LOCALAPPDATA")?;
    let versions = PathBuf::from(local).join("Roblox").join("Versions");
    let entries = fs::read_dir(&versions).ok()?;

    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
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

/// Serialize FastFlags to the JSON object the client expects. All values are
/// written as JSON strings, matching Roblox's ClientAppSettings.json convention.
fn fflags_to_json(flags: &BTreeMap<String, String>) -> String {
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
    out.push('}');
    out.push('\n');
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
