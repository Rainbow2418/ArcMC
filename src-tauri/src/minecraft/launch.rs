use crate::config::models::{AccountKind, AccountMeta, IsolationMode, LaunchOptions};
use crate::crash::CrashAnalysis;
use crate::error::LauncherError;
use crate::minecraft::manifest::{
    maven_coord_to_relative_path, ArgEntry, ArgValue, ResolvedVersion,
};
use crate::minecraft::rules::{evaluate_rules, RuleContext};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct AuthlibInjection {
    pub jar_path: PathBuf,
    pub api_url: String,
    pub prefetched_base64: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LaunchBuildInput {
    pub mc_root: PathBuf,
    pub version: ResolvedVersion,
    pub account: AccountMeta,
    pub access_token: String,
    pub java_path: PathBuf,
    pub global_isolation: bool,
    pub isolation_override: IsolationMode,
    pub min_memory_mb: u64,
    pub max_memory_mb: u64,
    pub extra_jvm_args: Vec<String>,
    pub authlib: Option<AuthlibInjection>,
    pub launch_options: LaunchOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSpec {
    pub java_path: PathBuf,
    pub game_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub jvm_args: Vec<String>,
    pub main_class: String,
    pub game_args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default)]
    pub custom_window_title: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GameExitDetails {
    pub event: GameExitEvent,
    pub game_dir: PathBuf,
    pub started_at: SystemTime,
    pub tail_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLogEvent {
    pub instance_id: String,
    pub stream: String,
    pub line: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameExitEvent {
    pub instance_id: String,
    pub exit_code: Option<i32>,
    pub crashed: bool,
    #[serde(default)]
    pub crash_report: Option<CrashAnalysis>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningInstanceInfo {
    pub instance_id: String,
    pub version_id: String,
    pub account_name: String,
    pub pid: u32,
}

pub fn resolve_game_dir(
    mc_root: &Path,
    version_id: &str,
    global_isolation: bool,
    override_mode: IsolationMode,
) -> PathBuf {
    let isolated = match override_mode {
        IsolationMode::Inherit => global_isolation,
        IsolationMode::Isolated => true,
        IsolationMode::Shared => false,
    };
    if isolated {
        mc_root.join("versions").join(version_id)
    } else {
        mc_root.to_path_buf()
    }
}

pub fn extract_native_jar(
    jar_path: &Path,
    dest_dir: &Path,
    excludes: &[String],
) -> Result<(), LauncherError> {
    if !jar_path.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dest_dir)?;
    let file = std::fs::File::open(jar_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let name = enclosed.to_string_lossy().replace('\\', "/");
        if name.starts_with("META-INF/")
            || excludes.iter().any(|ex| name.starts_with(ex.as_str()))
        {
            continue;
        }
        let out_path = dest_dir.join(&enclosed);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out_file = std::fs::File::create(&out_path)?;
        std::io::copy(&mut entry, &mut out_file)?;
    }
    Ok(())
}

pub fn decode_log_line(raw: &[u8]) -> String {
    let trimmed = raw
        .strip_suffix(b"\r\n")
        .or_else(|| raw.strip_suffix(b"\n"))
        .unwrap_or(raw);
    String::from_utf8_lossy(trimmed).into_owned()
}

pub fn split_jvm_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if q == '"' && c == '\\' && matches!(chars.peek(), Some('"')) {
                    if let Some(escaped) = chars.next() {
                        current.push(escaped);
                    }
                } else {
                    current.push(c);
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                } else if c.is_whitespace() {
                    if !current.is_empty() {
                        args.push(std::mem::take(&mut current));
                    }
                } else {
                    current.push(c);
                }
            }
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

pub fn is_mc_at_least(mc_version: &str, target_major: u32, target_minor: u32) -> bool {
    let parts: Vec<u32> = mc_version
        .split(|c: char| c == '.' || c == '-' || c == '_')
        .take(3)
        .filter_map(|s| s.parse::<u32>().ok())
        .collect();
    if parts.len() >= 2 {
        let maj = parts[0];
        let min = parts[1];
        return (maj, min) >= (target_major, target_minor);
    }
    // Modern snapshot format e.g. 24w14a (23w14a+ corresponds to 1.20+)
    if let Some((yr_str, _)) = mc_version.split_once('w') {
        if let Ok(yr) = yr_str.parse::<u32>() {
            return target_major == 1 && target_minor <= 20 && yr >= 23;
        }
    }
    false
}

fn parse_server_host_port(raw: &str) -> Option<(String, Option<u16>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((host, after)) = rest.split_once(']') {
            let port = after
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok());
            return Some((host.to_string(), port));
        }
    }
    if trimmed.matches(':').count() == 1 {
        if let Some((host, port_str)) = trimmed.split_once(':') {
            if let Ok(port) = port_str.parse::<u16>() {
                return Some((host.to_string(), Some(port)));
            }
        }
    }
    Some((trimmed.to_string(), None))
}

fn strip_flag_with_value(args: &mut Vec<String>, flag: &str) {
    let mut out = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for arg in args.drain(..) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == flag {
            skip_next = true;
            continue;
        }
        out.push(arg);
    }
    *args = out;
}

