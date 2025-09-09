Retro Manager (Rust) — Code Review

Summary
- Good separation between core logic (`profile_core`) and UI (`profile_app`).
- MVP is functional: detects RetroArch instances, scans ROMs, initializes per‑game config, and patches Steam shortcuts.
- Uses safe file ops (mkdir, atomic-ish rename) and serde for config; examples help development.
- Main risks: a few correctness bugs, inconsistent strategy between `--config` vs `--appendconfig`, brittle parsing in places, and some UI/UX responsiveness and borrow/duplication issues.

Strengths
- Clear crate split: reusable core with no GUI dependencies; GUI crate depends on core.
- Reasonable filesystem conventions: per-game root `Profiles/<gid>/<profile>/...` and backups under `_backups`.
- Steam integration uses `steam_shortcuts_util` with backup on write.
- Atomic writes via tmp + rename used in several places.
- Examples cover config, scanning, and Steam patching flows.

Architecture & Data Flow
- Instance detection: `retroarch::detect_instances()` finds native and Flatpak; uses `retroarch.cfg` to resolve subdirs. Good starting point for Linux/Deck.
- ROM scanning: `roms::scan_roms` walks multiple roots and builds `RomEntry` keyed by a deterministic `GameId` (SHA1 of canonical path). Simple and stable.
- Profiles: per‑game `active.cfg` (aka per‑game config) is created from the base `retroarch.cfg` and then modified to point directories to the selected profile.
- Steam patching: shortcuts are updated to pass a per‑game config via `--config="…/active.cfg"` when launching RetroArch; detection keyed by executable/launch options containing the ROM path.

Bugs / Correctness Issues
1) profiles::set_cfg_key generates an extra quote on update
   - File: `profile_core/src/profiles.rs`
   - Snippet: `out.push_str(&format!(r#"{key} = "{}"""#, value));`
   - This writes an extra `"` at the end of the line (three quotes). The insertion case should match the append case: `r#"{key} = "{}""#`.

2) Trash timestamp format is wrong and does not match comment
   - File: `profile_core/src/profiles.rs` (`delete_profile_safe`)
   - Uses `format("%Y%m%d%H%H%S")` (hour twice). Likely intended `%Y%m%d%H%M%S`.
   - Comment says `Profiles/_trash/<ts>-<gid>-<name>`, but gid is not included in the actual path.

3) Duplicate min_depth call in states copy
   - File: `profile_core/src/profiles.rs` (`copy_existing_saves`)
   - `walkdir::WalkDir::new(from_states).min_depth(1).min_depth(1)` — second `min_depth` is a no-op and looks like a typo (probably intended `max_depth(1)` or just remove the duplicate).

4) Unused and inconsistent flags logic in Steam integration
   - Both `--appendconfig` and `--config` logic exist:
     - `ensure_appendconfig` and `has_correct_appendconfig` implement appendconfig flow.
     - `ensure_config_flag_for_rom` and `has_correct_config` implement config flow.
   - `patch_shortcuts_for_roms` currently uses the `--config` path. The appendconfig helpers are now effectively dead or inconsistent.
   - Suggestion: pick one approach and remove the other to avoid confusion. If using `--config`, remove appendconfig helpers and `write_appened_cfg` or repurpose it.

5) Unused code and naming issues
   - `profiles.rs`: `use std::default;` is unused.
   - `profiles.rs`: `write_appened_cfg` spelling (appened → appended). Also, the file it writes (`config/appended.cfg`) is not used if you standardize on `--config`.
   - `steam.rs`: `patch_shortcuts_in_memory` and `strip_flag` are unused. If you keep them, add tests and wire them; otherwise remove.

6) Regex bug in strip_flag (if you elect to keep it)
   - File: `profile_core/src/steam.rs`
   - `let pat = format!(r#"--{}(?:\s+|=)(?:"[^"]*"|\S+)"#, …);` ends with an extra `"` (trailing quote) in the pattern. As written it likely compiles but matches incorrectly. Also it’s currently unused.

7) UI duplication and potential borrow pitfalls
   - There appears to be duplicated UI blocks in `profile_app/src/main.rs` (e.g., right panel and central panel sections are repeated later in the file). This looks like an accidental copy during refactor.
   - You’ve already mitigated egui borrow issues by copying state out before mutation — good — but double-check all spots after deduplicating panels.

8) Active profile detection heuristic is brittle
   - `profiles::is_active_profile` checks if `active.cfg` text contains the selected profile’s `saves` path. This could false-positive if substrings overlap. Better to parse config lines or derive an exact path match for `savefile_directory`.

9) RetroArch config parsing is minimal
   - `retroarch::parse_cfg_value` relies on `key = "value"` exact format; it ignores comments and spacing variants. Works for common cases, but a more robust parser (or a small state machine/regex) will reduce surprises.

10) Path handling and quoting
   - Mixed use of raw `format!("--config=\"{}\"")` and contains checks. Works, but prefer centralizing flag construction and normalization. Also consider Windows path quoting if multi‑platform is planned.

11) Cargo hygiene
   - `profile_app` depends on `gilrs` but doesn’t use it.
   - Some modules import unused items (e.g., `std::default`). Recommend enabling `#![deny(unused)]` incrementally or running `cargo clippy`.

