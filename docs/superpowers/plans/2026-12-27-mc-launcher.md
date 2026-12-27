# Minecraft 启动器（Tauri v2）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a lightweight, fast, personal-use Windows Minecraft launcher using Tauri v2 (Rust + React/TypeScript) supporting Official Microsoft, Offline, and Third-Party (`authlib-injector`) authentication, Vanilla/Fabric/Forge/NeoForge version downloading with BMCLAPI mirror fallback, version isolation, automatic local Java scanning, custom JVM memory, and a live-customizable theme studio.

**Architecture:** Tauri v2 desktop shell with a React 19 + TypeScript + Tailwind CSS v4 frontend communicating via typed Tauri IPC commands and throttled progress/log events to a modular Rust backend (`config`, `download`, `auth`, `java`, `minecraft`, `commands`). All network I/O, SHA-1 verification, Forge/NeoForge processor execution, DPAPI token encryption, and `javaw.exe` child-process lifecycle management run asynchronously in Rust (`tokio` + `reqwest`) so the UI never blocks.

**Tech Stack:** Tauri v2, Rust (`tokio`, `reqwest`, `serde`, `serde_json`, `zip`, `sha1`, `md-5`, `uuid`, `base64`, `url`, `sysinfo`, `winreg`, `windows-sys`, `thiserror`, `chrono`, `rand`, `sha2`), React 19, TypeScript 5, Vite 6, Tailwind CSS v4, Lucide icons, Vitest + Testing Library, `wiremock` (Rust HTTP mock tests).

**Spec:** `docs/superpowers/specs/2026-12-27-mc-launcher-design.md`

## Global Constraints

- Target platform: Windows 10/11 (x64) with WebView2 and MSVC Rust toolchain (`stable-x86_64-pc-windows-msvc`).
- Default `.minecraft` root: `%APPDATA%\.minecraft` (configurable in Settings).
- Launcher app data directory: `%APPDATA%\mc-launcher\` (`config.json`, DPAPI-encrypted `secrets.bin`, `cache\authlib-injector.jar`, `themes\*`).
- Sensitive tokens (Microsoft `access_token`/`refresh_token`, Yggdrasil `accessToken`/`clientToken`) MUST NEVER be written in plaintext JSON; encrypt with Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`, current-user scope).
- Never hardcode any third-party launcher's Microsoft Client ID; Settings accepts user-supplied Client ID, OAuth flow selector (`device_code` | `auth_code_pkce`), optional Redirect URI, and states Mojang's `aka.ms/mce-reviewappid` allowlist requirement.
- Default download source: BMCLAPI (`https://bmclapi2.bangbang93.com`) with automatic per-file fallback to official upstream on 404/5xx/network error; default concurrency 32 (configurable 8–64), 3 retries with backoff, atomic `.part` download + SHA-1 check before rename.
- Default version isolation: globally enabled (`gameDir = <mc_root>/versions/<version_id>`), with per-version override (`inherit` | `isolated` | `shared`).
- UI never blocks during network/file/Java/processor work; progress and game logs stream via Tauri events.
- Supported loaders: Vanilla (release/snapshot/old), Fabric, Forge (1.12.2+ modern processor pipeline + pre-1.12.2 legacy v1 `versionInfo`), and NeoForge.

## Review Focus

1. **Corrupted/partial download recovery:** A mid-stream error or SHA-1 mismatch must never leave a corrupt file at the destination path; `.part` must be cleaned up on failure, and already-valid files matching SHA-1 must be skipped without re-downloading. (Pinned in Task 3)
2. **BMCLAPI mirror 404/5xx automatic fallback:** When BMCLAPI is active and returns 404 (newly released snapshot/NeoForge build) or 502, the downloader must transparently fall back to the official upstream URL and succeed. (Pinned in Task 3)
3. **Child/parent library deduplication on `inheritsFrom`:** When Fabric/Forge/NeoForge declares a newer version of a Maven library already present in its Vanilla parent (same `group:artifact[:classifier]`), only the child library may appear on the classpath—never duplicate JARs. (Pinned in Task 6)
4. **Windows paths with spaces/Unicode & Java version mismatch:** Paths like `C:\Program Files\Eclipse Adoptium\jdk-21\bin\javaw.exe` or `.minecraft` under Chinese usernames must be passed as discrete `Command::arg` entries (no shell quoting bugs), and launching an MC version whose required Java major differs from available Java must surface an explicit compatibility warning. (Pinned in Task 5 & Task 8)
5. **Version ID path-safety & isolation override precedence:** Custom version names containing `..`, `/`, `\`, or invalid Windows filename chars (`: * ? " < > |`) must be rejected before touching disk, and per-version override (`inherit`/`isolated`/`shared`) must deterministically resolve `gameDir`. (Pinned in Task 7 & Task 8)

---

## File Structure Overview

