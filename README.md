# Rivals Mods Suite (rivals-qol)

Skin Swap, No Impact, No Shake, Hitmarker and Conflicts for Marvel Rivals.

- `app/`, `engine/` - the current Electron app and the Python engine (still what ships today).
- `crates/rms-core/` - the Rust port, built piece by piece. Plain `std`, no outside crates. Every piece is checked against the JavaScript it replaces
  (`gen-golden.js` writes `tests/golden.txt` from the JS; `cargo test` must give the same answers).
- `.github/workflows/ci.yml` - runs the Rust tests (Windows and Linux) and the app tests on every push.

Ported so far (each has a golden test against the JavaScript, on real game file lists and real `mods overrides` output):
- `uasset.rs`, `camera.rs` - package reader and the camera-offset curve editing (zero / rename / inspect).
- `plan.rs` - No Shake planning: which camera files belong to which hero and ability, sweeps, change checks.
- `montage.rs` - which packages are camera animations and ability montages.
- `edit.rs` - the No Shake edit page: reading `mods overrides --values`, what a row shows, the rivals-cli calls an edit makes.
- `ni.rs` - No Impact: the Niagara system index, hero/area/category of each system, candidate lists, the extract/apply groups, reading `mods overrides`, staging names.

Regenerate the golden files after changing the JavaScript: `node gen-golden.js`, `node gen-golden-plan.js`, `node gen-golden-edit.js`, `node gen-golden-ni.js`.

The `tools/` folder (rivals-cli.exe, Oodle DLL, .usmap files) is not in the repo; keep it next to the app as before.

## Skin Swap engine in Rust (`rms-bridge`)

`pkg.rs` (reading/rewriting packages), `swap.rs` (scan, preflight, build, check), `tables.rs` (MVP scene, costume background, voice/physics, lobby portrait, recolor chains),
`json.rs`, `rx.rs` (small regex matcher, checked against Python `re`) and `bridge.rs` (the command layer) replace `engine/mrswap.py` + `engine/bridge.py`.
`cargo build --release --bin rms-bridge` makes the program that speaks the same line protocol as `bridge.py`; the Electron app starts it automatically
when `rms-bridge.exe` sits next to `bridge.py` (then Python is not needed). The Actions tab builds it: open the latest run, download the `rms-bridge-windows` artifact.

Golden tests (written from the Python engine, byte for byte): `python3 gen-golden-rx.py`, `gen-golden-swap.py`, `gen-golden-tables.py`, `gen-golden-bridge.py` (in this order).
