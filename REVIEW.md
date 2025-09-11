# Code Review: retro-manager

## Project Overview

- Workspace
  - `profile_core`: Core library for RetroArch instance detection, ROM scanning, profile management, and Steam shortcut integration.
  - `profile_app`: Egui/eframe desktop UI to browse ROMs, manage profiles, and patch Steam shortcuts.
- Primary flow
  - Detect RetroArch instances (native/Flatpak) from user HOME.
  - Load app config, expand ROM roots, scan ROMs by extensions.
  - Map ROMs to Steam shortcuts, ensure per‑ROM default profile and active config for those with shortcuts.
  - Patch Steam shortcuts to reference the per‑ROM config (`--config=...`).
- Key deps: `anyhow`, `serde`/`serde_json`, `walkdir`, `sha1`, `regex`, `tempfile`, `tar`, `flate2`, `steam_shortcuts_util`, `shellexpand`, `chrono`, `eframe`/`egui`.

## Strengths

- Clear separation of UI (`profile_app`) and logic (`profile_core`).
- Good error propagation with `anyhow`; few panics overall.
- Safe file writes: create parent, write to tmp, rename; backups for VDFs.
- Helpful unit tests for key helpers (config parsing, cfg key updates, flag stripping).
- UI code works with borrow checker (cloning at boundaries) and keeps state localized.

## Key Risks and Bugs

1) Regex bug in `steam::strip_flag`
- Code builds a pattern like `--flag(?:\s+|=)(?:"[^"]*|\S+)` (missing closing quote inside the quoted branch).
- Effect: unquoted values may fail to match; current tests include stray quotes that mask the issue.
- Fix: `let pat = format!(r#"--{}(?:\s+|=)(?:"[^"]*"|\S+)"#, regex::escape(flag));`.
- Consider preserving original spacing/quoting rather than `split_whitespace().join(" ")` reflow.

2) Incorrect `shellexpand` usage in `profiles::is_active_profile`
- Code: `shellexpand::full(val).to_owned().unwrap_or_default();` — `full` returns `Result<Cow<str>>`.
- Fix: `let val = shellexpand::full(val).map(|c| c.into_owned()).unwrap_or_else(|_| val.to_string());`.

3) Noisy `println!`s in library
- Functions like `active_cfg_path`, `has_active_cfg`, `is_active_profile`, `ensure_game_cfg` print to stdout.
- Prefer `log`/`tracing` with levels or gate behind a feature flag to keep libraries quiet for consumers and UI.

4) Naming confusion: `game_cfg_path` vs `active_cfg_path`
- `game_cfg_path` simply returns `active_cfg_path` — can mislead. Either rename for clarity or split if semantics diverge later.

5) Fragile ROM matching in Steam shortcuts
- Uses substring match of full path in `exe + launch_options`.
- Risks false positives (e.g., `/roms/game` within `/roms/game2`). Consider stricter parsing: quoted-token extraction or boundary‑aware regex.

6) Silent error swallowing
- `update_game_cfg_for_profile` uses `read_to_string(...).unwrap_or_default()`, ignoring read errors.
- Prefer bubbling errors to avoid silently writing over corrupted/missing configs.

7) `list_profiles` filtering is loose/redundant
- Checks `is_dir()` and excludes names including `"active.cfg"` (redundant since it’s a file). Also excludes `"Profiles"` which shouldn’t be inside `Profiles/<gid>`.
- Tighten and document reserved dirs (e.g., `_trash`, `_backups`).

8) API ergonomics in `scan_roms_and_init_profiles`
- Signature takes `instances: &Vec<_>` and `selected_idx: &usize`. Prefer `&[_]` and plain `usize`.
- This orchestration function spans ROM scan, Steam map, and profile init; consider placing in an "orchestrator" module instead of `roms.rs` to keep modules cohesive.

9) Platform assumptions
- Steam discovery and case sensitivity assume Linux. If portability matters, add OS‑specific paths and handling (Windows/macOS), and case considerations.

## File‑by‑File Notes

