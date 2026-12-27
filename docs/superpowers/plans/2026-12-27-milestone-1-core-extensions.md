# MC Launcher 里程碑 1（核心游玩扩展）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add instance-centric Mod/Shader/ResourcePack management (local + Modrinth + optional CurseForge), `.mrpack` & CurseForge `.zip` modpack import/export, window/quick-play/GPU launch options with Win32 title renaming, and automatic smart crash log analysis to MC Launcher.

**Architecture:** Extend the existing Tauri v2 Rust backend with three focused modules (`content/`, `modpack/`, `crash/`) plus tri-state launch options and best-effort SHA-512 batch downloads in `download/pool.rs`, reusing existing `install_version`, `DownloadPool`, and DPAPI `SecretStore`. On the React 19 frontend, keep the 6-item sidebar intact and add an in-page `InstanceContentPanel` workbench, modpack import/export dialogs in `InstancesPage`, global launch & CurseForge API key settings in `SettingsPage`, and an automatic crash diagnosis card in `ConsoleDrawer`.

**Tech Stack:** Rust (`tauri` 2, `reqwest`, `zip`, `sha1`, `sha2`, `regex`, `tokio`, `tokio-util`, `windows-sys`, `wiremock`, `tempfile`), TypeScript, React 19, Tailwind CSS v4, Vitest + React Testing Library.