fn expand_arg_entries(entries: &[ArgEntry], ctx: &RuleContext) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            ArgEntry::Simple(s) => out.push(s.clone()),
            ArgEntry::Ruled { rules, value } => {
                if evaluate_rules(rules, ctx) {
                    match value {
                        ArgValue::Single(s) => out.push(s.clone()),
                        ArgValue::Multiple(list) => out.extend(list.iter().cloned()),
                    }
                }
            }
        }
    }
    out
}

fn substitute_placeholders(raw: &str, vars: &HashMap<&str, String>) -> String {
    let mut result = raw.to_string();
    for (k, v) in vars {
        let pat = format!("${{{k}}}");
        if result.contains(&pat) {
            result = result.replace(&pat, v);
        }
    }
    result
}

pub fn build_launch_spec(input: LaunchBuildInput) -> Result<LaunchSpec, LauncherError> {
    let ctx = RuleContext::windows_x64();
    let game_dir = resolve_game_dir(
        &input.mc_root,
        &input.version.id,
        input.global_isolation,
        input.isolation_override,
    );
    let natives_dir = input
        .mc_root
        .join("versions")
        .join(&input.version.id)
        .join("natives");
    let libraries_dir = input.mc_root.join("libraries");
    let assets_dir = input.mc_root.join("assets");

    std::fs::create_dir_all(&natives_dir)?;

    let mut cp_entries: Vec<String> = Vec::new();
    let mut seen_cp: HashSet<String> = HashSet::new();

    for lib in &input.version.libraries {
        if let Some(rules) = &lib.rules {
            if !evaluate_rules(rules, &ctx) {
                continue;
            }
        }

        // Extract Windows natives if declared
        if let Some(natives) = &lib.natives {
            if let Some(classifier_tpl) = natives.get("windows") {
                let classifier = classifier_tpl.replace("${arch}", "64");
                let native_rel = lib
                    .downloads
                    .as_ref()
                    .and_then(|d| d.classifiers.get(&classifier))
                    .and_then(|f| f.path.clone())
                    .or_else(|| {
                        maven_coord_to_relative_path(&format!("{}:{classifier}", lib.name)).ok()
                    });
                if let Some(rel) = native_rel {
                    let native_jar = libraries_dir.join(rel);
                    let excludes = lib
                        .extract
                        .as_ref()
                        .map(|e| e.exclude.as_slice())
                        .unwrap_or(&[]);
                    extract_native_jar(&native_jar, &natives_dir, excludes)?;
                }
            }
        }

        // Add artifact jar to classpath
        let has_artifact = lib
            .downloads
            .as_ref()
            .map(|d| d.artifact.is_some())
            .unwrap_or(lib.natives.is_none());
        if has_artifact {
            let rel = lib
                .downloads
                .as_ref()
                .and_then(|d| d.artifact.as_ref())
                .and_then(|a| a.path.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or(maven_coord_to_relative_path(&lib.name)?);
            let jar_path = libraries_dir.join(rel);
            let jar_str = jar_path.to_string_lossy().to_string();
            if seen_cp.insert(jar_str.to_ascii_lowercase()) {
                cp_entries.push(jar_str);
            }
        }
    }

    let client_jar = input
        .mc_root
        .join("versions")
        .join(&input.version.jar_id)
        .join(format!("{}.jar", input.version.jar_id));
    if client_jar.exists() {
        let s = client_jar.to_string_lossy().to_string();
        if seen_cp.insert(s.to_ascii_lowercase()) {
            cp_entries.push(s);
        }
    }

    let classpath = cp_entries.join(";");
    let uuid_nodash: String = input
        .account
        .uuid
        .chars()
        .filter(|c| *c != '-')
        .collect();
    let user_type = match input.account.kind {
        AccountKind::Official => "msa",
        AccountKind::Offline | AccountKind::Yggdrasil => "mojang",
    };

    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", input.account.username.clone());
    vars.insert("version_name", input.version.id.clone());
    vars.insert("game_directory", game_dir.to_string_lossy().to_string());
    vars.insert("assets_root", assets_dir.to_string_lossy().to_string());
    vars.insert(
        "game_assets",
        assets_dir
            .join("virtual")
            .join("legacy")
            .to_string_lossy()
            .to_string(),
    );
    vars.insert("assets_index_name", input.version.assets_id.clone());
    vars.insert("auth_uuid", uuid_nodash);
    vars.insert("auth_access_token", input.access_token.clone());
    vars.insert("auth_session", input.access_token.clone());
    vars.insert("clientid", "0".into());
    vars.insert("auth_xuid", "0".into());
    vars.insert("user_type", user_type.into());
    vars.insert("user_properties", "{}".into());
    vars.insert("version_type", input.version.version_type.clone());
    vars.insert(
        "natives_directory",
        natives_dir.to_string_lossy().to_string(),
    );
    let custom_window_title = input
        .launch_options
        .custom_window_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    vars.insert(
        "launcher_name",
        custom_window_title
            .clone()
            .unwrap_or_else(|| "ArcMC".into()),
    );
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    vars.insert("classpath", classpath);
    vars.insert("classpath_separator", ";".into());
    vars.insert(
        "library_directory",
        libraries_dir.to_string_lossy().to_string(),
    );

    let mut jvm_args: Vec<String> = Vec::new();
    let min_mb = input.min_memory_mb.max(256);
    let max_mb = input.max_memory_mb.max(min_mb);
    jvm_args.push(format!("-Xms{min_mb}M"));
    jvm_args.push(format!("-Xmx{max_mb}M"));

    if let Some(authlib) = &input.authlib {
        jvm_args.push(format!(
            "-javaagent:{}={}",
            authlib.jar_path.to_string_lossy(),
            authlib.api_url
        ));
        if let Some(b64) = &authlib.prefetched_base64 {
            jvm_args.push(format!("-Dauthlibinjector.yggdrasil.prefetched={b64}"));
        }
    }

    for extra in &input.extra_jvm_args {
        if !extra.trim().is_empty() {
            jvm_args.push(extra.clone());
        }
    }

    if let Some(title) = &custom_window_title {
        jvm_args.push(format!("-DmcLauncher.windowTitle={title}"));
    }

    if let Some(log_client) = input
        .version
        .logging
        .as_ref()
        .and_then(|l| l.client.as_ref())
    {
        let log_path = assets_dir
            .join("log_configs")
            .join(&log_client.file.id);
        if log_path.exists() {
            jvm_args.push(
                log_client
                    .argument
                    .replace("${path}", &log_path.to_string_lossy()),
            );
        }
    }

    let mut raw_jvm = expand_arg_entries(&input.version.arguments.jvm, &ctx);
    let has_lib_path = raw_jvm
        .iter()
        .any(|a| a.contains("-Djava.library.path="));
    if !has_lib_path {
        raw_jvm.push("-Djava.library.path=${natives_directory}".into());
    }
    let has_cp = raw_jvm
        .iter()
        .any(|a| a == "-cp" || a == "-classpath" || a.contains("${classpath}"));
    if !has_cp {
        raw_jvm.push("-cp".into());
        raw_jvm.push("${classpath}".into());
    }
    for a in raw_jvm {
        jvm_args.push(substitute_placeholders(&a, &vars));
    }

    let mut raw_game: Vec<String> = Vec::new();
    if let Some(legacy) = &input.version.minecraft_arguments {
        raw_game.extend(legacy.split_whitespace().map(|s| s.to_string()));
    }
    if !input.version.arguments.game.is_empty() {
        raw_game.extend(expand_arg_entries(&input.version.arguments.game, &ctx));
    }
    let mut game_args: Vec<String> = raw_game
        .iter()
        .map(|a| substitute_placeholders(a, &vars))
        .collect();

    if input.launch_options.fullscreen {
        strip_flag_with_value(&mut game_args, "--width");
        strip_flag_with_value(&mut game_args, "--height");
        if !game_args.iter().any(|a| a == "--fullscreen") {
            game_args.push("--fullscreen".into());
        }
    } else if let (Some(w), Some(h)) = (
        input.launch_options.window_width,
        input.launch_options.window_height,
    ) {
        if w >= 320 && h >= 200 {
            strip_flag_with_value(&mut game_args, "--width");
            strip_flag_with_value(&mut game_args, "--height");
            game_args.push("--width".into());
            game_args.push(w.to_string());
            game_args.push("--height".into());
            game_args.push(h.to_string());
        }
    }

    if let Some(raw_server) = input.launch_options.server_address.as_deref() {
        if let Some((host, port_opt)) = parse_server_host_port(raw_server) {
            if is_mc_at_least(&input.version.mc_version, 1, 20) {
                let target = match port_opt {
                    Some(p) if host.contains(':') => format!("[{host}]:{p}"),
                    Some(p) => format!("{host}:{p}"),
                    None => host,
                };
                game_args.push("--quickPlayMultiplayer".into());
                game_args.push(target);
            } else {
                game_args.push("--server".into());
                game_args.push(host);
                if let Some(p) = port_opt {
                    game_args.push("--port".into());
                    game_args.push(p.to_string());
                }
            }
        }
    }

    let mut env = HashMap::new();
    if input.launch_options.prefer_dedicated_gpu {
        env.insert("SHIM_MCCOMPAT".to_string(), "0x800000001".to_string());
        env.insert("__NV_PRIME_RENDER_OFFLOAD".to_string(), "1".to_string());
        env.insert("DRI_PRIME".to_string(), "1".to_string());
    }
    for (k, v) in &input.launch_options.custom_env {
        let key = k.trim();
        if !key.is_empty() {
            env.insert(key.to_string(), v.clone());
        }
    }

    Ok(LaunchSpec {
        java_path: input.java_path,
        game_dir,
        natives_dir,
        jvm_args,
        main_class: input.version.main_class,
        game_args,
        env,
        custom_window_title,
    })
}

#[cfg(windows)]
fn apply_window_title_for_pid(target_pid: u32, title: &str) {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, SetWindowTextW,
    };

    struct TitleCtx {
        pid: u32,
        wide: Vec<u16>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &*(lparam as *const TitleCtx);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut win_pid);
        if win_pid == ctx.pid && IsWindowVisible(hwnd) != 0 {
            let cur_len = GetWindowTextLengthW(hwnd);
            let mut buf = vec![0u16; (cur_len.max(0) as usize) + 1];
            let read = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
            let expected_no_nul = &ctx.wide[..ctx.wide.len().saturating_sub(1)];
            if &buf[..read] != expected_no_nul {
                SetWindowTextW(hwnd, ctx.wide.as_ptr());
            }
        }
        1
    }

    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let ctx = TitleCtx {
        pid: target_pid,
        wide,
    };
    unsafe {
        EnumWindows(Some(enum_proc), &ctx as *const TitleCtx as LPARAM);
    }
}

