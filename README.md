# robert_lox

A tiny, zero-dependency launcher wrapper for the **official** Roblox client, written in Rust.

It does not reimplement, hook, or modify Roblox. It just:

1. Finds your installed `RobloxPlayerBeta.exe` (auto-detected, or set in config).
2. Optionally applies your preferred **FastFlags** via the client's own supported
   `ClientSettings\ClientAppSettings.json` file.
3. Launches the real client, forwarding any extra arguments through (so browser
   "Play" deep links still work).

No UI, no bundled runtime, std-only — the release binary is a single small `.exe`.

## Build

Requires the Rust toolchain ([rustup.rs](https://rustup.rs)).

```powershell
cargo build --release
```

The binary lands at `target\release\robert_lox.exe`.

## Use

```powershell
# Launch with settings from robert_lox.conf (next to the exe or in the current dir):
robert_lox.exe

# See what it would do without touching anything:
robert_lox.exe --dry-run

# Launch without applying FastFlags:
robert_lox.exe --no-fflags

# Forward a deep link (what a browser passes when you press Play):
robert_lox.exe -- "roblox-player:1+launchmode:play+..."

# Full help:
robert_lox.exe --help
```

### As the browser launch handler (optional)

If you register `robert_lox.exe` as the handler for the `roblox-player:` URI
protocol (via `HKEY_CLASSES_ROOT\roblox-player`), the website's **Play** button
will route through this wrapper, which applies your settings and then starts the
official client. Point the handler's command at `robert_lox.exe "%1"`.

## Config

See [`robert_lox.conf`](robert_lox.conf) for the full format. Everything is optional:

```ini
# roblox_path = C:\...\RobloxPlayerBeta.exe   # override auto-detect

[fflags]
DFIntTaskSchedulerTargetFps = 144
```

## What this is not

This is a wrapper around the official client — not a custom client, executor, or
exploit. It only writes the client's own supported settings file and starts the
official executable.