**Spec:** [2026-12-27-milestone-1-core-extensions-design.md](file:///d:/Desktop/MC-Launcher/docs/superpowers/specs/2026-12-27-milestone-1-core-extensions-design.md)

## Global Constraints

- Backward compatibility: every new field on `AppConfig` and `InstanceOverride` MUST carry `#[serde(default)]` so existing `%APPDATA%\mc-launcher\config.json` loads with zero migration errors.
- Zero heavy new dependencies: reuse existing Cargo and npm dependencies; only add `"Win32_UI_WindowsAndMessaging"` to `windows-sys` in `src-tauri/Cargo.toml`.
- IPC serialization: every Rust struct/enum crossing Tauri IPC MUST use `#[serde(rename_all = "camelCase")]` (and `rename_all_fields = "camelCase"` on tagged enums).
- Secret hygiene: CurseForge API key MUST be stored encrypted in `SecretStore` (Windows DPAPI), never plaintext in `config.json`, and never returned in plaintext to the frontend.
- Path safety: every `version_id` passes `validate_version_id`; every content filename is single-segment; every modpack extract/download path is strictly verified inside `game_dir` (no `..`, root, or drive prefix).
- Windows build note: run `cargo test --offline --manifest-path src-tauri/Cargo.toml` and `cargo build --offline --manifest-path src-tauri/Cargo.toml` with `BypassSandbox: true` for MSVC `link.exe`, and `git -c safe.directory=D:/Desktop/MC-Launcher` for commits.

## Review Focus

- **Zip Slip via `modrinth.index.json` `files[].path` or ZIP `overrides/` entries** (e.g., `../evil.dll`, `C:\evil.jar`, `/etc/x`): MUST be rejected with `LauncherError::InvalidInput` before writing outside `game_dir` (pinned in Task 6).
- **Pre-existing `config.json` missing `launch` fields**: MUST load cleanly into defaults without triggering backup/parse error (pinned in Task 1).
- **Server address edge cases & per-instance clearing**: whitespace-padded `host:port`, IPv6 `[::1]:25565`, port-less host, and `Some("")` in `LaunchOptionsOverride` clearing a global server MUST produce exact 1.20+ (`--quickPlayMultiplayer`) vs `<1.20` (`--server`/`--port`) or omit flags when cleared (pinned in Tasks 1 & 2).
- **Stale `crash-reports/` files & CurseForge `downloadUrl == null`**: crash reports older than `started_at - 2s` MUST be ignored; CurseForge files with `downloadUrl == null` MUST populate `manualFiles` without failing import (pinned in Tasks 3 & 6).
- **Re-installing an already-installed Modrinth mod or required dependency under a different filename**: required dependencies matching an already-installed `project_id`/`modId` MUST be skipped (no duplicate JAR); explicit target mod install MUST remove the superseded JAR only after the new file passes SHA-512 verification (pinned in Task 5).

---

### Task 1: Config Models, Tri-State Launch Override & Encrypted CurseForge API Key

**Files:**
- Modify: `src-tauri/Cargo.toml` (add `"Win32_UI_WindowsAndMessaging"` to `windows-sys`)
- Modify: `src-tauri/src/config/models.rs`
- Modify: `src-tauri/src/config/secrets.rs`
- Modify: `src-tauri/src/commands/config.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces:
  - `config::models::LaunchOptions` (`window_width`, `window_height`, `fullscreen`, `server_address`, `custom_window_title`, `prefer_dedicated_gpu`, `custom_env`)
  - `config::models::LaunchOptionsOverride` (`window_width`, `window_height`, `fullscreen: Option<bool>`, `server_address: Option<String>`, `custom_window_title: Option<String>`, `prefer_dedicated_gpu: Option<bool>`, `custom_env: HashMap<String, String>`)
  - `config::models::merge_launch_options(global: &LaunchOptions, ov: Option<&LaunchOptionsOverride>) -> LaunchOptions`
  - `config::secrets::AccountSecret::CurseforgeApiKey(String)` & `pub const CURSEFORGE_API_KEY_ENTRY: &str = "__curseforge_api_key__";`
  - IPC commands: `set_curseforge_api_key(api_key: String) -> Result<bool, LauncherError>`, `has_curseforge_api_key() -> Result<bool, LauncherError>`

- [ ] **Step 1: Write failing tests in `src-tauri/src/config/models.rs` and `src-tauri/src/config/secrets.rs`**

Add unit tests asserting:
1. `legacy_config_json_without_launch_field_loads_with_defaults`: JSON containing existing `AppConfig` fields minus `launch` (and an `instanceOverrides` entry minus `launch`) deserializes cleanly with `launch == LaunchOptions::default()`.
2. `merge_launch_options_handles_tristate_clear_and_env_override`:
   - `fullscreen: None` inherits global `true`; `Some(false)` overrides to `false`.
   - `server_address: Some("")` clears global `Some("play.example.com")` to `None`.
   - `custom_env` merges global `{"A": "1", "B": "2"}` with override `{"B": "9", "C": "3"}` -> `{"A": "1", "B": "9", "C": "3"}`.
3. `curseforge_api_key_is_encrypted_at_rest_in_secret_store`: storing `AccountSecret::CurseforgeApiKey("$2a$10$secret-cf-key")` leaves no plaintext on disk and round-trips via `SecretStore::load`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml config::`
Expected: FAIL (missing `LaunchOptions`, `LaunchOptionsOverride`, `CurseforgeApiKey`).

- [ ] **Step 3: Implement models, secrets, Cargo feature, and IPC commands**

- Add `"Win32_UI_WindowsAndMessaging"` to `windows-sys` features in `src-tauri/Cargo.toml`.
- Define `LaunchOptions`, `LaunchOptionsOverride`, and `merge_launch_options` in `src-tauri/src/config/models.rs`; add `#[serde(default)] pub launch: LaunchOptions` on `AppConfig` and `#[serde(default)] pub launch: Option<LaunchOptionsOverride>` on `InstanceOverride`.
- Add `CurseforgeApiKey(String)` and `CURSEFORGE_API_KEY_ENTRY` in `src-tauri/src/config/secrets.rs`.
- Add `set_curseforge_api_key` (trimmed empty string removes entry and returns `false`; non-empty persists encrypted and returns `true`) and `has_curseforge_api_key` in `src-tauri/src/commands/config.rs`, and register both in `src-tauri/src/lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml config::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src-tauri/Cargo.toml src-tauri/src/config/ src-tauri/src/commands/config.rs src-tauri/src/lib.rs
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add launch options config models and DPAPI CurseForge API key storage"
```

---

### Task 2: Launch Arguments, GPU Env, Quoted JVM Args, Win32 Window Title & Tail Log Ring Buffer

**Files:**
- Modify: `src-tauri/src/minecraft/launch.rs`
- Modify: `src-tauri/src/commands/launch.rs`

**Interfaces:**
- Consumes: `config::models::{LaunchOptions, merge_launch_options}`
- Produces:
  - `minecraft::launch::split_jvm_args(raw: &str) -> Vec<String>`
  - `minecraft::launch::is_mc_at_least(mc_version: &str, major: u32, minor: u32) -> bool`
  - `minecraft::launch::LaunchBuildInput` (extended with `launch_options: LaunchOptions`)
  - `minecraft::launch::LaunchSpec` (extended with `env: HashMap<String, String>`, `custom_window_title: Option<String>`)
  - `minecraft::launch::SpawnContext` (`version_id`, `account_name`, `required_java_major`, `max_memory_mb`) passed to `ProcessManager::spawn_game`, capturing last 300 stdout/stderr lines in an in-memory ring buffer and passing `(GameExitEvent, Vec<String>, SystemTime, PathBuf)` or crash hook to exit callback.

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/minecraft/launch.rs`**

Add unit tests asserting:
1. `split_jvm_args_preserves_quoted_spaces`: `-XX:+UseG1GC -Dfoo="bar baz" -Dpath='C:\My Dir'` -> `["-XX:+UseG1GC", "-Dfoo=bar baz", "-Dpath=C:\\My Dir"]`.
2. `build_launch_spec_applies_window_fullscreen_and_deduplicates_dimensions`:
   - `fullscreen: true` appends `--fullscreen` and omits `--width`/`--height`.
   - `fullscreen: false, window_width: Some(1600), window_height: Some(900)` replaces any existing `--width`/`--height` with `["--width", "1600", "--height", "900"]`.
3. `build_launch_spec_handles_quickplay_and_legacy_server_addresses`:
   - MC `1.21.4` + `server_address: Some(" play.example.com:25566 ")` -> `["--quickPlayMultiplayer", "play.example.com:25566"]`.
   - MC `1.19.4` + `server_address: Some("play.example.com:25566")` -> `["--server", "play.example.com", "--port", "25566"]`.
   - MC `1.19.4` + `server_address: Some("[::1]:25565")` -> `["--server", "::1", "--port", "25565"]`.
   - MC `1.19.4` + `server_address: Some("mc.example.com")` -> `["--server", "mc.example.com"]` (no `--port`).
4. `build_launch_spec_injects_gpu_env_custom_env_and_custom_title`:
   - `prefer_dedicated_gpu: true` sets `SHIM_MCCOMPAT=0x800000001`, `__NV_PRIME_RENDER_OFFLOAD=1`, `DRI_PRIME=1`; `custom_env` overrides keys cleanly.
   - `custom_window_title: Some("My Custom MC")` replaces `${launcher_name}` and adds `-DmcLauncher.windowTitle=My Custom MC`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml minecraft::launch::`
Expected: FAIL (missing functions and fields).

- [ ] **Step 3: Implement launch option builders, Win32 HWND title updater, and process ring buffer**

- Implement `split_jvm_args`, `parse_server_host_port`, and `is_mc_at_least` in `src-tauri/src/minecraft/launch.rs`.
- Extend `LaunchBuildInput` & `LaunchSpec` and update existing tests in `launch.rs` to pass `LaunchOptions::default()`.
- In `ProcessManager::spawn_game`:
  - Pass `cmd.envs(&spec.env)`.
  - Maintain `Arc<Mutex<VecDeque<String>>>` (cap 300 lines) fed by stdout/stderr readers.
  - On `#[cfg(windows)]`, when `spec.custom_window_title` is `Some(title)`, spawn a background task polling every 1500 ms (cancelled via oneshot/CancellationToken on child exit) that enumerates visible top-level windows for `pid` via `EnumWindows` + `GetWindowThreadProcessId` + `IsWindowVisible` and calls `SetWindowTextW` when current title differs.
  - Record `started_at = SystemTime::now()` and expose captured `tail_lines` + `started_at` + `spec.game_dir` to the exit handler.
- Update `src-tauri/src/commands/launch.rs` to merge `cfg.launch` + `inst_override.launch.as_ref()` and parse `extra_jvm_args` with `split_jvm_args`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml minecraft::launch::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src-tauri/src/minecraft/launch.rs src-tauri/src/commands/launch.rs
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add window/server/GPU launch options, Win32 title updater, and log buffer"
```

---

### Task 3: Smart Crash Log Analyzer & `analyze_latest_crash` Command

**Files:**
- Create: `src-tauri/src/crash/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/minecraft/launch.rs` (attach `crash_report: Option<CrashAnalysis>` to `GameExitEvent`)
- Modify: `src-tauri/src/commands/launch.rs` (invoke `analyze_crash` on abnormal exit + expose `analyze_latest_crash`)

**Interfaces:**
- Produces:
  - `crash::CrashAnalysis` (`category`, `title`, `summary`, `suggestions`, `evidence`, `report_path`, `quick_action`)
  - `crash::CrashInput` (`game_dir`, `started_at: Option<SystemTime>`, `tail_lines: Vec<String>`, `required_java_major: u32`, `max_memory_mb: u64`, `exit_code: Option<i32>`)
  - `crash::analyze_crash(input: &CrashInput) -> CrashAnalysis`
  - IPC command: `analyze_latest_crash(version_id: String) -> Result<Option<CrashAnalysis>, LauncherError>`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/crash/mod.rs`**

Add unit tests covering all 9 rule categories + stale report filtering + fallback:
1. `detects_java_version_mismatch_and_maps_class_file_version` (`class file version 65.0` -> Java 21, `quick_action == Some("open_settings_java")`)
2. `detects_out_of_memory_error` (`java.lang.OutOfMemoryError: Java heap space` -> `category == "oom"`, `quick_action == Some("open_settings_memory")`)
3. `detects_missing_mod_dependency` (`Incompatible mods found!` / `Requires mod 'fabric-api'` -> `category == "missing_dependency"`, `quick_action == Some("open_mods")`)
4. `detects_duplicate_mod` (`DuplicateModsFoundException` -> `category == "duplicate_mod"`, `quick_action == Some("open_mods")`)
5. `detects_mixin_conflict` (`MixinApplyError` -> `category == "mixin"`, `quick_action == Some("open_mods")`)
6. `detects_gpu_driver_or_opengl_crash` (`GLFW error 65542` or `nvoglv64.dll` -> `category == "gpu_driver"`)
7. `detects_jvm_native_crash_and_hs_err_file` (tempdir with fresh `hs_err_pid1234.log` -> `category == "jvm_native"`, `report_path` set)
8. `detects_class_or_method_not_found` (`NoSuchMethodError` -> `category == "loader_incompatible"`)
9. `detects_corrupt_config_json_or_toml` (`JsonSyntaxException` -> `category == "config_corrupt"`)
10. `ignores_crash_report_older_than_launch_start_time`: old `crash-reports/old.txt` modified before `started_at - 2s` is ignored while fresh crash log is picked.
11. `falls_back_to_unknown_with_caused_by_evidence`: unrecognized stack trace extracts `Caused by:` line into `evidence`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml crash::`
Expected: FAIL (module does not exist yet).

- [ ] **Step 3: Implement `src-tauri/src/crash/mod.rs` and wire into `launch.rs` & `lib.rs`**

- Implement `find_latest_report(game_dir, started_at)` checking `crash-reports/*.txt` first then `hs_err_pid*.log`, respecting `started_at` grace margin (`2s`) when `started_at` is `Some(_)`.
- Implement priority-ordered deterministic rule matcher with Chinese titles/summaries/suggestions and class-file major -> Java version mapping (`v - 44`).
- Wire `analyze_crash` into `commands/launch.rs` inside `on_exit` when `ev.crashed == true` (running via `spawn_blocking` so it never blocks Tokio), attaching `ev.crash_report = Some(analysis)`.
- Add `analyze_latest_crash(version_id)` command (resolves `game_dir`, passes `started_at: None`, returns `None` if no crash report and no `logs/latest.log` exist, else `Some(analysis)`), and register in `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml crash::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src-tauri/src/crash/ src-tauri/src/minecraft/launch.rs src-tauri/src/commands/launch.rs src-tauri/src/lib.rs
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add smart Minecraft crash log analyzer and exit integration"
```

---

### Task 4: Local Content Manager (`mods`, `shaderpacks`, `resourcepacks`)

**Files:**
- Create: `src-tauri/src/content/mod.rs`
- Create: `src-tauri/src/content/local.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces:
  - `content::ContentKind` (`Mod`, `Shader`, `ResourcePack`) with `subdir() -> &'static str` and `allowed_extensions() -> &'static [&'static str]`
  - `content::LocalContentItem` (`file_name`, `display_name`, `version`, `mod_id`, `description`, `enabled`, `size_bytes`, `sha1`, `sha512`, `modified_at`)
  - `content::local::validate_single_filename(name: &str) -> Result<(), LauncherError>`
  - `content::local::hash_file_sha1_sha512(path: &Path) -> Result<(String, String), LauncherError>`
  - `content::local::list_local_content(game_dir: &Path, kind: ContentKind) -> Result<Vec<LocalContentItem>, LauncherError>`
  - `content::local::toggle_local_content(game_dir: &Path, kind: ContentKind, file_name: &str, enabled: bool) -> Result<LocalContentItem, LauncherError>`
  - `content::local::delete_local_content(game_dir: &Path, kind: ContentKind, file_name: &str) -> Result<(), LauncherError>`
  - `content::local::import_local_content_files(game_dir: &Path, kind: ContentKind, source_paths: &[PathBuf]) -> Result<usize, LauncherError>`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/content/local.rs`**

Add tests using `tempfile::tempdir()` + `zip::ZipWriter`:
1. `scans_fabric_forge_neoforge_mods_and_resourcepack_metadata`: creates mock `.jar` files with `fabric.mod.json`, `META-INF/neoforge.mods.toml`, `META-INF/mods.toml`, and a `.zip` with `pack.mcmeta`; verifies `display_name`, `version`, `mod_id`, `sha1`, `sha512`, `enabled`.
2. `toggles_enabled_and_disabled_suffix_and_rejects_conflict`: renames `demo.jar` <-> `demo.jar.disabled`, and returns `InvalidInput` when target filename already exists.
3. `rejects_path_traversal_filenames`: `../evil.jar`, `sub/a.jar`, `a\\b.jar`, empty string all return `LauncherError::InvalidInput`.
4. `imports_valid_files_and_rejects_wrong_extension`: copies `.jar` into `mods/` and rejects `.exe` for `ContentKind::Mod`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml content::local::`
Expected: FAIL (module missing).

- [ ] **Step 3: Implement `content/mod.rs` and `content/local.rs`**

- Export `pub mod content;` in `src-tauri/src/lib.rs`.
- Implement streaming SHA-1 + SHA-512 single-pass file hashing, best-effort ZIP metadata extraction (Fabric JSON, Forge/NeoForge TOML line/regex extraction for `modId`, `displayName`, `version`, `description`, legacy `mcmod.info`, and `pack.mcmeta`), safe single-segment filename validation, atomic rename toggle, delete, and file import.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml content::local::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src-tauri/src/content/ src-tauri/src/lib.rs
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add local mod, shader, and resourcepack scanner and manager"
```

---

### Task 5: `DownloadPool` SHA-512 & Best-Effort Batch + Modrinth & CurseForge Clients + Content IPC Commands

**Files:**
- Modify: `src-tauri/src/download/pool.rs`
- Create: `src-tauri/src/content/modrinth.rs`
- Create: `src-tauri/src/content/curseforge.rs`
- Create: `src-tauri/src/commands/content.rs`
- Modify: `src-tauri/src/content/mod.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `content::local::*`, `config::secrets::CURSEFORGE_API_KEY_ENTRY`, `minecraft::launch::resolve_game_dir`
- Produces:
  - `download::pool::BatchDownloadItem` (`candidates: Vec<String>`, `dest: PathBuf`, `sha1: Option<String>`, `sha512: Option<String>`, `size: Option<u64>`, `display_name: String`)
  - `download::pool::FailedDownloadItem` (`display_name`, `dest_rel_or_name`, `url`, `reason`)
  - `download::pool::DownloadPool::download_batch_best_effort(...) -> Result<Vec<FailedDownloadItem>, LauncherError>` (returns `Err(Cancelled)` if `cancel` triggered; otherwise returns list of failed items while completing all others)
  - `content::modrinth::{ModrinthClient, lookup_modrinth_by_hashes, search_modrinth, list_modrinth_versions, check_modrinth_updates, resolve_modrinth_install_targets}` (configurable `base_url` for `wiremock` tests, defaulting to `https://api.modrinth.com/v2`)
  - `content::curseforge::{search_curseforge, list_curseforge_files, resolve_curseforge_files_batch}` (configurable `base_url` defaulting to `https://api.curseforge.com/v1`)
  - IPC commands in `commands/content.rs`: `list_local_content`, `toggle_local_content`, `delete_local_content`, `import_local_content_files`, `search_remote_content`, `list_remote_content_versions`, `install_remote_content`, `check_content_updates`, `apply_content_update`

- [ ] **Step 1: Write failing unit tests in `download/pool.rs`, `content/modrinth.rs`, and `content/curseforge.rs`**

Add tests:
1. `download_batch_best_effort_collects_failures_without_aborting_good_files` (`wiremock`: 1 file 200 with valid SHA-512, 1 file 404 -> good file written & verified, 1 entry in `FailedDownloadItem`).
2. `download_batch_best_effort_returns_cancelled_when_token_cancelled`.
3. `modrinth_search_versions_update_check_and_anti_duplicate_install` (`wiremock`):
   - `search_modrinth` sends expected `facets` (`project_type:mod`, `versions:1.21.4`, `categories:fabric`).
   - `check_modrinth_updates` calls `POST /version_files/update` and flags outdated SHA-512 only.
   - `resolve_modrinth_install_targets` skips a `required` dependency whose `project_id` is already present locally under an older filename/hash, includes a missing `required` dependency, and marks an older local file of the explicitly requested `project_id` in `files_to_replace` (so caller deletes it only after new download succeeds).
4. `curseforge_search_and_batch_files_handle_null_download_url` (`wiremock`): verifies `x-api-key` header and cleanly marks entries with `downloadUrl: null` as `manual_url`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml download::pool::` and `cargo test --offline --manifest-path src-tauri/Cargo.toml content::`
Expected: FAIL.

- [ ] **Step 3: Implement `DownloadPool` additions, Modrinth/CurseForge clients, and `commands/content.rs`**

- Add SHA-512 verification alongside SHA-1 in `download/pool.rs` (streaming `Sha1` + `Sha512` in `try_single_download_checked`) and `download_batch_best_effort`.
- Implement `content/modrinth.rs` and `content/curseforge.rs` with clean unified DTOs (`RemoteContentSource`, `RemoteContentHit`, `RemoteContentVersion`, `ContentUpdateCandidate`, `InstallContentResult`).
- Implement `commands/content.rs` wrapping local ops in `spawn_blocking`, applying atomic replacement of superseded JARs *after* download verification succeeds, preserving `.disabled` state on `apply_content_update`, and registering all commands in `commands/mod.rs` and `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml download::pool::` and `cargo test --offline --manifest-path src-tauri/Cargo.toml content::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src-tauri/src/download/pool.rs src-tauri/src/content/ src-tauri/src/commands/ src-tauri/src/lib.rs
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add Modrinth/CurseForge online content APIs, SHA-512 best-effort downloads, and content IPC"
```

---

### Task 6: Modpack Import & Export (`.mrpack` & CurseForge `.zip`)

**Files:**
- Create: `src-tauri/src/modpack/mod.rs`
- Create: `src-tauri/src/commands/modpack.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `download::pool::DownloadPool::download_batch_best_effort`, `content::modrinth::lookup_modrinth_by_hashes`, `content::curseforge::resolve_curseforge_files_batch`, `minecraft::installer::{install_version, validate_version_id, LoaderSelection}`
- Produces:
  - `modpack::{ModpackFormat, ModpackPreview, ManualModpackFile, ModpackImportResult, ModpackExportResult}`
  - `modpack::{inspect_modpack, safe_join_under, extract_zip_prefix_safely, build_mrpack_export}`
  - IPC commands in `commands/modpack.rs`: `inspect_modpack`, `import_modpack`, `export_modpack`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/modpack/mod.rs`**

Add tests using `tempfile` + `zip::ZipWriter` + `wiremock`:
1. `inspects_mrpack_and_curseforge_zip_manifests`: parses `modrinth.index.json` (Fabric) and CurseForge `manifest.json` (`neoforge-21.1.72`, `forge-47.2.0`), rejects invalid ZIP without manifest.
2. `safe_join_under_rejects_zip_slip_paths`: rejects `../evil.jar`, `mods/../../evil.jar`, `/abs/path`, `C:\evil.jar`; accepts `mods/sodium.jar` and `config/a/b.toml`.
3. `mrpack_file_filter_skips_server_only_and_client_overrides_win`: verifies `env.client == "unsupported"` entries are skipped and `client-overrides/options.txt` overwrites `overrides/options.txt`.
4. `curseforge_import_without_api_key_extracts_overrides_and_lists_manual_files`: returns `manualFiles` containing all `manifest.json` entries without erroring.
5. `export_modpack_creates_valid_mrpack_with_modrinth_index_and_overrides`: exports a temp instance containing 1 Modrinth-matched JAR (mocked via `wiremock`) + 1 local custom JAR + `config/test.toml` + `saves/world/level.dat` (excluded), then re-inspects the exported `.mrpack` and verifies `files.len() == 1`, `overrides/mods/custom.jar` and `overrides/config/test.toml` exist, and `saves/` is excluded.
6. `rollback_helper_deletes_version_dir_on_failure_or_cancel`: verifies `rollback_failed_import` removes the newly created `versions/<id>` directory and `instance_overrides` entry.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml modpack::`
Expected: FAIL (module missing).

- [ ] **Step 3: Implement `src-tauri/src/modpack/mod.rs` and `src-tauri/src/commands/modpack.rs`**

- Implement `inspect_modpack`, `safe_join_under`, `extract_zip_prefix_safely`, loader detection from local version JSON (`inheritsFrom` + libraries for Fabric/Forge/NeoForge versions during export), and `build_mrpack_export`.
- Implement `commands/modpack.rs`:
  - `import_modpack`: validates `custom_version_id`, rejects already-existing `versions/<id>`, registers `CancellationToken` in `state.downloads`, sets `IsolationMode::Isolated`, runs `install_version` (rolling back directory + override on error or cancellation), runs `download_batch_best_effort` (rolling back on cancellation; collecting `failedFiles` on individual download errors), extracts `overrides` / `client-overrides`, and returns `ModpackImportResult`.
  - `export_modpack`: calls `build_mrpack_export` (with graceful fallback to `overrides/` if Modrinth lookup fails).
- Register commands in `commands/mod.rs` and `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml modpack::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src-tauri/src/modpack/ src-tauri/src/commands/ src-tauri/src/lib.rs
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add .mrpack and CurseForge .zip modpack import and export"
```

---

### Task 7: Frontend Types, IPC Bridge, Store, Global Launch/CurseForge Settings & Crash Analysis UI

**Files:**
- Modify: `src/types/launcher.ts`
- Modify: `src/api/tauri.ts`
- Modify: `src/store/appStore.tsx`
- Modify: `src/pages/SettingsPage.tsx`
- Modify: `src/components/ConsoleDrawer.tsx`
- Create: `src/components/ConsoleDrawer.test.tsx`

**Interfaces:**
- Consumes: All new Rust IPC commands & types from Tasks 1–6
- Produces:
  - Updated `src/types/launcher.ts` & `src/api/tauri.ts` (including file pickers for `.mrpack`/`.zip`/`.jar` and save dialog for `.mrpack`)
  - Store helpers in `src/store/appStore.tsx`: `contentManagerVersionId`, `openContentManager(versionId)`, `analyzeLatestCrash(versionId)`

- [ ] **Step 1: Write failing test `src/components/ConsoleDrawer.test.tsx`**

Assert that when `lastExit` has `{ instanceId: '1', exitCode: 1, crashed: true, crashReport: { category: 'oom', title: '内存不足 (OutOfMemoryError)', summary: '...', suggestions: ['在设置中提高最大内存'], evidence: ['java.lang.OutOfMemoryError: Java heap space'], reportPath: 'C:\\mc\\crash.txt', quickAction: 'open_settings_memory' } }`:
- `ConsoleDrawer` renders the Chinese crash diagnosis title, evidence line, suggestion, and clicking the quick action button navigates to `'settings'` and closes the drawer.

- [ ] **Step 2: Run Vitest to verify it fails**

Run: `npx vitest run src/components/ConsoleDrawer.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement types, IPC API, store updates, `SettingsPage` additions, and `ConsoleDrawer` crash card**

- Update `src/types/launcher.ts` with `LaunchOptions`, `LaunchOptionsOverride`, `CrashAnalysis`, `ContentKind`, `LocalContentItem`, `RemoteContentHit`, `RemoteContentVersion`, `ContentUpdateCandidate`, `ModpackPreview`, `ModpackImportResult`, `ModpackExportResult`.
- Add all corresponding IPC wrappers + Tauri dialog pickers (`pickModpackArchive`, `pickSaveMrpackPath`, `pickContentFiles`) in `src/api/tauri.ts`.
- Update `src/store/appStore.tsx` to preserve `crashReport` on `lastExit`, auto-open `ConsoleDrawer` on crash, expose `contentManagerVersionId` / `openContentManager`, and support `analyzeLatestCrash`.
- Update `src/pages/SettingsPage.tsx`:
  - Add「窗口与启动快捷选项（全局默认）」section (window width/height, fullscreen, server address, custom window title, prefer dedicated GPU, custom env `KEY=VALUE` lines).
  - Add CurseForge API Key card (loads `hasCurseforgeApiKey()` status badge, password input to save/clear via `setCurseforgeApiKey`).
- Update `src/components/ConsoleDrawer.tsx`: render structured Crash Analysis card with quick actions (`open_settings_java` -> Settings, `open_settings_memory` -> Settings, `open_mods` -> open `InstanceContentPanel` for selected version, and "打开崩溃报告" via `openPathInExplorer`) + top-bar「分析最近崩溃」button.

- [ ] **Step 4: Run Vitest to verify it passes**

Run: `npx vitest run src/components/ConsoleDrawer.test.tsx src/App.test.tsx`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src/types/ src/api/ src/store/ src/pages/SettingsPage.tsx src/components/ConsoleDrawer.tsx src/components/ConsoleDrawer.test.tsx
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add frontend IPC types, launch/CurseForge settings, and crash diagnosis UI"
```

---

### Task 8: Frontend Instance Content Workbench (`InstanceContentPanel`) & Modpack / Per-Instance Launch UI

**Files:**
- Create: `src/components/InstanceContentPanel.tsx`
- Create: `src/components/InstanceContentPanel.test.tsx`
- Modify: `src/pages/InstancesPage.tsx`
- Modify: `src/pages/InstancesPage.test.tsx`

**Interfaces:**
- Consumes: `api.*` content & modpack commands, `useAppStore()` (`contentManagerVersionId`, `openContentManager`, `addDownloadTask`, `setDownloadDrawerOpen`)

- [ ] **Step 1: Write failing frontend tests**

- `src/components/InstanceContentPanel.test.tsx`:
  1. Renders Mod / 光影 / 资源包 tabs and local mod list with enabled/disabled toggle; clicking toggle calls `api.toggleLocalContent` and updates UI.
  2. Searching Modrinth calls `api.searchRemoteContent` with version's `mcVersion` & `loaderKind`, and clicking install calls `api.installRemoteContent` and refreshes local list.
  3. Clicking「检查更新」calls `api.checkContentUpdates`, shows update badge, and clicking「更新」calls `api.applyContentUpdate`.
- Extend `src/pages/InstancesPage.test.tsx`:
  4. Clicking「导入整合包」opens preview dialog populated by `api.inspectModpack`, and confirming calls `api.importModpack`.
  5. Opening「独立设置」shows tri-state launch overrides (fullscreen / dedicated GPU / window dimensions / server address / custom title) and persists them via `api.saveInstanceOverride`.

- [ ] **Step 2: Run Vitest to verify they fail**

Run: `npx vitest run src/components/InstanceContentPanel.test.tsx src/pages/InstancesPage.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement `InstanceContentPanel.tsx` and update `InstancesPage.tsx`**

- Build `InstanceContentPanel.tsx`: breadcrumb header (`← 返回版本列表` + version & loader badges), 3 category tabs (`mod` / `shader` / `resourcepack`), 2-column layout (left: installed items with search filter, enable/disable toggle, delete, local file import, check updates + one-click update; right: online browser with Modrinth / CurseForge source selector, search input, results list with expandable version selector or one-click install latest compatible).
- Update `InstancesPage.tsx`:
  - If `contentManagerVersionId` matches a local version, render `<InstanceContentPanel version={...} onBack={...} />`.
  - Add top「导入整合包」button, native `<dialog>` preview modal (custom instance name, loader/MC/file count summary, CurseForge key warning), and post-import summary `<dialog>` for `failedFiles` / `manualFiles` (with clickable external links).
  - Add「内容管理」and「导出整合包」buttons on every version card + export `<dialog>` (pack name, version, summary, directory checkboxes).
  - Add tri-state Launch Options section inside the existing per-instance Settings `<dialog>`.

- [ ] **Step 4: Run Vitest to verify all frontend tests pass**

Run: `npx vitest run`
Expected: All test files PASS.

- [ ] **Step 5: Commit**

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add src/components/InstanceContentPanel.tsx src/components/InstanceContentPanel.test.tsx src/pages/InstancesPage.tsx src/pages/InstancesPage.test.tsx
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "feat: add instance content workbench, modpack import/export UI, and per-instance launch overrides"
```

---

### Task 9: Full-Stack Verification & Roadmap Update

**Files:**
- Modify: `docs/roadmap-and-improvements.md` (mark Milestone 1 extensions completed)

- [ ] **Step 1: Run full Rust test suite and build**

Run (with `BypassSandbox: true`):
- `cargo test --offline --manifest-path src-tauri/Cargo.toml`
- `cargo build --offline --manifest-path src-tauri/Cargo.toml`
Expected: All Rust unit tests PASS with 0 warnings and build exits 0.

- [ ] **Step 2: Run full frontend test suite and production TypeScript/Vite build**

Run:
- `npx vitest run`
- `npm run build`
Expected: All Vitest tests PASS and `tsc && vite build` exits 0.

- [ ] **Step 3: Update `docs/roadmap-and-improvements.md` and commit**

Mark items 1, 2, 4, and 5 in Section II as completed in Milestone 1, and commit the doc update.

```bash
git -c safe.directory=D:/Desktop/MC-Launcher add docs/roadmap-and-improvements.md
git -c safe.directory=D:/Desktop/MC-Launcher commit -m "docs: mark Milestone 1 extensions completed in roadmap"
```