- **Root & Frontend (`src/`)**
  - `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `vitest.config.ts`
  - `src/styles/theme.css` — CSS custom property theme tokens, 4 built-in presets, glassmorphism utilities
  - `src/types/launcher.ts` — Shared TypeScript interfaces mirroring Rust serde DTOs
  - `src/api/tauri.ts` — Typed wrappers around `invoke` and `listen`
  - `src/store/appStore.tsx` — React context/store managing config, accounts, versions, Java list, download jobs, running games, and live theme state
  - `src/components/TitleBar.tsx`, `src/components/Sidebar.tsx`, `src/components/DownloadDrawer.tsx`, `src/components/ConsoleDrawer.tsx`
  - `src/pages/HomePage.tsx`, `src/pages/InstancesPage.tsx`, `src/pages/DownloadPage.tsx`, `src/pages/AccountsPage.tsx`, `src/pages/ThemePage.tsx`, `src/pages/SettingsPage.tsx`
  - `src/App.tsx`, `src/main.tsx`
- **Rust Backend (`src-tauri/`)**
  - `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/build.rs`
  - `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/error.rs`
  - `src-tauri/src/config/{mod.rs, models.rs, secrets.rs}`
  - `src-tauri/src/download/{mod.rs, mirror.rs, pool.rs}`
  - `src-tauri/src/auth/{mod.rs, offline.rs, yggdrasil.rs, microsoft.rs}`
  - `src-tauri/src/java/mod.rs`
  - `src-tauri/src/minecraft/{mod.rs, rules.rs, manifest.rs, launch.rs}`
  - `src-tauri/src/minecraft/installer/{mod.rs, vanilla.rs, fabric.rs, forge.rs}`
  - `src-tauri/src/commands/{mod.rs, config.rs, auth.rs, java.rs, versions.rs, launch.rs, theme.rs}`

---

### Task 1: Project Scaffold, Git Repo & Tauri v2 + React Baseline

**Files:**
- Create: `.gitignore`, `package.json`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `index.html`
- Create: `src/main.tsx`, `src/App.tsx`, `src/styles/theme.css`, `src/App.test.tsx`
- Create: `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/error.rs`

**Interfaces:**
- Produces:
  - `LauncherError` enum (`src-tauri/src/error.rs`) implementing `thiserror::Error` and `serde::Serialize` (serializes `{ code, message }` for frontend IPC).
  - Working Tauri v2 build pipeline (`decorations: false` frameless window 1120x700 min 920x600, `assetProtocol` enabled for `%APPDATA%\mc-launcher\themes\*`, plugins `tauri-plugin-dialog` and `tauri-plugin-opener`).
  - Working Vitest + React Testing Library setup.

- [ ] **Step 1: Initialize Git repository and `.gitignore`**

Run `git init` in `d:\Desktop\MC-Launcher` and create `.gitignore` ignoring `node_modules/`, `dist/`, `src-tauri/target/`, `*.log`, `.env`.

- [ ] **Step 2: Create frontend configuration and minimal React + Tailwind v4 entry**

Create `package.json` (React 19, Vite 6, TypeScript 5, Tailwind CSS v4 + `@tailwindcss/vite`, `lucide-react`, `@tauri-apps/api` v2, `@tauri-apps/plugin-dialog` v2, `@tauri-apps/plugin-opener` v2, `vitest`, `@testing-library/react`, `@testing-library/jest-dom`, `jsdom`), `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `index.html`, `src/styles/theme.css`, `src/main.tsx`, and minimal `src/App.tsx`.

- [ ] **Step 3: Create Rust/Tauri v2 scaffold and `LauncherError`**

Create `src-tauri/Cargo.toml` with all backend dependencies (`tauri` 2, `tauri-plugin-dialog` 2, `tauri-plugin-opener` 2, `tokio` full, `reqwest` rustls-tls + json + stream, `serde`, `serde_json`, `thiserror`, `sha1`, `sha2`, `md-5`, `hex`, `uuid`, `base64`, `url`, `zip`, `sysinfo`, `winreg`, `windows-sys` with `Win32_Security_Cryptography` & `Win32_Foundation` & `Win32_System_Memory`, `chrono`, `rand`, `futures-util`; dev-deps: `tempfile`, `wiremock`). Create `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, placeholder app icons (`src-tauri/icons/icon.ico` & `32x32.png` / `128x128.png`), `src-tauri/src/error.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`.

- [ ] **Step 4: Write baseline smoke tests (frontend & backend)**

Create `src/App.test.tsx` asserting the root app renders without crashing, and a unit test `error_serializes_code_and_message` in `src-tauri/src/error.rs` verifying `LauncherError` serializes structured JSON.

- [ ] **Step 5: Install npm dependencies and verify both toolchains compile and pass**

Run:
- `npm install`
- `npx vitest run` -> Expected: PASS (1 test)
- `cargo test --manifest-path src-tauri/Cargo.toml` -> Expected: PASS (1 test)

- [ ] **Step 6: Commit**

```bash
git add .gitignore package.json package-lock.json tsconfig.json vite.config.ts vitest.config.ts index.html src src-tauri docs
git commit -m "chore: scaffold Tauri v2 + React + Rust launcher baseline"
```

---

### Task 2: Config Persistence, DPAPI Secret Store & Host Memory Probe

**Files:**
- Create: `src-tauri/src/config/mod.rs`
- Create: `src-tauri/src/config/models.rs`
- Create: `src-tauri/src/config/secrets.rs`
- Modify: `src-tauri/src/lib.rs` (register `pub mod config;`)

**Interfaces:**
- Consumes: `crate::error::LauncherError`
- Produces:
  - `AppConfig`, `AccountMeta`, `AccountKind` (`Official` | `Offline` | `Yggdrasil`), `MicrosoftOAuthMode` (`DeviceCode` | `AuthCodePkce`), `MicrosoftSettings`, `DownloadSettings`, `DownloadSource` (`Bmclapi` | `Official`), `JavaSettings`, `MemorySettings`, `IsolationMode` (`Inherit` | `Isolated` | `Shared`), `InstanceOverride`, `PostLaunchAction` (`KeepOpen` | `Minimize` | `HideUntilExit`), `ThemeConfig`, `ThemeMode` (`Dark` | `Light` | `System`) in `config/models.rs`.
  - `ConfigManager::load(data_dir: PathBuf) -> Result<ConfigManager, LauncherError>`, `get(&self) -> AppConfig`, `save(&mut self, cfg: AppConfig) -> Result<(), LauncherError>`, `app_data_dir(&self) -> &Path`.
  - `SecretPayload` (`MicrosoftTokens`, `YggdrasilTokens`) and `SecretStore::load(path: PathBuf) -> Result<SecretStore, LauncherError>`, `get(&self, account_id: &str) -> Option<&AccountSecret>`, `set(&mut self, account_id: String, secret: AccountSecret) -> Result<(), LauncherError>`, `remove(&mut self, account_id: &str) -> Result<(), LauncherError>`.
  - `HostMemoryInfo { total_mb: u64, available_mb: u64, recommended_max_mb: u64 }` and `probe_host_memory() -> HostMemoryInfo` + `compute_recommended_max_mb(total_mb: u64, available_mb: u64) -> u64`.

- [ ] **Step 1: Write failing tests for config defaults, persistence, DPAPI round-trip, and memory calculation**

In `src-tauri/src/config/mod.rs` and `secrets.rs`:
- `default_config_matches_spec_constraints`: verifies default download source is `Bmclapi`, concurrency is `32`, global `version_isolation` is `true`, `microsoft.client_id` is empty string, `microsoft.oauth_mode` is `DeviceCode`, `post_launch` is `KeepOpen`.
- `config_save_and_reload_round_trip`: saves modified `AppConfig` to a temp dir, reloads, asserts equality and that `config.json` contains no secret fields.
- `dpapi_secret_store_encrypts_at_rest_and_round_trips`: writes a mock Microsoft `access_token` + `refresh_token` to temp `secrets.bin`, asserts raw file bytes on disk do NOT contain the plaintext token string, then reloads `SecretStore` and asserts decrypted tokens match exactly.
- `recommended_memory_clamps_safely`: asserts `compute_recommended_max_mb(16384, 10000) == 4096`, `compute_recommended_max_mb(4096, 1500) == 1024`, `compute_recommended_max_mb(32768, 24000) == 6144`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml config::`
Expected: FAIL (module not defined).