- `profile_core/src/steam.rs`
  - `map_roms_to_shortcuts`: Gates by instance kind (good). Uses substring matching; consider robust path tokenization. `entries` can be immutable.
  - `strip_flag`: Fix regex as above; add tests for unquoted/quoted values and odd spacing. Consider a small parser over regex to preserve formatting.
  - `ensure_config_flag_for_rom`: Idempotent (strips both `--config` and legacy `--appendconfig`); Flatpak insertion after app id is sensible. Add tests for multiple spaces, unexpected ordering.
  - `save_shortcuts_with_backup`: Good backup and atomic-ish write. Optionally date‑stamp backups to avoid overwrites.
  - `patch_shortcuts_in_memory`: Duplicates logic from `patch_shortcuts_for_roms`; consider de‑duplication.

- `profile_core/src/profiles.rs`
  - `ensure_game_cfg`: Copies base `retroarch.cfg` to per‑game `active.cfg`, then updates directories to the Default profile — clear bootstrap path. Document per‑game config model.
  - `set_cfg_key`: Simple and effective for flat cfg files; handles insertion and replacement. Be mindful of commented lines not being handled intentionally.
  - `is_active_profile`: Fix `shellexpand` usage and remove `println!`. Add tests for tilde/env expansion and mismatched paths.
  - `copy_existing_saves`: Shallow copy of matching stem; OK. Note case sensitivity on Linux; if Windows support is needed, consider platform‑specific case handling.
  - `delete_profile_safe`: Moves to a `_trash` area; good safety pattern. Names elsewhere are sanitized via `safe_profile_name`.
  - `export_profile`/`backup_profile`/`import_profile`: Straightforward tar.gz. Consider validating expected internal structure and handling symlinks explicitly.

- `profile_core/src/retroarch.rs`
  - `detect_instances`: Avoid `expect("HOME not set")` in library; return empty or error. Config parsing utilities have tests (nice!).

- `profile_core/src/roms.rs`
  - `common_rom_exts`: Consider static/lazy set if called often; current allocation is acceptable for occasional calls.
  - `scan_roms`: Deduplicates by canonical path string; solid. Sorting comparator recomputes lowercase multiple times — prefer `sort_by_key(|r| r.label.to_lowercase())`.
  - `scan_roms_and_init_profiles`: Nicely consolidates scan + initialization for Steam‑recognized ROMs. Prefer `&[_]` parameters and relocate to an orchestrator module for cohesion.

- `profile_core/src/config.rs`
  - `expanded_rom_roots`: Uses `shellexpand::full` with tilde fallback; good.
  - `load/save_app_config`: Pretty JSON and tmp+rename. Version field exists; consider documenting migration approach if schema evolves.

- `profile_app/src/main.rs`
  - App state and init flows are clear. Uses orchestration in core for scanning (good).
  - Default filter `show_only_shortcuts = true` can hide all ROMs on first run; consider defaulting to false or persisting preference.
  - When switching instance, consider clearing selection and refreshing ROMs/integration for consistency (cfg is reloaded; ROMs could be as well).
  - Error feedback via `status_line` is simple and effective; optional enhancements: transient toasts/snackbars.

## Performance Considerations

- ROM scanning can be heavy on large directories:
  - Add ignore patterns and max depth options where useful.
  - Consider `sort_by_key` to avoid repeated lowercase allocations during sort.
  - If needed, parallelize with `rayon` (measure first).
- Steam patching only writes when changed (good). Re‑serialization cost is acceptable.
- UI scales fine for typical ROM counts.

## Testing and Tooling

- Add/expand tests:
  - `steam::strip_flag`: quoted/unquoted, with equals or space, odd spacing, multiple flags, no-op when absent.
  - `steam::ensure_config_flag_for_rom`: Native and Flatpak cases, idempotency, multiple spaces.
  - `profiles::is_active_profile`: tilde/env expansion; mismatch cases.
  - `roms::scan_roms`: sorting determinism and extension filtering.
- Adopt logging (`log`/`tracing`) over `println!`; let binaries set log level.
- Consider a dry‑run function for patching (already have in examples) to facilitate CLI checks.

## Prioritized Recommendations

1. Fix `strip_flag` regex and adjust unit tests; preserve option formatting when possible.
2. Fix `shellexpand` usage and remove noisy prints in library code.
3. Tighten `list_profiles` filtering; document reserved dirs.
4. Clarify `game_cfg_path` vs `active_cfg_path` naming/semantics.
5. Improve Steam ROM matching to reduce substring false positives.
6. Polish `scan_roms` sorting (`sort_by_key`) and consider making extensions static.
7. Replace `expect("HOME not set")` with graceful handling in `retroarch`.
8. Optionally move orchestration (`scan_roms_and_init_profiles`) to a dedicated module.

