# Rivals Mods Suite - Tauri build (work in progress)

A light version of the app: a small Rust exe (WebView2, no Chromium bundled, no Node, no Python) that shows the **same interface files** as the Electron app.
The Electron app keeps working untouched until this one can do everything; then it switches in one release.

```
Rivals Mods Suite.exe     the Rust program (hub page built in)
ui/                       the interface as loose files (patch = replace files here)
engine/                   rms-bridge.exe (Skin Swap engine, Rust) + hero_id.txt + skin_parents.json
tools/                    rivals-cli.exe, oo2core_9_win64.dll, .usmap   (same folder as the Electron setup)
```

How it fits together
* `ui/` is built from `app/` by `node tauri/prepare-ui.js` (shell, shared, features/*/renderer + a generated `tauri-shim.js` made from `app/preload.js`, so the Electron and Tauri interfaces cannot drift apart).
* The pages call `window.api.something()` exactly as before. The shim sends the channel name + JSON arguments to the **hub** (the one page built into the exe); the hub calls the Rust core (`rms_core::ipc`), and core events come back the same way.
* The core is `crates/rms-core` (std-only Rust, tested against the original JS/Python with golden tests). Settings use the same `%APPDATA%\Rivals Mods Suite` folder as Electron, so settings and caches carry over.

Ported so far: settings, environment detection (rivals-cli, game folder, mappings), page list/tab, window controls, folder/file dialogs, rivals-cli runner + game extraction (library), Skin Swap engine (library), No Impact / No Shake planning (library).
Not wired to the pages yet (they answer "not ported yet: <channel>"): the swap/no-impact/no-shake/hitmarker/conflicts handlers. They are ported channel by channel; each one is tested against the Electron handler.

Build: GitHub Actions job "Tauri app (Windows)" (artifact `rivals-mods-suite-tauri`). Local: `node tauri/prepare-ui.js app tauri/dist/ui && cd tauri && cargo build --release`.
Tests: `node tauri/test-shim.js app` (every `window.api` function reaches the same channel with the same arguments as the Electron preload).