- [ ] **Step 3: Implement `config/models.rs`, `config/secrets.rs`, and `config/mod.rs`**

- `models.rs`: All serde structs with `#[serde(rename_all = "camelCase")]` and `Default` impls matching Global Constraints (`%APPDATA%\.minecraft` default game dir, 4 built-in theme preset IDs `midnight`, `daylight`, `aurora`, `sunset`).
- `secrets.rs`: Encrypt/decrypt JSON bytes via `windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData}` + `LocalFree`; atomic write (`secrets.bin.tmp` -> rename).
- `mod.rs`: `ConfigManager` with atomic write (`config.json.tmp` -> rename) and `sysinfo`-backed `probe_host_memory()` using `compute_recommended_max_mb`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml config::`
Expected: PASS (4 tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/config src-tauri/src/lib.rs
git commit -m "feat(config): add config persistence, DPAPI secret store, and host memory probe"
```

---

### Task 3: Bounded Concurrent Download Engine & BMCLAPI Mirror Rewriter

**Files:**
- Create: `src-tauri/src/download/mod.rs`
- Create: `src-tauri/src/download/mirror.rs`
- Create: `src-tauri/src/download/pool.rs`
- Modify: `src-tauri/src/lib.rs` (register `pub mod download;`)

**Interfaces:**
- Consumes: `crate::config::models::DownloadSource`, `crate::error::LauncherError`
- Produces:
  - `rewrite_url(url: &str, source: DownloadSource) -> String` and `candidate_urls(official_url: &str, source: DownloadSource) -> Vec<String>` in `download/mirror.rs`.
  - `DownloadItem { url: String, dest: PathBuf, sha1: Option<String>, size: Option<u64> }`
  - `DownloadProgress { task_id: String, stage: String, completed_files: usize, total_files: usize, downloaded_bytes: u64, total_bytes: u64, speed_bytes_per_sec: u64 }`
  - `DownloadPool::new(client: reqwest::Client, concurrency: usize, source: DownloadSource)`
  - `DownloadPool::download_batch(&self, task_id: &str, stage: &str, items: Vec<DownloadItem>, cancel: CancellationToken, on_progress: impl Fn(DownloadProgress) + Send + Sync + 'static) -> Result<(), LauncherError>`
  - `verify_file_sha1(path: &Path, expected_hex: &str) -> Result<bool, LauncherError>`

