# robert_lox

A tiny, lightweight launcher with its own **native UI** for the **official** Roblox
client, written in Rust.

It does not reimplement, hook, or modify Roblox. It's a companion **around** the
official client, with three tabs:

- **Play** — your saved games as an icon grid, each tile showing its official
  Roblox thumbnail (add by place id or a `roblox.com/games/…` link).
  Double-click a tile to launch it via the official
  `roblox://experiences/start?placeId=…` deep link. Tracks play counts and sorts your
  most-played to the top. *Paste link* grabs a place id straight from your clipboard.
- **Search** — type a game name and search Roblox's **public** game API; results show
  live player counts. **Play** a result directly, or **Add to my games**.
- **Tweaks** — a FastFlags editor with one-click **presets** (Unlock FPS, prefer
  Vulkan/D3D11, lower quality…). Applied via the client's own supported
  `ClientSettings\ClientAppSettings.json`, gated by the *Apply FastFlags* toggle.

Plus **hub behavior**: pressing Play minimizes the launcher, and it restores itself
when you close the game.

### How it stays legal

Everything routes through official, public, read-only paths:

- **Launching** opens Roblox's own published deep-link URL; Windows hands it to the
  official client, which does all login and joining. robert_lox never touches your
  account or cookies and never joins a game itself.
- **Search** calls Roblox's public, unauthenticated web API (the same data the
  website shows everyone) — read-only, no login, no scraping.
- **Hub behavior** only moves *its own* window and does a read-only process-list check
  to notice when Roblox closes — it never opens, reads, or modifies the Roblox process.

Native Windows controls only — **no web/Electron runtime**, and HTTPS goes through the
OS (WinHTTP), so there's no bundled TLS. The release binary is a single `.exe` of
roughly **0.5 MB**.

## How it runs

- **Double-click the exe** → opens the three-tab window described above.
- **Launched with arguments** (a browser `roblox-player:` deep link, or CLI flags)
  → runs headless, applies your saved flags, and launches — no window flash.

Everything you change in the window is saved to `robert_lox.conf`, so your games,
play counts, and flags also apply to headless/deep-link launches.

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