Robustness / Edge Cases
- Steam closed requirement: Patching creates `*.vdf.bak`, but if Steam is open, writes may be overwritten or ignored. Consider detecting a running Steam process and prompting the user to close it.
- Canonicalization: `roms::scan_roms` falls back when `canonicalize` fails — good. On case-insensitive filesystems (Windows), substring matching against launch options may require normalization; currently Linux-only is assumed.
- Extensions list: `common_rom_exts` includes very broad types (`bin`, `iso`) — scanning will pick up non-ROM files. Consider per-core filters or integrating RA `.lpl` playlists as an optional source of truth.
- Flatpak/native detection: `detect_ra_shortcut_kind` checks for `org.libretro.retroarch` or `retroarch` in exe/options. This can false-match unrelated commands; tolerable for MVP but worth tightening (e.g., tokenized match, or path basenames).
- Atomic writes: Good use of tmp+rename, but consider `fsync` where corruption risk matters (backups and config files) and error handling when moving across filesystems (tmp on same fs).

UX / App Behavior
- Long operations (ROM scan, Steam patch) run on the UI thread. Consider moving to background tasks with progress indication to keep the UI responsive.
- Persisting selection and filters between runs would be a nice touch once config format stabilizes.
- The “ACTIVE” label disappearing after emulator exit (from TODO) suggests that some state is volatile or relies on ephemeral files. If using `--config`, that file should remain stable; if using `--appendconfig`, RA might overwrite state. Clarify the strategy (see below) and then re-check this behavior.

Consistency: --config vs --appendconfig
- Today you:
  - Create a per‑game config at `Profiles/<gid>/active.cfg` (via `ensure_game_cfg` + modifications), and
  - Patch Steam shortcuts with `--config="…/active.cfg"`.
- You also create `config/appended.cfg` in each profile and have `ensure_appendconfig` helpers, but these are not used by the active flow.
- Recommendation:
  - Choose one strategy and remove the other for clarity.
  - If you keep `--config`:
    - Remove `write_appened_cfg` and `ensure_appendconfig`/`has_correct_appendconfig`.
    - Keep only `ensure_config_flag_for_rom` and `has_correct_config`.
  - If you switch to `--appendconfig` instead:
    - Keep a base `retroarch.cfg` template per instance and append `config/appended.cfg` from the selected profile.
    - Update patching to insert `--appendconfig` consistently and adjust default/activation flows.

Testing Suggestions
- Unit-test small, critical helpers:
  - `set_cfg_key` for idempotency and correct quoting.
  - `strip_any_appendconfig` across a matrix of quoting/spacing variants.
  - `detect_ra_shortcut_kind` and `shortcut_targets_instance` with realistic exe/options.
  - `shortcut_refers_to_rom` with exact path and overlapping substrings.
- Add a dry-run mode (already have `examples/patch_dry.rs`) exposed in core for the app to preview changes.

Maintainability / Cleanup
- Remove dead code after choosing config strategy.
- Deduplicate UI panels in `profile_app/src/main.rs` and factor side panels into small helper methods to reduce borrow complexity.
- Suffix or rename `active.cfg` to something like `game.cfg` to avoid confusion with the old appendconfig idea, or rename helpers (`game_cfg_path`) consistently and update comments.
- Use a small wrapper for atomic write (tmp+write+rename) to DRY up call sites.
- Consider a central `types.rs` for shared types (`GameId`, `RaKind`, etc.).

Security / Safety
- All filesystem actions are within user directories (good). Keep backups for destructive operations (trash for delete; `*.bak` for Steam VDF) — already done.
- Sanitize profile names (done) — consider adding more forbidden characters on Windows if you expand platform support.

Actionable Fix List (short)
- Fix extra quote in `set_cfg_key`.
- Fix timestamp format and include gid in trash path (or update comment).
- Remove duplicate `min_depth` and consider `max_depth(1)` to avoid deep copies.
- Decide and standardize on `--config` vs `--appendconfig`; delete unused code accordingly and rename `active.cfg`/helpers to match.
- Clean unused imports/deps (`gilrs`, `std::default`, dead helpers).
- Deduplicate blocks in `profile_app/src/main.rs`.
- Make `is_active_profile` parse the per‑game config rather than substring matching.
- Optional: add background tasks for long operations in the GUI.

Questions
1) Which strategy do you prefer long-term for RA: `--config` (full per‑game config) or `--appendconfig` (append profile fragment)? I recommend `--config` for clarity and isolation.
2) Do you plan to support Windows/Mac? If yes, I can outline Steam and RA path detection for those.
3) Should “Default” import both saves and states only from the top-level dir, or also discover subfolders? Currently it copies only depth‑1 files.
4) Do you want filtering by platform/system (e.g., NES, SNES) instead of a broad extension list? This would reduce false positives from `bin/iso`.
5) For the “ACTIVE label disappears” issue: is RA possibly overwriting the per‑game config on exit? If you share any observations, I can propose a mitigation.

Nice-to-haves (later)
- Integrate RA playlists `.lpl` for more accurate game lists and titles.
- Add “duplicate profile” and “export/import profile” flows to the GUI (you already have core support).
- Add an option to patch only selected games.
- Log file with recent actions and failures.