- [ ] **Step 1: Write failing tests for URL rewriting, SHA-1 skip, partial/corrupt recovery (Review Focus #1), and BMCLAPI fallback (Review Focus #2)**

In `src-tauri/src/download/mirror.rs` & `pool.rs`:
- `rewrites_mojang_fabric_forge_neoforge_and_authlib_urls_for_bmclapi`: verifies exact BMCLAPI rewrites for `piston-meta.mojang.com`, `launchermeta.mojang.com`, `launcher.mojang.com`, `resources.download.minecraft.net`, `libraries.minecraft.net`, `meta.fabricmc.net`, `maven.fabricmc.net`, `maven.minecraftforge.net`, `maven.neoforged.net`, and `authlib-injector.yushi.moe`.
- `skips_download_when_existing_file_matches_sha1`: pre-writes target file with matching SHA-1, passes a dead URL, asserts `download_batch` succeeds without hitting network.
- `cleans_up_part_file_on_sha1_mismatch_without_corrupting_dest` *(Review Focus #1)*: serves wrong bytes via `wiremock`, asserts `download_batch` returns SHA-1 mismatch error, destination file does NOT exist, and `.part` temp file is deleted.
- `falls_back_to_official_url_when_mirror_returns_404_or_502` *(Review Focus #2)*: configures two `wiremock` servers (mirror returns 404 / 502, official returns 200 with valid SHA-1), verifies `download_item_with_candidates` transparently succeeds via fallback and writes verified target file.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml download::`
Expected: FAIL.

- [ ] **Step 3: Implement `mirror.rs`, `pool.rs`, and `mod.rs`**

- `mirror.rs`: Pure URL prefix rewrite table for BMCLAPI (`https://bmclapi2.bangbang93.com/...`); `candidate_urls` returns `[mirror_url, official_url]` when `DownloadSource::Bmclapi` and rewritten differs, else `[official_url]`.
- `pool.rs`: `tokio::sync::Semaphore` limiting concurrency (clamped 1..=64), up to 3 retries with exponential backoff per candidate URL, streaming write to `<dest>.part` while computing running SHA-1, delete `.part` on any error/cancel/mismatch, atomic rename on success, throttled progress callbacks (at most every 100ms + final completion emit), cooperative cancellation via `tokio::sync::watch` or `AtomicBool`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml download::`
Expected: PASS (4+ tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/download src-tauri/src/lib.rs
git commit -m "feat(download): add bounded concurrent downloader with SHA-1 check and BMCLAPI fallback"
```

---

### Task 4: Authentication Modules (Offline, Yggdrasil/authlib-injector, Microsoft OAuth)

**Files:**
- Create: `src-tauri/src/auth/mod.rs`
- Create: `src-tauri/src/auth/offline.rs`
- Create: `src-tauri/src/auth/yggdrasil.rs`
- Create: `src-tauri/src/auth/microsoft.rs`
- Modify: `src-tauri/src/lib.rs` (register `pub mod auth;`)

**Interfaces:**
- Consumes: `crate::config::models::{AccountMeta, AccountKind, MicrosoftOAuthMode}`, `crate::config::secrets::{AccountSecret, MicrosoftTokens, YggdrasilTokens}`, `crate::download::mirror::candidate_urls`, `crate::error::LauncherError`
- Produces:
  - `offline::create_offline_account(username: &str) -> Result<AccountMeta, LauncherError>` and `offline::offline_uuid(username: &str) -> String`.
  - `yggdrasil::discover_api_root(client, input_url) -> Result<(String, String), LauncherError>` (returns `(resolved_api_root, raw_metadata_json)` following `X-Authlib-Injector-API-Location`).
  - `yggdrasil::authenticate(client, api_root, username, password) -> Result<YggdrasilAuthResult, LauncherError>` (returns `access_token`, `client_token`, `available_profiles`, `selected_profile`).
  - `yggdrasil::ensure_valid_session(client, api_root, tokens) -> Result<YggdrasilTokens, LauncherError>` (`/authserver/validate` -> fallback `/authserver/refresh`).
  - `yggdrasil::ensure_authlib_injector_jar(client, cache_dir, source) -> Result<PathBuf, LauncherError>`.
  - `microsoft::DeviceCodePrompt { user_code, verification_uri, device_code, interval_secs, expires_in_secs }`
  - `microsoft::start_device_code(client, client_id) -> Result<DeviceCodePrompt, LauncherError>`
  - `microsoft::poll_device_code_and_login(client, client_id, prompt) -> Result<(AccountMeta, MicrosoftTokens), LauncherError>`
  - `microsoft::login_with_auth_code_pkce(client, client_id, redirect_uri: Option<&str>, open_url: impl FnOnce(&str)) -> Result<(AccountMeta, MicrosoftTokens), LauncherError>` (binds `127.0.0.1` loopback listener, generates RFC 7636 `code_verifier` & S256 `code_challenge`, receives callback `code`, exchanges token).
  - `microsoft::refresh_session(client, client_id, tokens) -> Result<(AccountMeta, MicrosoftTokens), LauncherError>`
  - `microsoft::complete_mc_chain_with_endpoints(client, ms_access_token, ms_refresh_token, ms_expires_in, endpoints: &MicrosoftEndpoints) -> Result<(AccountMeta, MicrosoftTokens), LauncherError>` (injectable endpoints for full `wiremock` end-to-end tests).

- [ ] **Step 1: Write failing tests for all three auth providers**

- `offline_uuid_matches_minecraft_standard`: asserts `offline_uuid("Notch")` equals standard Java `UUID.nameUUIDFromBytes("OfflinePlayer:Notch")` (`b50ad385-829d-3141-a216-7e7d7539ba7f`) and rejects empty/invalid usernames.
- `yggdrasil_follows_ali_header_and_authenticates_multi_profile`: `wiremock` server returns `X-Authlib-Injector-API-Location: /api/yggdrasil`, metadata JSON, and `/authserver/authenticate` with 2 profiles; asserts discovery resolves URL, Base64 prefetched metadata encodes cleanly, and `ensure_valid_session` refreshes on 403 validate response.
- `microsoft_full_chain_mock_succeeds_and_surfaces_allowlist_403`: `wiremock` mocks Xbox Live -> XSTS -> `login_with_xbox` -> `mc/profile` returning valid `AccountMeta` + `MicrosoftTokens`; second test mocks `403` on `login_with_xbox` and asserts clear error mentioning Mojang allowlist (`aka.ms/mce-reviewappid`).
- `pkce_challenge_matches_rfc7636_and_loopback_receives_code`: verifies S256 PKCE code challenge derivation and that the loopback HTTP listener parses `code` & `state` from a simulated callback request and rejects mismatched `state`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml auth::`
Expected: FAIL.

- [ ] **Step 3: Implement `offline.rs`, `yggdrasil.rs`, `microsoft.rs`, and `auth/mod.rs`**

Implement all interfaces above with clean endpoint structs (`MicrosoftEndpoints::production()`) so production calls real Microsoft/Xbox/Minecraft endpoints while tests target `wiremock`. Ensure `yggdrasil::ensure_authlib_injector_jar` fetches latest artifact metadata from `https://authlib-injector.yushi.moe/artifact/latest.json` (with BMCLAPI mirror) and caches with SHA-256 check.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml auth::`
Expected: PASS (4+ tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/auth src-tauri/src/lib.rs
git commit -m "feat(auth): implement offline, Yggdrasil authlib-injector, and Microsoft OAuth providers"
```

---

### Task 5: Windows Local Java Auto-Scanner & Compatibility Matcher

**Files:**
- Create: `src-tauri/src/java/mod.rs`
- Modify: `src-tauri/src/lib.rs` (register `pub mod java;`)

**Interfaces:**
- Consumes: `crate::error::LauncherError`
- Produces:
  - `JavaInstallation { path: PathBuf, full_version: String, major_version: u32, vendor: String, is_64bit: bool }`
  - `JavaMatchResult { selected: Option<JavaInstallation>, required_major: u32, warning: Option<String> }`
  - `scan_local_javas() -> Vec<JavaInstallation>`
  - `probe_java_executable(path: &Path) -> Result<JavaInstallation, LauncherError>`
  - `parse_java_release_file(content: &str) -> Option<(String, u32, String, bool)>`
  - `parse_java_version_output(stderr: &str) -> Option<(String, u32, String, bool)>`
  - `select_best_java(javas: &[JavaInstallation], required_major: u32) -> JavaMatchResult`

- [ ] **Step 1: Write failing tests for version parsing, deduplication, and MC compatibility matching (Review Focus #4)**

- `parses_java_8_17_21_27_release_and_stderr_formats`: verifies `"1.8.0_402"` -> major `8`, `"17.0.10"` -> `17`, `"21.0.5"` -> `21`, `"27.0.1.1"` -> `27`, plus 64-bit detection.
- `select_best_java_prefers_exact_64bit_match_and_warns_on_mismatch` *(Review Focus #4)*:
  - When `[Java 8 64-bit, Java 21 64-bit, Java 27 64-bit]` exist and `required_major == 21`, picks Java 21 with `warning: None`.
  - When only `Java 27 64-bit` exists and `required_major == 21`, selects Java 27 with a non-empty Chinese compatibility warning noting required Java 21 vs detected Java 27.
  - When `required_major == 8` and only Java 21 exists, returns `warning: Some(...)` clearly warning legacy MC requires Java 8.
- `probes_actual_installed_java_on_host`: runs `scan_local_javas()` on this machine and verifies at least one valid Java installation is found (host has Java 27 installed).

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml java::`
Expected: FAIL.

- [ ] **Step 3: Implement `src-tauri/src/java/mod.rs`**

Scan:
1. `JAVA_HOME` & `PATH`
2. Windows Registry (`HKLM\SOFTWARE\JavaSoft`, `HKLM\SOFTWARE\Eclipse Adoptium`, `HKLM\SOFTWARE\AdoptOpenJDK`, `HKLM\SOFTWARE\Azul Systems\Zulu`, `HKLM\SOFTWARE\BellSoft`, `HKLM\SOFTWARE\Microsoft\JDK`)
3. Well-known directories (`C:\Program Files\Java`, `C:\Program Files\Eclipse Adoptium`, `C:\Program Files\Zulu`, `C:\Program Files\Microsoft`, `C:\Program Files\BellSoft`, `C:\Program Files (x86)\Java`, `%USERPROFILE%\.jdks`, `%USERPROFILE%\scoop\apps`, `%LOCALAPPDATA%\Packages\Microsoft.4297127D64EC6_8wekyb3d8bbwe\LocalCache\Local\runtime`, `%APPDATA%\.minecraft\runtime`).
Prefer `javaw.exe` when present alongside `java.exe`; deduplicate by canonical lowercased path; read `../release` fast-path first, falling back to `java.exe -version` (`CREATE_NO_WINDOW`).

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml java::`
Expected: PASS (3+ tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/java src-tauri/src/lib.rs
git commit -m "feat(java): add Windows local Java auto-scanner and MC version matcher"
```

---

### Task 6: Minecraft Manifest, Rules Engine & `inheritsFrom` Merger

**Files:**
- Create: `src-tauri/src/minecraft/mod.rs`
- Create: `src-tauri/src/minecraft/rules.rs`
- Create: `src-tauri/src/minecraft/manifest.rs`
- Modify: `src-tauri/src/lib.rs` (register `pub mod minecraft;`)

**Interfaces:**
- Consumes: `crate::config::models::DownloadSource`, `crate::download::mirror::candidate_urls`, `crate::error::LauncherError`
- Produces:
  - `rules::evaluate_rules(rules: &[Rule], ctx: &RuleContext) -> bool` (handles `os.name`, `os.arch`, `os.version` regex, and `features`).
  - `manifest::VersionManifest`, `manifest::RemoteVersionEntry`, `manifest::VersionJson`, `manifest::ResolvedVersion`, `manifest::LocalVersionSummary` (id, inherits_from, mc_version, loader_kind, required_java_major, has_jar).
  - `manifest::fetch_version_manifest(client, source) -> Result<VersionManifest, LauncherError>`
  - `manifest::scan_local_versions(mc_root: &Path) -> Result<Vec<LocalVersionSummary>, LauncherError>`
  - `manifest::resolve_version(mc_root: &Path, version_id: &str) -> Result<ResolvedVersion, LauncherError>` (recursively resolves `inheritsFrom`, merges JVM/game arguments, deduplicates libraries by Maven `group:artifact[:classifier]` keeping child override, preserves parent `assetIndex`/`jar`/`javaVersion` when child omits them).
  - `manifest::maven_coord_to_relative_path(coord: &str) -> Result<String, LauncherError>` and `manifest::maven_artifact_key(coord: &str) -> String`.

- [ ] **Step 1: Write failing tests for rule evaluation, Maven path parsing, and `inheritsFrom` library deduplication (Review Focus #3)**

- `rules_evaluate_windows_x64_and_features_correctly`: tests allow-all + disallow-osx, allow-windows-only, disallow-x86, and `is_demo_user` / `has_custom_resolution` features.
- `maven_coord_parses_classifier_and_extension`: verifies `net.fabricmc:fabric-loader:0.16.10` and `net.minecraftforge:forge:1.20.1-47.3.0:universal@jar` and `com.example:foo:1.0:natives-windows`.
- `inherits_from_deduplicates_overridden_libraries_keeping_child_version` *(Review Focus #3)*: creates temp `versions/1.21.4/1.21.4.json` (with `org.ow2.asm:asm:9.6`) and `versions/1.21.4-Fabric/1.21.4-Fabric.json` (`inheritsFrom: "1.21.4"`, with `org.ow2.asm:asm:9.7.1`), calls `resolve_version`, asserts resolved libraries contain `asm:9.7.1` and NOT `asm:9.6`, and merged JVM/game args include both parent and child entries in proper order.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml minecraft::`
Expected: FAIL.

- [ ] **Step 3: Implement `rules.rs`, `manifest.rs`, and `minecraft/mod.rs`**

Implement full Mojang Version JSON schema (both modern `arguments: { game, jvm }` and legacy `minecraftArguments: String`, `downloads.artifact`, `downloads.classifiers`, `natives`, `extract.exclude`, `javaVersion`, `assetIndex`, `logging`), local version scanner detecting Vanilla/Fabric/Forge/NeoForge heuristically from mainClass/libraries/id, and cycle-safe `resolve_version`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml minecraft::`
Expected: PASS (3+ tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/minecraft src-tauri/src/lib.rs
git commit -m "feat(minecraft): add Mojang rules engine, manifest parser, and inheritsFrom resolver"
```

---

### Task 7: Version Installers (Vanilla, Fabric, Forge & NeoForge)

**Files:**
- Create: `src-tauri/src/minecraft/installer/mod.rs`
- Create: `src-tauri/src/minecraft/installer/vanilla.rs`
- Create: `src-tauri/src/minecraft/installer/fabric.rs`
- Create: `src-tauri/src/minecraft/installer/forge.rs`
- Modify: `src-tauri/src/minecraft/mod.rs` (export `pub mod installer;`)

**Interfaces:**
- Consumes: `crate::download::{DownloadPool, DownloadItem, DownloadProgress, mirror::candidate_urls}`, `crate::minecraft::{manifest::*, rules::*}`, `crate::java::JavaInstallation`, `crate::error::LauncherError`
- Produces:
  - `validate_version_id(id: &str) -> Result<(), LauncherError>` *(Review Focus #5)*
  - `LoaderSelection` enum (`Vanilla`, `Fabric { loader_version: String }`, `Forge { forge_version: String }`, `NeoForge { neoforge_version: String }`)
  - `LoaderVersionOption { version: String, stable: bool }`
  - `list_fabric_versions(client, mc_version, source) -> Result<Vec<LoaderVersionOption>, LauncherError>`
  - `list_forge_versions(client, mc_version, source) -> Result<Vec<LoaderVersionOption>, LauncherError>`
  - `list_neoforge_versions(client, mc_version, source) -> Result<Vec<LoaderVersionOption>, LauncherError>`
  - `install_version(ctx: InstallContext) -> Result<String, LauncherError>` (orchestrates Vanilla base + optional Fabric/Forge/NeoForge, returning installed version ID).
  - Forge helper functions unit-testable in isolation: `resolve_processor_token(token, data_map, mc_root, mc_jar, installer_extracted_dir) -> Result<String, LauncherError>` and `filter_client_processors(processors) -> Vec<&ForgeProcessor>`.

- [ ] **Step 1: Write failing tests for version ID safety (Review Focus #5), Fabric metadata parsing, and Forge/NeoForge `install_profile.json` v2 & v1 parsing + processor token substitution**

- `validate_version_id_rejects_traversal_and_invalid_windows_chars` *(Review Focus #5)*: asserts `../evil`, `a/b`, `a\b`, `1.21:bad`, `CON`, empty/whitespace strings return `Err`, while `1.21.4-Fabric-0.16.10` and `1.20.1-Forge 47.3.0` return `Ok`.
- `vanilla_installer_downloads_jar_libraries_and_assets_via_mock`: serves a minimal version JSON, client jar, 1 Windows library + 1 macOS-only library, and 1 asset index + 1 asset object via `wiremock`; asserts client jar, Windows library, and asset object are written & verified, while macOS-only library is skipped.
- `forge_processor_token_resolution_and_side_filtering`: tests `{MINECRAFT_JAR}`, `{SIDE}`, `{BINPATCH}`, `[net.minecraftforge:srgutils:0.5.4]` maven path substitution, literal `'quoted'` values, filtering out `sides: ["server"]` processors while keeping `sides: None` and `sides: ["client"]`.
- `forge_legacy_v1_profile_extracts_version_json`: parses a legacy Forge v1 `install_profile.json` (`versionInfo` field) and verifies extracted `version.json` has expected `id`, `inheritsFrom`, and libraries.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml minecraft::installer::`
Expected: FAIL.

- [ ] **Step 3: Implement `vanilla.rs`, `fabric.rs`, `forge.rs`, and `installer/mod.rs`**

- `vanilla.rs`: Fetch version JSON -> write `<mc_root>/versions/<id>/<id>.json` -> batch download client jar, OS-filtered libraries & Windows natives jars, asset index JSON & all asset objects (`assets/objects/<hh>/<hash>`), and logging XML if present.
- `fabric.rs`: Query Fabric Meta (`/v2/versions/loader/{mc}` with BMCLAPI mirror), fetch profile JSON (`/v2/versions/loader/{mc}/{loader}/profile/json`), set custom `id`, ensure base Vanilla version installed, write version JSON, download Fabric libraries.
- `forge.rs`:
  - List Forge versions via BMCLAPI `/forge/minecraft/{mc}` (fallback Maven metadata XML) and NeoForge versions via NeoForge Maven metadata (`maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml` / BMCLAPI, filtering matching MC version prefix e.g. `21.4.*` for `1.21.4`, `20.4.*` for `1.20.4`, plus legacy `47.1.*` for `1.20.1`).
  - Download `installer.jar`, inspect zip entries:
    - If `install_profile.json` contains `spec` / `processors` (modern Forge 1.12.2+ & all NeoForge): extract embedded `data/*` files referenced by `/...` entries into a temp dir, download all `install_profile.libraries` + `version.json` libraries, read each client processor's `Main-Class` from its JAR `META-INF/MANIFEST.MF`, invoke `java.exe -cp <cp> <MainClass> <resolved_args>` with `CREATE_NO_WINDOW`, verify processor `outputs` SHA-1 when declared, write final customized `<id>.json` (copying/linking `version.json` with custom `id`).
    - If legacy v1 (`versionInfo` present): extract `versionInfo` as `<id>.json`, extract bundled universal jar from installer zip into `libraries/`, download remaining libraries.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml minecraft::installer::`
Expected: PASS (4+ tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/minecraft/installer src-tauri/src/minecraft/mod.rs
git commit -m "feat(installer): implement Vanilla, Fabric, Forge, and NeoForge installers"
```

---

### Task 8: Launch Pipeline, Version Isolation & Live Process/Log Manager

**Files:**
- Create: `src-tauri/src/minecraft/launch.rs`
- Modify: `src-tauri/src/minecraft/mod.rs` (export `pub mod launch;`)

**Interfaces:**
- Consumes: `crate::config::models::{AppConfig, AccountMeta, IsolationMode, InstanceOverride}`, `crate::minecraft::{manifest::ResolvedVersion, rules::RuleContext}`, `crate::error::LauncherError`
- Produces:
  - `resolve_game_dir(mc_root: &Path, version_id: &str, global_isolation: bool, override_mode: IsolationMode) -> PathBuf`
  - `LaunchSpec { java_path: PathBuf, game_dir: PathBuf, jvm_args: Vec<String>, main_class: String, game_args: Vec<String> }`
  - `build_launch_spec(input: LaunchBuildInput) -> Result<LaunchSpec, LauncherError>` (pure deterministic builder: extracts natives to `<mc_root>/versions/<id>/natives`, assembles classpath with Windows `;` separator, evaluates JVM + game argument rules, substitutes all `${...}` tokens, applies `-Xms`/`-Xmx`, custom JVM args, and optional `-javaagent:<authlib_jar>=<api_url>` + `-Dauthlibinjector.yggdrasil.prefetched=<b64>`).
  - `GameLogEvent { instance_id: String, stream: String, line: String, timestamp: String }`
  - `GameExitEvent { instance_id: String, exit_code: Option<i32>, crashed: bool }`
  - `ProcessManager` (`spawn_game(...)`, `kill_game(instance_id)`, `list_running()`).

- [ ] **Step 1: Write failing tests for isolation resolution (Review Focus #5), argument/classpath construction, Unicode/space paths (Review Focus #4), and authlib-injector injection**

- `resolve_game_dir_respects_global_and_per_version_overrides` *(Review Focus #5)*: tests all 6 combinations of `global_isolation` (`true`/`false`) x `IsolationMode` (`Inherit`, `Isolated`, `Shared`).
- `build_launch_spec_handles_modern_and_legacy_args_with_spaces_and_unicode` *(Review Focus #4)*: passes `mc_root = "C:\\Users\\测试 用户\\.minecraft"` and `java_path = "C:\\Program Files\\Eclipse Adoptium\\jdk-21\\bin\\javaw.exe"`, verifies `--gameDir` receives exact unmangled path as its own arg element, `-Xms`/`-Xmx` match memory config, `${auth_player_name}`/`${auth_uuid}`/`${auth_access_token}`/`${classpath}` are substituted with zero leftover `${...}` placeholders, and classpath uses `;`.
- `build_launch_spec_injects_authlib_agent_for_yggdrasil_accounts`: verifies `-javaagent:<jar>=<api>` and `-Dauthlibinjector.yggdrasil.prefetched=<b64>` are prepended to `jvm_args` when `AccountKind::Yggdrasil`.
- `extracts_natives_skipping_meta_inf_exclusions`: creates a tiny test ZIP containing `lwjgl.dll` and `META-INF/MANIFEST.MF`, runs native extraction with exclude `["META-INF/"]`, verifies `lwjgl.dll` is extracted and `META-INF/` is skipped.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml minecraft::launch::`
Expected: FAIL.

- [ ] **Step 3: Implement `src-tauri/src/minecraft/launch.rs`**

Implement `resolve_game_dir`, natives extraction, `build_launch_spec` (handling both modern `arguments` and legacy `minecraftArguments`, plus `-Djava.library.path` and `-cp` fallback when a version JSON omits them), and `ProcessManager` spawning `tokio::process::Command::new(&spec.java_path)` with `CREATE_NO_WINDOW`, `current_dir(&spec.game_dir)`, piped stdout/stderr tasks emitting `game://log`, and exit monitor emitting `game://exit` (`crashed = exit_code != Some(0)`).

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml minecraft::launch::`
Expected: PASS (4+ tests).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/minecraft/launch.rs src-tauri/src/minecraft/mod.rs
git commit -m "feat(launch): add launch spec builder, version isolation, natives extraction, and process manager"
```

---

### Task 9: Tauri IPC Commands Layer & Backend AppState Wiring

**Files:**
- Create: `src-tauri/src/commands/mod.rs`
- Create: `src-tauri/src/commands/config.rs`
- Create: `src-tauri/src/commands/auth.rs`
- Create: `src-tauri/src/commands/java.rs`
- Create: `src-tauri/src/commands/versions.rs`
- Create: `src-tauri/src/commands/launch.rs`
- Create: `src-tauri/src/commands/theme.rs`
- Modify: `src-tauri/src/lib.rs` (wire `AppState`, `tauri::generate_handler![...]`, plugins, and data directory bootstrap)

**Interfaces:**
- Consumes: All modules from Tasks 2–8
- Produces: Tauri IPC commands callable from frontend:
  - Config/System: `get_config`, `save_config`, `get_host_memory`, `open_path_in_explorer`
  - Auth: `add_offline_account`, `discover_yggdrasil`, `login_yggdrasil`, `start_microsoft_device_code`, `complete_microsoft_device_code`, `login_microsoft_auth_code`, `set_active_account`, `delete_account`
  - Java: `scan_javas`, `probe_java_path`, `match_java_for_version`
  - Versions/Downloads: `list_local_versions`, `fetch_remote_versions`, `list_loader_versions`, `install_game_version`, `cancel_download_task`, `delete_local_version`, `save_instance_override`
  - Launch: `launch_game`, `kill_game_instance`, `list_running_games`
  - Theme: `import_theme_wallpaper` (copies selected local image into `%APPDATA%\mc-launcher\themes\wallpaper-<timestamp>.<ext>` and returns the saved path), `clear_theme_wallpaper`

- [ ] **Step 1: Implement `AppState` and all IPC command modules**

Wire shared `Arc<Mutex<ConfigManager>>`, `Arc<Mutex<SecretStore>>`, `reqwest::Client`, active download cancellation registry `Arc<Mutex<HashMap<String, CancellationToken>>>`, and `ProcessManager`. Ensure `launch_game`:
1. Loads active account and refreshes Microsoft/Yggdrasil session if needed;
2. Resolves version & effective Java (auto-matched or overridden) & effective memory & effective isolation `gameDir`;
3. For Yggdrasil accounts, ensures `authlib-injector.jar` is cached and metadata is prefetched;
4. Spawns game and optionally minimizes/hides main window based on `post_launch` setting (restoring window on `game://exit` when `HideUntilExit`).

- [ ] **Step 2: Register all commands in `src-tauri/src/lib.rs` and run full Rust verification**

Run:
- `cargo test --manifest-path src-tauri/Cargo.toml` -> Expected: PASS (all backend unit & mock integration tests pass)
- `cargo check --manifest-path src-tauri/Cargo.toml` -> Expected: PASS with 0 errors.

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/commands src-tauri/src/lib.rs
git commit -m "feat(ipc): wire AppState and Tauri commands for auth, versions, Java, launch, and themes"
```

---

### Task 10: Frontend Shell, Custom TitleBar, Theme Studio & Settings Page

**Files:**
- Create: `src/types/launcher.ts`
- Create: `src/api/tauri.ts`
- Create: `src/store/appStore.tsx`
- Modify: `src/styles/theme.css`
- Create: `src/components/TitleBar.tsx`
- Create: `src/components/Sidebar.tsx`
- Create: `src/pages/ThemePage.tsx`
- Create: `src/pages/SettingsPage.tsx`
- Create: `src/pages/ThemePage.test.tsx`

**Interfaces:**
- Consumes: Tauri IPC commands from Task 9 (`@tauri-apps/api/core`, `@tauri-apps/api/event`, `@tauri-apps/api/window`, `@tauri-apps/plugin-dialog`)
- Produces:
  - `applyThemeToDocument(theme: ThemeConfig): void` (sets `:root` CSS custom properties `--accent`, `--accent-soft`, `--surface-alpha`, `--bg-blur`, `--bg-dim`, `data-theme="dark"|"light"`).
  - `THEME_PRESETS` (4 curated presets: `深邃暗夜`, `晨光浅白`, `极光翠绿`, `落日余晖`).
  - `AppProvider` & `useAppStore()` hook exposing config, accounts, localVersions, javas, hostMemory, downloadTasks, gameLogs, runningGames, toast notifications, and refresh/save actions.
  - Complete `TitleBar`, `Sidebar`, `ThemePage` (presets, mode switch, color picker + hex input, wallpaper picker/clear via `convertFileSrc`, blur/dim/surface alpha sliders with live preview), and `SettingsPage` (`.minecraft` dir picker, auto Java scan + manual `javaw.exe` picker, auto/manual `-Xms`/`-Xmx` sliders with host RAM bar, global version isolation toggle, BMCLAPI/Official mirror toggle + concurrency slider 8–64, post-launch behavior, Microsoft Client ID + OAuth mode selector + optional Redirect URI + Mojang `aka.ms/mce-reviewappid` allowlist guidance).

- [ ] **Step 1: Write failing frontend tests for Theme Engine & Settings form state**

In `src/pages/ThemePage.test.tsx`:
- `applyThemeToDocument_sets_css_variables_and_dark_light_mode`: verifies selecting `极光翠绿` or custom hex `#e11d48` with `bgBlur: 14` sets `--accent`, `--bg-blur: 14px`, and `data-theme`.
- `theme_page_updates_preset_and_persists_theme`: renders `ThemePage` with mocked store, clicks `落日余晖` preset and adjusts blur slider, asserts `updateTheme` is called with expected config.

- [ ] **Step 2: Run tests to verify failure**

Run: `npx vitest run src/pages/ThemePage.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement `types/launcher.ts`, `api/tauri.ts`, `store/appStore.tsx`, `styles/theme.css`, `TitleBar.tsx`, `Sidebar.tsx`, `ThemePage.tsx`, and `SettingsPage.tsx`**

Follow clean visual polish: glassmorphic cards over the live background layer, crisp Chinese UI copy, clear active nav indicator, responsive layout down to `920x600`, zero inline browser alerts.

- [ ] **Step 4: Run tests to verify pass**

Run: `npx vitest run`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src
git commit -m "feat(ui): build app shell, custom titlebar, theme studio, and settings page"
```

---

### Task 11: Accounts, Download Center, Instances, Home, Live Drawers & End-to-End Build Verification

**Files:**
- Create: `src/pages/AccountsPage.tsx`
- Create: `src/pages/DownloadPage.tsx`
- Create: `src/pages/InstancesPage.tsx`
- Create: `src/pages/HomePage.tsx`
- Create: `src/components/DownloadDrawer.tsx`
- Create: `src/components/ConsoleDrawer.tsx`
- Modify: `src/App.tsx`
- Create: `src/pages/DownloadPage.test.tsx`

**Interfaces:**
- Consumes: `useAppStore()`, `src/api/tauri.ts`, `src/types/launcher.ts`
- Produces: Complete end-to-end launcher UI connecting every feature in the spec:
  - `AccountsPage`: 3 tabs/sections — **正版（微软）** (supports Device Code modal with copyable code + open browser link, or Auth Code PKCE one-click browser login; warns clearly if Client ID is unset with quick jump to Settings), **离线** (username input + instant UUID preview), **第三方外置登录** (server URL with ALI auto-discovery, email/password, multi-character picker modal). Active account switch & delete.
  - `DownloadPage`: Filterable Vanilla version list (Release / Snapshot / Old + search), clicking a version opens the **Install Modal** allowing pure Vanilla or attaching Fabric / Forge / NeoForge (loads compatible loader versions dynamically) + custom version folder name validation + one-click start download.
  - `InstancesPage`: Cards for all local `.minecraft/versions/` entries showing MC version & loader badge, effective isolation badge, Java match status (highlighting mismatch warnings clearly), per-version Settings modal (isolation override `跟随全局/开启/关闭`, Java override, memory override, custom JVM args), "打开版本目录 / mods 目录", launch button, and delete version with confirmation.
  - `HomePage`: Hero launch view showing active account card, selected version dropdown, matched Java & memory summary, big primary **启动游戏** button (switches to running state / open console when active), and quick jump cards.
  - `DownloadDrawer`: Floating/slide-out active download tasks panel with stage label, file count (`x / y`), progress bar, real-time speed (`MB/s`), and cancel button.
  - `ConsoleDrawer`: Slide-out live game log viewer with `INFO`/`WARN`/`ERROR` color coding, search filter, auto-scroll toggle, copy all logs, crash banner on non-zero exit, and force-kill button.

- [ ] **Step 1: Write failing tests for Download Center wizard and Accounts flows**

In `src/pages/DownloadPage.test.tsx`:
- `download_page_filters_releases_and_submits_fabric_install`: renders `DownloadPage` with mocked remote versions and loader versions, selects `1.21.4`, switches loader tab to `Fabric`, selects `0.16.10`, verifies default name `1.21.4-Fabric-0.16.10`, clicks install, asserts `installGameVersion` IPC is invoked with exact payload.
- `download_page_rejects_invalid_version_name_before_invoking_ipc`: enters `../bad:name`, asserts inline validation error is shown and `installGameVersion` is NOT called.

- [ ] **Step 2: Run tests to verify failure**

Run: `npx vitest run src/pages/DownloadPage.test.tsx`
Expected: FAIL.

- [ ] **Step 3: Implement `AccountsPage`, `DownloadPage`, `InstancesPage`, `HomePage`, `DownloadDrawer`, `ConsoleDrawer`, and wire routes in `App.tsx`**

- [ ] **Step 4: Run full automated test suites & full production Tauri build check**

Run:
- `npx vitest run` -> Expected: PASS (all frontend tests)
- `npm run build` -> Expected: PASS (clean TypeScript typecheck + Vite production bundle)
- `cargo test --manifest-path src-tauri/Cargo.toml` -> Expected: PASS (all Rust unit & mock integration tests)
- `cargo build --manifest-path src-tauri/Cargo.toml` -> Expected: PASS (compiles full Windows Tauri binary cleanly with MSVC)

- [ ] **Step 5: Commit**

```bash
git add src
git commit -m "feat(ui): complete accounts, download center, instances, home, and live drawers"
```
