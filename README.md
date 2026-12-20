# tgc-turbo-patch

Cross-platform performance patch for **Tortuga Game Club** (Windows, macOS, Linux) written in pure Rust.

## What it fixes (without touching any game `.swf` files)

1. **Broken HTTPS caching in `main.js`:**
   Tortuga Game Club intercepts all `https://` requests with `protocol.interceptStreamProtocol('https', ...)` and forwards them via plain `https.get(...)`, bypassing Chromium's disk cache completely.
   `tgc-turbo-patch` adds a dedicated SSD cache (`SwfFastCache` in `userData`) for `cdn-sp.tortugasocial.com` static assets (`.swf`, `.jpg`, `.png`, `.mp3`, `.xml`, `.json`), while keeping `resourceVersionStandalone.json`, `crossdomain.xml`, and authentication requests live.
2. **HTTP Keep-Alive (`maxSockets: 16`) & quiet logging:**
   Eliminates repeated TCP+TLS handshakes on every asset load and removes per-request `system.log` spam.
3. **Hardware Flash output (`wmode: "direct"`):**
   Switches `wmode:"transparent"` → `wmode:"direct"` in `dist/main-es*.js` bundles so Adobe Pepper Flash renders directly via GPU instead of copying alpha buffers through CPU.
4. **Chromium GPU switches + `mms.cfg` (+ Windows DirectX GPU preference):**
   Enables GPU rasterization, zero-copy, accelerated 2D canvas, ignores GPU blocklist, disables background timer throttling, sets `--max-old-space-size=4096`, and optionally forces `device-scale-factor=1` (disable with `--keep-dpi`).

## Usage

Close **Tortuga Game Club**, then run:

```bash
tgc-turbo-patch
```

An unmodified backup is always saved to `app.asar.bak`.

### Options

| Flag | Description |
|---|---|
| `--asar <PATH>` | Custom path to `app.asar` |
| `--keep-dpi` | Do not force `device-scale-factor=1` |
| `--keep-wmode` | Keep `wmode:"transparent"` instead of `wmode:"direct"` |
| `--restore` | Restore original `app.asar` from `app.asar.bak` and revert tweaks |
| `--clear-cache` | Delete the `SwfFastCache` directory |

## Build from source

```bash
cargo build --release
```

## License

MIT
