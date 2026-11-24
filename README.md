# robert_lox

A tiny, lightweight launcher with its own **native UI** for the **official** Roblox
client, written in Rust.

It does not reimplement, hook, or modify Roblox. It just:

1. Finds your installed `RobloxPlayerBeta.exe` (auto-detected, or set in config).
2. Keeps a **list of your games** and launches the one you pick via the official
   `roblox://experiences/start?placeId=…` deep link — the client does the login and
   joining itself.
3. Lets you edit your preferred **FastFlags** in the window and applies them via the
   client's own supported `ClientSettings\ClientAppSettings.json` file.
4. Can also be handed a deep link on the command line (so browser "Play" works).

### Playing games — how it stays legal

The game list is just **bookmarks you add yourself** (a place id, or a pasted
`roblox.com/games/…` link). Pressing **Play** opens Roblox's own published deep-link
URL, which Windows routes to the official Roblox client. robert_lox never touches
your account, cookies, or the Roblox API, never scrapes anything, and never joins a
game itself — the official client handles authentication and the actual join. It's a
convenience shortcut, nothing more.

Native Windows controls only — **no web/Electron runtime**. The release binary is a
single `.exe` of roughly **0.4 MB**.

## How it runs

- **Double-click the exe** → opens the launcher window: shows the detected client,
  your **games list** (add by place id or `roblox.com/games/…` link; select one and
  press **Play**, or double-click it), a FastFlags editor (`Name = Value`, one per
  line), and an *Apply FastFlags* toggle. With no game selected, **Play** just opens
  the Roblox app.
- **Hub behavior:** when you press Play, the launcher **minimizes itself** and gets
  out of the way; when you close the game it **restores automatically**. It does this
  by moving only *its own* window and by a read-only check of the process list to
  notice when Roblox exits — it never opens, reads, or modifies the Roblox process.
- **Launched with arguments** (a browser `roblox-player:` deep link, or CLI flags)
  → runs headless, applies your saved flags, and launches — no window flash.

Edits made in the window are saved to `robert_lox.conf`, so they also apply to
headless/deep-link launches.

## Build

Requires the Rust toolchain ([rustup.rs](https://rustup.rs)).

```powershell
cargo build --release
```

The binary lands at `target\release\robert_lox.exe`.

**No Visual Studio / MSVC linker?** The default `x86_64-pc-windows-msvc` target
needs MSVC's `link.exe`. If you don't have it, use the self-contained GNU
toolchain instead (no extra tools required):

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu
```

The binary then lands at `target\x86_64-pc-windows-gnu\release\robert_lox.exe`.

## Use

```powershell
# Open the launcher window:
robert_lox.exe

# Headless: apply saved flags and launch, without applying FastFlags:
robert_lox.exe --no-fflags

# Headless: forward a deep link (what a browser passes when you press Play):
robert_lox.exe -- "roblox-player:1+launchmode:play+..."
```

Headless flags: `--no-fflags`, `--wait` (wait for the client to exit),
`--config <path>`. Any other argument, or anything after `--`, is forwarded to the
Roblox client unchanged.

### As the browser launch handler (optional)

If you register `robert_lox.exe` as the handler for the `roblox-player:` URI
protocol (via `HKEY_CLASSES_ROOT\roblox-player`), the website's **Play** button
will route through this wrapper, which applies your settings and then starts the
official client. Point the handler's command at `robert_lox.exe "%1"`.

## Config

See [`robert_lox.conf`](robert_lox.conf) for the full format. Everything is optional:

```ini
# roblox_path = C:\...\RobloxPlayerBeta.exe   # override auto-detect

[games]
Adopt Me = 920587237

[fflags]
DFIntTaskSchedulerTargetFps = 144
```

The window writes this file for you when you add games or press Play.

## What this is not

This is a wrapper around the official client — not a custom client, executor, or
exploit. It only writes the client's own supported settings file and starts the
official executable.