#[cfg(not(windows))]
fn apply_window_title_for_pid(_target_pid: u32, _title: &str) {}

#[derive(Default, Clone)]
pub struct ProcessManager {
    running: Arc<Mutex<HashMap<String, (RunningInstanceInfo, tokio::sync::oneshot::Sender<()>)>>>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list_running(&self) -> Vec<RunningInstanceInfo> {
        self.running
            .lock()
            .map(|m| m.values().map(|(info, _)| info.clone()).collect())
            .unwrap_or_default()
    }

    pub fn kill_game(&self, instance_id: &str) -> Result<(), LauncherError> {
        let mut guard = self
            .running
            .lock()
            .map_err(|_| LauncherError::Internal("进程锁异常".into()))?;
        if let Some((_, killer)) = guard.remove(instance_id) {
            let _ = killer.send(());
            Ok(())
        } else {
            Err(LauncherError::Launch(format!(
                "未找到正在运行的实例: {instance_id}"
            )))
        }
    }

    pub async fn spawn_game<FL, FE>(
        &self,
        spec: LaunchSpec,
        version_id: String,
        account_name: String,
        on_log: FL,
        on_exit: FE,
    ) -> Result<RunningInstanceInfo, LauncherError>
    where
        FL: Fn(GameLogEvent) + Send + Sync + 'static,
        FE: Fn(GameExitDetails) + Send + Sync + 'static,
    {
        tokio::fs::create_dir_all(&spec.game_dir).await?;
        let started_at = SystemTime::now();
        let mut cmd = Command::new(&spec.java_path);
        cmd.args(&spec.jvm_args)
            .arg(&spec.main_class)
            .args(&spec.game_args)
            .envs(&spec.env)
            .current_dir(&spec.game_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| LauncherError::Launch(format!("启动 Java 进程失败: {e}")))?;

        let pid = child.id().unwrap_or(0);
        let instance_id = Uuid::new_v4().simple().to_string();
        let info = RunningInstanceInfo {
            instance_id: instance_id.clone(),
            version_id,
            account_name,
            pid,
        };

        let tail_lines: Arc<Mutex<VecDeque<String>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(300)));
        let on_log = Arc::new(on_log);
        let stdout_handle = child.stdout.take().map(|stdout| {
            let id = instance_id.clone();
            let cb = Arc::clone(&on_log);
            let ring = Arc::clone(&tail_lines);
            tokio::spawn(async move {
                let mut reader = BufReader::new(stdout);
                let mut buf = Vec::new();
                while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let line = decode_log_line(&buf);
                    buf.clear();
                    if let Ok(mut guard) = ring.lock() {
                        if guard.len() >= 300 {
                            guard.pop_front();
                        }
                        guard.push_back(line.clone());
                    }
                    cb(GameLogEvent {
                        instance_id: id.clone(),
                        stream: "stdout".into(),
                        line,
                        timestamp: Local::now().format("%H:%M:%S").to_string(),
                    });
                }
            })
        });
        let stderr_handle = child.stderr.take().map(|stderr| {
            let id = instance_id.clone();
            let cb = Arc::clone(&on_log);
            let ring = Arc::clone(&tail_lines);
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut buf = Vec::new();
                while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let line = decode_log_line(&buf);
                    buf.clear();
                    if let Ok(mut guard) = ring.lock() {
                        if guard.len() >= 300 {
                            guard.pop_front();
                        }
                        guard.push_back(line.clone());
                    }
                    cb(GameLogEvent {
                        instance_id: id.clone(),
                        stream: "stderr".into(),
                        line,
                        timestamp: Local::now().format("%H:%M:%S").to_string(),
                    });
                }
            })
        });

        let title_cancel = CancellationToken::new();
        if let Some(title) = spec.custom_window_title.clone() {
            if pid > 0 {
                let cancel_clone = title_cancel.clone();
                tokio::spawn(async move {
                    let mut interval = tokio::time::interval(Duration::from_millis(1500));
                    loop {
                        tokio::select! {
                            _ = cancel_clone.cancelled() => break,
                            _ = interval.tick() => {
                                let t = title.clone();
                                let _ = tokio::task::spawn_blocking(move || {
                                    apply_window_title_for_pid(pid, &t);
                                }).await;
                            }
                        }
                    }
                });
            }
        }

        let (kill_tx, mut kill_rx) = tokio::sync::oneshot::channel::<()>();
        {
            let mut guard = self
                .running
                .lock()
                .map_err(|_| LauncherError::Internal("进程锁异常".into()))?;
            guard.insert(instance_id.clone(), (info.clone(), kill_tx));
        }

        let running_map = Arc::clone(&self.running);
        let watch_id = instance_id.clone();
        let game_dir = spec.game_dir.clone();
        tokio::spawn(async move {
            let exit_code = tokio::select! {
                _ = &mut kill_rx => {
                    let _ = child.kill().await;
                    let _ = child.wait().await;
                    None
                }
                status = child.wait() => {
                    status.ok().and_then(|s| s.code())
                }
            };
            title_cancel.cancel();
            // Drain stdout/stderr reader tasks briefly so final crash lines are captured
            if let Some(h) = stdout_handle {
                let _ = tokio::time::timeout(Duration::from_millis(500), h).await;
            }
            if let Some(h) = stderr_handle {
                let _ = tokio::time::timeout(Duration::from_millis(500), h).await;
            }
            if let Ok(mut guard) = running_map.lock() {
                guard.remove(&watch_id);
            }
            let crashed = matches!(exit_code, Some(c) if c != 0);
            let lines = tail_lines
                .lock()
                .map(|g| g.iter().cloned().collect())
                .unwrap_or_default();
            on_exit(GameExitDetails {
                event: GameExitEvent {
                    instance_id: watch_id,
                    exit_code,
                    crashed,
                    crash_report: None,
                },
                game_dir,
                started_at,
                tail_lines: lines,
            });
        });

        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::models::AccountKind;
    use crate::minecraft::manifest::{ArgEntry, Arguments, Library};
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn resolve_game_dir_respects_global_and_per_version_overrides() {
        let root = PathBuf::from(r"C:\mc");
        let isolated = root.join("versions").join("1.21.4");

        assert_eq!(
            resolve_game_dir(&root, "1.21.4", true, IsolationMode::Inherit),
            isolated
        );
        assert_eq!(
            resolve_game_dir(&root, "1.21.4", false, IsolationMode::Inherit),
            root
        );
        assert_eq!(
            resolve_game_dir(&root, "1.21.4", false, IsolationMode::Isolated),
            isolated
        );
        assert_eq!(
            resolve_game_dir(&root, "1.21.4", true, IsolationMode::Isolated),
            isolated
        );
        assert_eq!(
            resolve_game_dir(&root, "1.21.4", true, IsolationMode::Shared),
            root
        );
        assert_eq!(
            resolve_game_dir(&root, "1.21.4", false, IsolationMode::Shared),
            root
        );
    }

    #[test]
    fn build_launch_spec_handles_modern_and_legacy_args_with_spaces_and_unicode() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().join("测试 用户").join(".minecraft");
        std::fs::create_dir_all(mc_root.join("versions").join("1.21.4")).unwrap();
        std::fs::write(mc_root.join("versions/1.21.4/1.21.4.jar"), b"jar").unwrap();

        let version = ResolvedVersion {
            id: "1.21.4".into(),
            jar_id: "1.21.4".into(),
            mc_version: "1.21.4".into(),
            main_class: "net.minecraft.client.main.Main".into(),
            version_type: "release".into(),
            assets_id: "19".into(),
            asset_index: None,
            java_major: 21,
            minecraft_arguments: None,
            arguments: Arguments {
                jvm: vec![
                    ArgEntry::Simple("-Djava.library.path=${natives_directory}".into()),
                    ArgEntry::Simple("-cp".into()),
                    ArgEntry::Simple("${classpath}".into()),
                ],
                game: vec![
                    ArgEntry::Simple("--username".into()),
                    ArgEntry::Simple("${auth_player_name}".into()),
                    ArgEntry::Simple("--gameDir".into()),
                    ArgEntry::Simple("${game_directory}".into()),
                    ArgEntry::Simple("--uuid".into()),
                    ArgEntry::Simple("${auth_uuid}".into()),
                    ArgEntry::Simple("--accessToken".into()),
                    ArgEntry::Simple("${auth_access_token}".into()),
                ],
            },
            libraries: vec![Library {
                name: "com.example:foo:1.0".into(),
                url: None,
                downloads: None,
                rules: None,
                natives: None,
                extract: None,
            }],
            logging: None,
        };

        let spec = build_launch_spec(LaunchBuildInput {
            mc_root: mc_root.clone(),
            version,
            account: AccountMeta {
                id: "offline:1".into(),
                kind: AccountKind::Offline,
                username: "Steve".into(),
                uuid: "00000000-0000-3000-8000-000000000000".into(),
                avatar_url: None,
                yggdrasil_api_url: None,
                yggdrasil_server_name: None,
                custom_skin_path: None,
                custom_skin_slim: None,
            },
            access_token: "0".into(),
            java_path: PathBuf::from(r"C:\Program Files\Eclipse Adoptium\jdk-21\bin\javaw.exe"),
            global_isolation: true,
            isolation_override: IsolationMode::Inherit,
            min_memory_mb: 1024,
            max_memory_mb: 4096,
            extra_jvm_args: vec!["-XX:+UseG1GC".into()],
            authlib: None,
            launch_options: LaunchOptions::default(),
        })
        .unwrap();

        assert!(spec.jvm_args.contains(&"-Xms1024M".to_string()));
        assert!(spec.jvm_args.contains(&"-Xmx4096M".to_string()));
        assert!(spec.jvm_args.contains(&"-XX:+UseG1GC".to_string()));
        let gdir_pos = spec.game_args.iter().position(|a| a == "--gameDir").unwrap();
        assert_eq!(
            spec.game_args[gdir_pos + 1],
            mc_root.join("versions").join("1.21.4").to_string_lossy()
        );
        for arg in spec.jvm_args.iter().chain(spec.game_args.iter()) {
            assert!(!arg.contains("${"), "unreplaced placeholder found: {arg}");
        }
    }

    #[test]
    fn build_launch_spec_injects_authlib_agent_for_yggdrasil_accounts() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().to_path_buf();
        std::fs::create_dir_all(mc_root.join("versions/1.20.1")).unwrap();
        std::fs::write(mc_root.join("versions/1.20.1/1.20.1.jar"), b"jar").unwrap();

        let version = ResolvedVersion {
            id: "1.20.1".into(),
            jar_id: "1.20.1".into(),
            mc_version: "1.20.1".into(),
            main_class: "net.minecraft.client.main.Main".into(),
            version_type: "release".into(),
            assets_id: "5".into(),
            asset_index: None,
            java_major: 17,
            minecraft_arguments: Some("--username ${auth_player_name}".into()),
            arguments: Arguments::default(),
            libraries: vec![],
            logging: None,
        };

        let spec = build_launch_spec(LaunchBuildInput {
            mc_root,
            version,
            account: AccountMeta {
                id: "ygg:1".into(),
                kind: AccountKind::Yggdrasil,
                username: "Alice".into(),
                uuid: "11111111-1111-1111-1111-111111111111".into(),
                avatar_url: None,
                yggdrasil_api_url: Some("https://littleskin.cn/api/yggdrasil".into()),
                yggdrasil_server_name: Some("LittleSkin".into()),
                custom_skin_path: None,
                custom_skin_slim: None,
            },
            access_token: "ygg-tok".into(),
            java_path: PathBuf::from(r"C:\Java\javaw.exe"),
            global_isolation: true,
            isolation_override: IsolationMode::Inherit,
            min_memory_mb: 1024,
            max_memory_mb: 2048,
            extra_jvm_args: vec![],
            authlib: Some(AuthlibInjection {
                jar_path: PathBuf::from(r"C:\cache\authlib-injector.jar"),
                api_url: "https://littleskin.cn/api/yggdrasil".into(),
                prefetched_base64: Some("eyJtZXRhIjp7fX0=".into()),
            }),
            launch_options: LaunchOptions::default(),
        })
        .unwrap();

        assert!(spec
            .jvm_args
            .iter()
            .any(|a| a == r"-javaagent:C:\cache\authlib-injector.jar=https://littleskin.cn/api/yggdrasil"));
        assert!(spec
            .jvm_args
            .iter()
            .any(|a| a == "-Dauthlibinjector.yggdrasil.prefetched=eyJtZXRhIjp7fX0="));
    }

    #[test]
    fn extracts_natives_skipping_meta_inf_exclusions() {
        let dir = tempdir().unwrap();
        let jar_path = dir.path().join("lwjgl-natives.jar");
        {
            let file = std::fs::File::create(&jar_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("lwjgl.dll", opts).unwrap();
            zw.write_all(b"dll-bytes").unwrap();
            zw.start_file("META-INF/MANIFEST.MF", opts).unwrap();
            zw.write_all(b"Manifest-Version: 1.0").unwrap();
            zw.finish().unwrap();
        }
        let dest = dir.path().join("natives");
        extract_native_jar(&jar_path, &dest, &["META-INF/".into()]).unwrap();
        assert!(dest.join("lwjgl.dll").exists());
        assert!(!dest.join("META-INF/MANIFEST.MF").exists());
    }

    #[test]
    fn legacy_minecraft_args_preserve_cp_natives_and_append_child_args() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().to_path_buf();
        std::fs::create_dir_all(mc_root.join("versions/1.12.2")).unwrap();
        std::fs::write(mc_root.join("versions/1.12.2/1.12.2.jar"), b"jar").unwrap();

        let version = ResolvedVersion {
            id: "1.12.2-Mod".into(),
            jar_id: "1.12.2".into(),
            mc_version: "1.12.2".into(),
            main_class: "net.minecraft.launchwrapper.Launch".into(),
            version_type: "release".into(),
            assets_id: "1.12".into(),
            asset_index: None,
            java_major: 8,
            minecraft_arguments: Some("--username ${auth_player_name} --version ${version_name}".into()),
            arguments: Arguments {
                jvm: vec![ArgEntry::Simple("-DFabricMcEmu=net.minecraft.client.main.Main".into())],
                game: vec![ArgEntry::Simple("--tweakClass".into()), ArgEntry::Simple("foo.Tweak".into())],
            },
            libraries: vec![],
            logging: None,
        };

        let spec = build_launch_spec(LaunchBuildInput {
            mc_root,
            version,
            account: AccountMeta {
                id: "offline:1".into(),
                kind: AccountKind::Offline,
                username: "Steve".into(),
                uuid: "00000000-0000-3000-8000-000000000000".into(),
                avatar_url: None,
                yggdrasil_api_url: None,
                yggdrasil_server_name: None,
                custom_skin_path: None,
                custom_skin_slim: None,
            },
            access_token: "0".into(),
            java_path: PathBuf::from(r"C:\Java\javaw.exe"),
            global_isolation: true,
            isolation_override: IsolationMode::Inherit,
            min_memory_mb: 512,
            max_memory_mb: 1024,
            extra_jvm_args: vec![],
            authlib: None,
            launch_options: LaunchOptions::default(),
        })
        .unwrap();

        assert!(spec.jvm_args.iter().any(|a| a.starts_with("-Djava.library.path=")));
        assert!(spec.jvm_args.iter().any(|a| a == "-cp"));
        assert!(spec.game_args.contains(&"--username".to_string()));
        assert!(spec.game_args.contains(&"Steve".to_string()));
        assert!(spec.game_args.contains(&"--tweakClass".to_string()));
    }

    #[test]
    fn decode_log_bytes_survives_non_utf8_gbk_bytes() {
        // Non-UTF-8 bytes (e.g., GBK "错误") must not fail or abort log decoding
        let gbk_bytes = b"ERROR: \xb4\xed\xce\xf3 occurred\r\n";
        let decoded = decode_log_line(gbk_bytes);
        assert!(decoded.contains("ERROR:"));
        assert!(decoded.contains("occurred"));
        assert!(!decoded.ends_with('\n'));
    }

    #[test]
    fn split_jvm_args_preserves_quoted_spaces() {
        let parsed = split_jvm_args(r#"-XX:+UseG1GC -Dfoo="bar baz" -Dpath='C:\My Dir'"#);
        assert_eq!(
            parsed,
            vec![
                "-XX:+UseG1GC".to_string(),
                "-Dfoo=bar baz".to_string(),
                r"-Dpath=C:\My Dir".to_string()
            ]
        );
    }

    #[test]
    fn build_launch_spec_applies_window_fullscreen_and_deduplicates_dimensions() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().to_path_buf();
        std::fs::create_dir_all(mc_root.join("versions/1.21.4")).unwrap();
        std::fs::write(mc_root.join("versions/1.21.4/1.21.4.jar"), b"jar").unwrap();

        let make_version = || ResolvedVersion {
            id: "1.21.4".into(),
            jar_id: "1.21.4".into(),
            mc_version: "1.21.4".into(),
            main_class: "net.minecraft.client.main.Main".into(),
            version_type: "release".into(),
            assets_id: "19".into(),
            asset_index: None,
            java_major: 21,
            minecraft_arguments: None,
            arguments: Arguments {
                jvm: vec![],
                game: vec![
                    ArgEntry::Simple("--width".into()),
                    ArgEntry::Simple("854".into()),
                    ArgEntry::Simple("--height".into()),
                    ArgEntry::Simple("480".into()),
                ],
            },
            libraries: vec![],
            logging: None,
        };
        let make_account = || AccountMeta {
            id: "offline:1".into(),
            kind: AccountKind::Offline,
            username: "Steve".into(),
            uuid: "00000000-0000-3000-8000-000000000000".into(),
            avatar_url: None,
            yggdrasil_api_url: None,
            yggdrasil_server_name: None,
            custom_skin_path: None,
            custom_skin_slim: None,
        };

        let fs_spec = build_launch_spec(LaunchBuildInput {
            mc_root: mc_root.clone(),
            version: make_version(),
            account: make_account(),
            access_token: "0".into(),
            java_path: PathBuf::from(r"C:\Java\javaw.exe"),
            global_isolation: true,
            isolation_override: IsolationMode::Inherit,
            min_memory_mb: 1024,
            max_memory_mb: 2048,
            extra_jvm_args: vec![],
            authlib: None,
            launch_options: LaunchOptions {
                window_width: Some(1600),
                window_height: Some(900),
                fullscreen: true,
                ..LaunchOptions::default()
            },
        })
        .unwrap();
        assert!(fs_spec.game_args.contains(&"--fullscreen".to_string()));
        assert!(!fs_spec.game_args.contains(&"--width".to_string()));
        assert!(!fs_spec.game_args.contains(&"--height".to_string()));

        let win_spec = build_launch_spec(LaunchBuildInput {
            mc_root,
            version: make_version(),
            account: make_account(),
            access_token: "0".into(),
            java_path: PathBuf::from(r"C:\Java\javaw.exe"),
            global_isolation: true,
            isolation_override: IsolationMode::Inherit,
            min_memory_mb: 1024,
            max_memory_mb: 2048,
            extra_jvm_args: vec![],
            authlib: None,
            launch_options: LaunchOptions {
                window_width: Some(1600),
                window_height: Some(900),
                fullscreen: false,
                ..LaunchOptions::default()
            },
        })
        .unwrap();
        assert_eq!(
            win_spec.game_args.iter().filter(|a| *a == "--width").count(),
            1
        );
        let w_idx = win_spec.game_args.iter().position(|a| a == "--width").unwrap();
        assert_eq!(win_spec.game_args[w_idx + 1], "1600");
        let h_idx = win_spec.game_args.iter().position(|a| a == "--height").unwrap();
        assert_eq!(win_spec.game_args[h_idx + 1], "900");
    }

    #[test]
    fn build_launch_spec_handles_quickplay_and_legacy_server_addresses() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().to_path_buf();
        for v in ["1.21.4", "1.19.4"] {
            std::fs::create_dir_all(mc_root.join("versions").join(v)).unwrap();
            std::fs::write(mc_root.join("versions").join(v).join(format!("{v}.jar")), b"jar").unwrap();
        }
        let make_spec = |mc_ver: &str, server: &str| {
            let version = ResolvedVersion {
                id: mc_ver.into(),
                jar_id: mc_ver.into(),
                mc_version: mc_ver.into(),
                main_class: "net.minecraft.client.main.Main".into(),
                version_type: "release".into(),
                assets_id: "19".into(),
                asset_index: None,
                java_major: 21,
                minecraft_arguments: None,
                arguments: Arguments::default(),
                libraries: vec![],
                logging: None,
            };
            build_launch_spec(LaunchBuildInput {
                mc_root: mc_root.clone(),
                version,
                account: AccountMeta {
                    id: "offline:1".into(),
                    kind: AccountKind::Offline,
                    username: "Steve".into(),
                    uuid: "00000000-0000-3000-8000-000000000000".into(),
                    avatar_url: None,
                    yggdrasil_api_url: None,
                    yggdrasil_server_name: None,
                    custom_skin_path: None,
                    custom_skin_slim: None,
                },
                access_token: "0".into(),
                java_path: PathBuf::from(r"C:\Java\javaw.exe"),
                global_isolation: true,
                isolation_override: IsolationMode::Inherit,
                min_memory_mb: 1024,
                max_memory_mb: 2048,
                extra_jvm_args: vec![],
                authlib: None,
                launch_options: LaunchOptions {
                    server_address: Some(server.into()),
                    ..LaunchOptions::default()
                },
            })
            .unwrap()
        };

        let modern = make_spec("1.21.4", " play.example.com:25566 ");
        let qp_idx = modern
            .game_args
            .iter()
            .position(|a| a == "--quickPlayMultiplayer")
            .unwrap();
        assert_eq!(modern.game_args[qp_idx + 1], "play.example.com:25566");

        let legacy_port = make_spec("1.19.4", "play.example.com:25566");
        let s_idx = legacy_port.game_args.iter().position(|a| a == "--server").unwrap();
        assert_eq!(legacy_port.game_args[s_idx + 1], "play.example.com");
        let p_idx = legacy_port.game_args.iter().position(|a| a == "--port").unwrap();
        assert_eq!(legacy_port.game_args[p_idx + 1], "25566");

        let legacy_ipv6 = make_spec("1.19.4", "[::1]:25565");
        let s6 = legacy_ipv6.game_args.iter().position(|a| a == "--server").unwrap();
        assert_eq!(legacy_ipv6.game_args[s6 + 1], "::1");
        let p6 = legacy_ipv6.game_args.iter().position(|a| a == "--port").unwrap();
        assert_eq!(legacy_ipv6.game_args[p6 + 1], "25565");

        let legacy_noport = make_spec("1.19.4", "mc.example.com");
        let sn = legacy_noport.game_args.iter().position(|a| a == "--server").unwrap();
        assert_eq!(legacy_noport.game_args[sn + 1], "mc.example.com");
        assert!(!legacy_noport.game_args.contains(&"--port".to_string()));
    }

    #[test]
    fn build_launch_spec_injects_gpu_env_custom_env_and_custom_title() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path().to_path_buf();
        std::fs::create_dir_all(mc_root.join("versions/1.21.4")).unwrap();
        std::fs::write(mc_root.join("versions/1.21.4/1.21.4.jar"), b"jar").unwrap();

        let mut custom_env = HashMap::new();
        custom_env.insert("DRI_PRIME".to_string(), "2".to_string());
        custom_env.insert("MY_VAR".to_string(), "hello".to_string());

        let version = ResolvedVersion {
            id: "1.21.4".into(),
            jar_id: "1.21.4".into(),
            mc_version: "1.21.4".into(),
            main_class: "net.minecraft.client.main.Main".into(),
            version_type: "release".into(),
            assets_id: "19".into(),
            asset_index: None,
            java_major: 21,
            minecraft_arguments: None,
            arguments: Arguments {
                jvm: vec![ArgEntry::Simple("-Dminecraft.launcher.brand=${launcher_name}".into())],
                game: vec![],
            },
            libraries: vec![],
            logging: None,
        };

        let spec = build_launch_spec(LaunchBuildInput {
            mc_root,
            version,
            account: AccountMeta {
                id: "offline:1".into(),
                kind: AccountKind::Offline,
                username: "Steve".into(),
                uuid: "00000000-0000-3000-8000-000000000000".into(),
                avatar_url: None,
                yggdrasil_api_url: None,
                yggdrasil_server_name: None,
                custom_skin_path: None,
                custom_skin_slim: None,
            },
            access_token: "0".into(),
            java_path: PathBuf::from(r"C:\Java\javaw.exe"),
            global_isolation: true,
            isolation_override: IsolationMode::Inherit,
            min_memory_mb: 1024,
            max_memory_mb: 2048,
            extra_jvm_args: vec![],
            authlib: None,
            launch_options: LaunchOptions {
                custom_window_title: Some("My Custom MC".into()),
                prefer_dedicated_gpu: true,
                custom_env,
                ..LaunchOptions::default()
            },
        })
        .unwrap();

        assert_eq!(spec.env.get("SHIM_MCCOMPAT").map(String::as_str), Some("0x800000001"));
        assert_eq!(spec.env.get("__NV_PRIME_RENDER_OFFLOAD").map(String::as_str), Some("1"));
        assert_eq!(spec.env.get("DRI_PRIME").map(String::as_str), Some("2"));
        assert_eq!(spec.env.get("MY_VAR").map(String::as_str), Some("hello"));
        assert_eq!(spec.custom_window_title.as_deref(), Some("My Custom MC"));
        assert!(spec.jvm_args.contains(&"-Dminecraft.launcher.brand=My Custom MC".to_string()));
        assert!(spec.jvm_args.contains(&"-DmcLauncher.windowTitle=My Custom MC".to_string()));
    }
}
