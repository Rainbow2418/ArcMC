use crate::error::LauncherError;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const TERRACOTTA_VERSION: &str = "0.4.2";
pub const TERRACOTTA_ARCHIVE_NAME: &str = "terracotta-0.4.2-windows-x86_64-pkg.tar.gz";
pub const TERRACOTTA_ARCHIVE_SHA512: &str = "6a98f524d4f00373696517306af8aa50d01d55ce4eadb27e9e4bc2f882707a0b5f20d5d4c33371d1459dcf5bf144ffed9beb414202d9ccf32b11dbbfcf19d650";
pub const TERRACOTTA_EXE_NAME: &str = "terracotta-0.4.2-windows-x86_64.exe";
pub const TERRACOTTA_EXE_SHA512: &str = "6e98d1f2380ed22fb5a2dd4aafce6c773e9cf69100c8bb8e49e7d6983756bdb9a31f80e06bcfbe5a2742144fe806d3d687dec54d8f09d87c659341f99dd9fd80";
pub const VCRUNTIME_DLL_NAME: &str = "VCRUNTIME140.DLL";
pub const VCRUNTIME_DLL_SHA512: &str = "3d4b24061f72c0e957c7b04a0c4098c94c8f1afb4a7e159850b9939c7210d73398be6f27b5ab85073b4e8c999816e7804fef0f6115c39cd061f4aaeb4dcda8cf";

pub const TERRACOTTA_DOWNLOAD_URLS: &[&str] = &[
    "https://gitee.com/burningtnt/Terracotta/releases/download/v0.4.2/terracotta-0.4.2-windows-x86_64-pkg.tar.gz",
    "https://cnb.cool/HMCL-Terracotta/Terracotta/-/releases/download/v0.4.2/terracotta-0.4.2-windows-x86_64-pkg.tar.gz",
    "https://github.com/burningtnt/Terracotta/releases/download/v0.4.2/terracotta-0.4.2-windows-x86_64-pkg.tar.gz",
];

pub const TERRACOTTA_NODE_LIST_URL: &str = "https://terracotta.glavo.site/nodes";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MultiplayerProfile {
    pub name: String,
    pub kind: String,
    pub vendor: Option<String>,
    pub machine_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MultiplayerStatus {
    pub phase: String,
    pub installed: bool,
    pub version: String,
    pub room_code: Option<String>,
    pub local_url: Option<String>,
    pub difficulty: Option<String>,
    pub profiles: Vec<MultiplayerProfile>,
    pub error_message: Option<String>,
    pub download_progress: Option<f64>,
    pub public_node_count: usize,
}

impl MultiplayerStatus {
    pub fn is_active_session_phase(phase: &str) -> bool {
        matches!(
            phase,
            "host_scanning"
                | "host_starting"
                | "host_ok"
                | "guest_connecting"
                | "guest_starting"
                | "guest_ok"
        )
    }

    fn base(phase: &str, installed: bool, public_node_count: usize) -> Self {
        Self {
            phase: phase.to_string(),
            installed,
            version: TERRACOTTA_VERSION.to_string(),
            room_code: None,
            local_url: None,
            difficulty: None,
            profiles: Vec::new(),
            error_message: None,
            download_progress: None,
            public_node_count,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawTerracottaNode {
    url: String,
    region: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawTerracottaProfile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    vendor: Option<String>,
    #[serde(default)]
    machine_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawTerracottaState {
    state: String,
    #[serde(default)]
    room: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    difficulty: Option<String>,
    #[serde(default)]
    profiles: Vec<RawTerracottaProfile>,
    #[serde(default, rename = "type")]
    exception_type: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct PortTransferFile {
    port: u16,
}

fn translate_exception_code(code: Option<i32>) -> String {
    match code {
        Some(0) => "无法连接到房主（Ping 超时），请确认房主未关闭房间或尝试切换中继节点".into(),
        Some(1) => "与房主的连接意外重置，请重新输入联机码加入".into(),
        Some(2) => "访客端组网内核（EasyTier）异常退出，可尝试重新加入或查看联机日志".into(),
        Some(3) => "房主端组网内核（EasyTier）异常退出，请重新开启房间或查看联机日志".into(),
        Some(4) => "与游戏局域网端口的连接中断，请确认房主世界仍处于「对局域网开放」状态".into(),
        Some(5) => "联机协议握手返回异常，请确认双方内核版本兼容后重试".into(),
        Some(other) => format!("联机发生未知异常（错误码 {other}），可查看联机日志排查"),
        None => "联机状态异常，请尝试重置并重新连接".into(),
    }
}

fn translate_difficulty(raw: Option<&str>) -> Option<String> {
    let val = raw?.trim().to_ascii_uppercase();
    let label = match val.as_str() {
        "EASIEST" => "极佳（直连 P2P）",
        "SIMPLE" => "良好（低延迟）",
        "MEDIUM" => "一般（需中继打洞）",
        "TOUGH" => "较困难（严格 NAT / 纯中继）",
        _ => return None,
    };
    Some(label.to_string())
}

pub fn parse_terracotta_state_json(
    json_text: &str,
    public_node_count: usize,
) -> Result<MultiplayerStatus, LauncherError> {
    let raw: RawTerracottaState = serde_json::from_str(json_text)
        .map_err(|e| LauncherError::Internal(format!("解析联机内核状态失败: {e}")))?;

    let phase = match raw.state.as_str() {
        "waiting" => "waiting",
        "host-scanning" => "host_scanning",
        "host-starting" => "host_starting",
        "host-ok" => "host_ok",
        "guest-connecting" => "guest_connecting",
        "guest-starting" => "guest_starting",
        "guest-ok" => "guest_ok",
        "exception" => "exception",
        _ => "waiting",
    };

    let profiles = raw
        .profiles
        .into_iter()
        .map(|p| MultiplayerProfile {
            name: if p.name.trim().is_empty() {
                "未知玩家".into()
            } else {
                p.name
            },
            kind: p.kind.to_ascii_lowercase(),
            vendor: p.vendor,
            machine_id: p.machine_id,
        })
        .collect();

    let error_message = if phase == "exception" {
        Some(translate_exception_code(raw.exception_type))
    } else {
        None
    };

    Ok(MultiplayerStatus {
        phase: phase.to_string(),
        installed: true,
        version: TERRACOTTA_VERSION.to_string(),
        room_code: raw.room,
        local_url: raw.url,
        difficulty: translate_difficulty(raw.difficulty.as_deref()),
        profiles,
        error_message,
        download_progress: None,
        public_node_count,
    })
}

pub fn merge_and_filter_nodes(
    public_nodes_json: Option<&str>,
    custom_nodes: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(body) = public_nodes_json {
        if let Ok(parsed) = serde_json::from_str::<Vec<RawTerracottaNode>>(body) {
            for n in parsed {
                let region_ok = match n.region.as_deref().map(str::trim) {
                    None | Some("") => true,
                    Some(r) => r.eq_ignore_ascii_case("CN"),
                };
                let url = n.url.trim();
                if region_ok && is_valid_node_url(url) && seen.insert(url.to_string()) {
                    out.push(url.to_string());
                }
            }
        }
    }

    for raw in custom_nodes {
        let url = raw.trim();
        if is_valid_node_url(url) && seen.insert(url.to_string()) {
            out.push(url.to_string());
        }
    }

    out
}

fn is_valid_node_url(url: &str) -> bool {
    if url.is_empty() || url.contains(char::is_whitespace) {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    lower.starts_with("tcp://")
        || lower.starts_with("udp://")
        || lower.starts_with("ws://")
        || lower.starts_with("wss://")
        || lower.starts_with("wg://")
        || lower.starts_with("quic://")
}

pub fn sha512_file(path: &Path) -> Result<String, LauncherError> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha512::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}

fn find_file_recursive(dir: &Path, expected_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.eq_ignore_ascii_case(expected_name) {
                    return Some(p);
                }
            }
        } else if p.is_dir() {
            if let Some(found) = find_file_recursive(&p, expected_name) {
                return Some(found);
            }
        }
    }
    None
}

struct DaemonHandle {
    bootstrap: Option<Child>,
    port: u16,
    consecutive_failures: u32,
}

fn read_terracotta_lockfile_port() -> Option<u16> {
    let lock_path = std::env::temp_dir().join("terracotta").join("terracotta.lock");
    let bytes = std::fs::read(lock_path).ok()?;
    if bytes.len() >= 2 {
        let port = u16::from_be_bytes([bytes[0], bytes[1]]);
        if port > 0 {
            return Some(port);
        }
    }
    None
}

fn send_peaceful_shutdown_sync(port: u16) {
    use std::io::Read;
    use std::net::{SocketAddr, TcpStream};
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    if let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
        let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
        let _ = stream.write_all(
            b"GET /panic?peaceful=true HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        );
        let mut buf = [0u8; 64];
        let _ = stream.read(&mut buf);
    }
}

struct DownloadProgressGuard(Arc<AtomicBool>);
impl Drop for DownloadProgressGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub struct MultiplayerManager {
    install_dir: PathBuf,
    daemon: Mutex<Option<DaemonHandle>>,
    verified_installed: AtomicBool,
    downloading: Arc<AtomicBool>,
    download_progress: Mutex<Option<f64>>,
    cached_public_nodes: Mutex<Option<Vec<String>>>,
    last_phase: Mutex<String>,
}

impl MultiplayerManager {
    pub fn new(app_data_dir: &Path) -> Self {
        let install_dir = app_data_dir.join("terracotta").join(TERRACOTTA_VERSION);
        Self {
            install_dir,
            daemon: Mutex::new(None),
            verified_installed: AtomicBool::new(false),
            downloading: Arc::new(AtomicBool::new(false)),
            download_progress: Mutex::new(None),
            cached_public_nodes: Mutex::new(None),
            last_phase: Mutex::new("not_installed".into()),
        }
    }

    pub fn install_dir(&self) -> &Path {
        &self.install_dir
    }

    fn exe_path(&self) -> PathBuf {
        self.install_dir.join(TERRACOTTA_EXE_NAME)
    }

    fn dll_path(&self) -> PathBuf {
        self.install_dir.join(VCRUNTIME_DLL_NAME)
    }

    pub fn is_installed(&self) -> bool {
        if self.verified_installed.load(Ordering::SeqCst)
            && self.exe_path().is_file()
            && self.dll_path().is_file()
        {
            return true;
        }
        let exe = self.exe_path();
        let dll = self.dll_path();
        if !exe.is_file() || !dll.is_file() {
            return false;
        }
        let exe_ok = sha512_file(&exe)
            .map(|h| h.eq_ignore_ascii_case(TERRACOTTA_EXE_SHA512))
            .unwrap_or(false);
        let dll_ok = sha512_file(&dll)
            .map(|h| h.eq_ignore_ascii_case(VCRUNTIME_DLL_SHA512))
            .unwrap_or(false);
        if exe_ok && dll_ok {
            self.verified_installed.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn is_in_session(&self) -> bool {
        self.last_phase
            .lock()
            .map(|p| MultiplayerStatus::is_active_session_phase(&p))
            .unwrap_or(false)
    }

    fn record_phase(&self, phase: &str) {
        if let Ok(mut guard) = self.last_phase.lock() {
            *guard = phase.to_string();
        }
    }

    fn cached_node_count(&self) -> usize {
        self.cached_public_nodes
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(Vec::len))
            .unwrap_or(0)
    }

    pub async fn download_and_install(
        &self,
        client: &reqwest::Client,
    ) -> Result<MultiplayerStatus, LauncherError> {
        self.download_and_install_from_urls(client, TERRACOTTA_DOWNLOAD_URLS)
            .await
    }

    pub async fn download_and_install_from_urls(
        &self,
        client: &reqwest::Client,
        urls: &[&str],
    ) -> Result<MultiplayerStatus, LauncherError> {
        if self.is_installed() {
            self.record_phase("waiting");
            return Ok(MultiplayerStatus::base(
                "waiting",
                true,
                self.cached_node_count(),
            ));
        }
        if self
            .downloading
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(LauncherError::Install("联机内核正在下载中，请稍候".into()));
        }
        let _guard = DownloadProgressGuard(Arc::clone(&self.downloading));
        if let Ok(mut p) = self.download_progress.lock() {
            *p = Some(0.0);
        }

        let tmp_dir = std::env::temp_dir().join(format!(
            "mc-launcher-terracotta-dl-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&tmp_dir)?;
        let archive_path = tmp_dir.join(TERRACOTTA_ARCHIVE_NAME);

        let mut last_err: Option<String> = None;
        let mut downloaded = false;

        for url in urls {
            let resp = client
                .get(*url)
                .timeout(Duration::from_secs(120))
                .send()
                .await;
            match resp {
                Ok(r) if r.status().is_success() => {
                    let total = r.content_length();
                    let mut stream = r.bytes_stream();
                    let mut file = match std::fs::File::create(&archive_path) {
                        Ok(f) => f,
                        Err(e) => {
                            last_err = Some(format!("创建临时文件失败: {e}"));
                            continue;
                        }
                    };
                    let mut got: u64 = 0;
                    let mut stream_ok = true;
                    while let Some(chunk) = stream.next().await {
                        match chunk {
                            Ok(bytes) => {
                                if let Err(e) = file.write_all(&bytes) {
                                    last_err = Some(format!("写入临时文件失败: {e}"));
                                    stream_ok = false;
                                    break;
                                }
                                got += bytes.len() as u64;
                                if let Some(tot) = total.filter(|&t| t > 0) {
                                    if let Ok(mut p) = self.download_progress.lock() {
                                        *p = Some((got as f64 / tot as f64).clamp(0.0, 0.95));
                                    }
                                }
                            }
                            Err(e) => {
                                last_err = Some(format!("{url}: 下载中断 ({e})"));
                                stream_ok = false;
                                break;
                            }
                        }
                    }
                    let _ = file.flush();
                    drop(file);

                    if stream_ok {
                        match sha512_file(&archive_path) {
                            Ok(hash) if hash.eq_ignore_ascii_case(TERRACOTTA_ARCHIVE_SHA512) => {
                                downloaded = true;
                                break;
                            }
                            Ok(_) => {
                                last_err = Some(format!("{url}: SHA-512 校验不匹配"));
                                let _ = std::fs::remove_file(&archive_path);
                            }
                            Err(e) => {
                                last_err = Some(format!("校验文件哈希失败: {e}"));
                            }
                        }
                    }
                }
                Ok(r) => {
                    last_err = Some(format!("{url}: HTTP {}", r.status().as_u16()));
                }
                Err(e) => {
                    last_err = Some(format!("{url}: 网络错误 ({e})"));
                }
            }
        }

        if !downloaded {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            if let Ok(mut p) = self.download_progress.lock() {
                *p = None;
            }
            return Err(LauncherError::Install(format!(
                "下载 Terracotta 联机内核失败，可稍后重试或手动导入离线包：{}",
                last_err.unwrap_or_else(|| "所有镜像均不可达".into())
            )));
        }

        if let Ok(mut p) = self.download_progress.lock() {
            *p = Some(0.98);
        }

        let install_res = self.install_from_archive(&archive_path).await;
        let _ = std::fs::remove_dir_all(&tmp_dir);
        if let Ok(mut p) = self.download_progress.lock() {
            *p = None;
        }
        install_res
    }

    pub async fn import_local_archive(
        &self,
        archive_path: &Path,
    ) -> Result<MultiplayerStatus, LauncherError> {
        if !archive_path.is_file() {
            return Err(LauncherError::InvalidInput("所选离线包文件不存在".into()));
        }
        let path_clone = archive_path.to_path_buf();
        let hash = tokio::task::spawn_blocking(move || sha512_file(&path_clone))
            .await
            .map_err(|e| LauncherError::Internal(e.to_string()))??;
        if !hash.eq_ignore_ascii_case(TERRACOTTA_ARCHIVE_SHA512) {
            return Err(LauncherError::InvalidInput(format!(
                "离线包 SHA-512 校验失败，请确认选择的是官方发布的 {TERRACOTTA_ARCHIVE_NAME}"
            )));
        }
        self.install_from_archive(archive_path).await
    }

    async fn install_from_archive(
        &self,
        archive_path: &Path,
    ) -> Result<MultiplayerStatus, LauncherError> {
        let src = archive_path.to_path_buf();
        let dest_dir = self.install_dir.clone();

        tokio::task::spawn_blocking(move || -> Result<(), LauncherError> {
            let extract_dir = std::env::temp_dir().join(format!(
                "mc-launcher-terracotta-ext-{}",
                uuid::Uuid::new_v4()
            ));
            std::fs::create_dir_all(&extract_dir)?;

            let mut cmd = Command::new("tar.exe");
            cmd.arg("-xzf")
                .arg(&src)
                .arg("-C")
                .arg(&extract_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(target_os = "windows")]
            cmd.creation_flags(CREATE_NO_WINDOW);

            let output = cmd.output().map_err(|e| {
                let _ = std::fs::remove_dir_all(&extract_dir);
                LauncherError::Install(format!("调用系统 tar.exe 解压联机内核失败: {e}"))
            })?;

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let _ = std::fs::remove_dir_all(&extract_dir);
                return Err(LauncherError::Install(format!(
                    "解压 Terracotta 压缩包失败: {}",
                    stderr.trim()
                )));
            }

            let found_exe = find_file_recursive(&extract_dir, TERRACOTTA_EXE_NAME);
            let found_dll = find_file_recursive(&extract_dir, VCRUNTIME_DLL_NAME);

            let (exe_src, dll_src) = match (found_exe, found_dll) {
                (Some(e), Some(d)) => (e, d),
                _ => {
                    let _ = std::fs::remove_dir_all(&extract_dir);
                    return Err(LauncherError::Install(
                        "压缩包中缺少 Terracotta 必需组件文件".into(),
                    ));
                }
            };

            let exe_hash = sha512_file(&exe_src)?;
            let dll_hash = sha512_file(&dll_src)?;
            if !exe_hash.eq_ignore_ascii_case(TERRACOTTA_EXE_SHA512) {
                let _ = std::fs::remove_dir_all(&extract_dir);
                return Err(LauncherError::Install(format!(
                    "解压后的 {TERRACOTTA_EXE_NAME} SHA-512 校验失败"
                )));
            }
            if !dll_hash.eq_ignore_ascii_case(VCRUNTIME_DLL_SHA512) {
                let _ = std::fs::remove_dir_all(&extract_dir);
                return Err(LauncherError::Install(format!(
                    "解压后的 {VCRUNTIME_DLL_NAME} SHA-512 校验失败"
                )));
            }

            std::fs::create_dir_all(&dest_dir)?;
            std::fs::copy(&exe_src, dest_dir.join(TERRACOTTA_EXE_NAME))?;
            std::fs::copy(&dll_src, dest_dir.join(VCRUNTIME_DLL_NAME))?;
            let _ = std::fs::remove_dir_all(&extract_dir);
            Ok(())
        })
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;

        self.verified_installed.store(true, Ordering::SeqCst);
        self.record_phase("waiting");
        Ok(MultiplayerStatus::base(
            "waiting",
            true,
            self.cached_node_count(),
        ))
    }

    fn running_port(&self) -> Option<u16> {
        let mut guard = self.daemon.lock().ok()?;
        let handle = guard.as_mut()?;
        // On Windows, `--hmcl` is a bootstrapper that forks the real worker process and exits with code 0.
        // Reap the bootstrap handle if it exited, but KEEP the worker port alive (liveness is verified via HTTP /state).
        if let Some(child) = handle.bootstrap.as_mut() {
            if let Ok(Some(_)) = child.try_wait() {
                handle.bootstrap = None;
            }
        }
        Some(handle.port)
    }

    pub async fn ensure_daemon_running(
        &self,
        client: &reqwest::Client,
    ) -> Result<u16, LauncherError> {
        // 1. Check already-tracked port via live HTTP probe
        if let Some(port) = self.running_port() {
            let base = format!("http://127.0.0.1:{port}");
            if poll_state_from_base(client, &base, self.cached_node_count())
                .await
                .is_ok()
            {
                return Ok(port);
            }
            if let Ok(mut guard) = self.daemon.lock() {
                *guard = None;
            }
        }

        // 2. Check Terracotta's shared lockfile in case a worker is already running
        if let Some(lock_port) = read_terracotta_lockfile_port() {
            let base = format!("http://127.0.0.1:{lock_port}");
            if poll_state_from_base(client, &base, self.cached_node_count())
                .await
                .is_ok()
            {
                if let Ok(mut guard) = self.daemon.lock() {
                    *guard = Some(DaemonHandle {
                        bootstrap: None,
                        port: lock_port,
                        consecutive_failures: 0,
                    });
                }
                return Ok(lock_port);
            }
        }

        if !self.is_installed() {
            return Err(LauncherError::Install(
                "尚未安装 Terracotta 联机内核，请先点击下载安装".into(),
            ));
        }

        let exe = self.exe_path();
        let install_dir = self.install_dir.clone();
        let (bootstrap, port) =
            tokio::task::spawn_blocking(move || -> Result<(Option<Child>, u16), LauncherError> {
                let temp_dir = std::env::temp_dir().join(format!(
                    "mc-launcher-tc-{}",
                    uuid::Uuid::new_v4()
                ));
                std::fs::create_dir_all(&temp_dir)?;
                let port_file = temp_dir.join("http");

                let mut cmd = Command::new(&exe);
                cmd.current_dir(&install_dir)
                    .arg("--hmcl")
                    .arg(&port_file)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(target_os = "windows")]
                cmd.creation_flags(CREATE_NO_WINDOW);

                let mut child = cmd.spawn().map_err(|e| {
                    LauncherError::Launch(format!("启动 Terracotta 联机内核失败: {e}"))
                })?;

                let deadline = Instant::now() + Duration::from_secs(15);
                let mut exited_ok_at: Option<Instant> = None;
                while Instant::now() < deadline {
                    if port_file.is_file() {
                        if let Ok(content) = std::fs::read_to_string(&port_file) {
                            if let Ok(parsed) = serde_json::from_str::<PortTransferFile>(&content) {
                                let _ = std::fs::remove_dir_all(&temp_dir);
                                let still_running =
                                    matches!(child.try_wait(), Ok(None));
                                return Ok((
                                    if still_running { Some(child) } else { None },
                                    parsed.port,
                                ));
                            }
                        }
                    }

                    if exited_ok_at.is_none() {
                        if let Ok(Some(status)) = child.try_wait() {
                            if status.success() {
                                // Windows bootstrapper may exit 0 right as port_file/lockfile appears
                                exited_ok_at = Some(Instant::now());
                            } else {
                                let _ = std::fs::remove_dir_all(&temp_dir);
                                return Err(LauncherError::Launch(format!(
                                    "Terracotta 联机内核异常退出（退出码 {:?}）",
                                    status.code()
                                )));
                            }
                        }
                    } else if let Some(ts) = exited_ok_at {
                        if let Some(lock_port) = read_terracotta_lockfile_port() {
                            let _ = std::fs::remove_dir_all(&temp_dir);
                            return Ok((None, lock_port));
                        }
                        if ts.elapsed() > Duration::from_secs(3) {
                            let _ = std::fs::remove_dir_all(&temp_dir);
                            return Err(LauncherError::Launch(
                                "Terracotta 引导进程已退出但未返回监听端口，请重试".into(),
                            ));
                        }
                    }

                    std::thread::sleep(Duration::from_millis(120));
                }

                let _ = child.kill();
                let _ = std::fs::remove_dir_all(&temp_dir);
                Err(LauncherError::Launch(
                    "等待 Terracotta 联机内核初始化超时（15 秒），请重试".into(),
                ))
            })
            .await
            .map_err(|e| LauncherError::Internal(e.to_string()))??;

        if let Ok(mut guard) = self.daemon.lock() {
            *guard = Some(DaemonHandle {
                bootstrap,
                port,
                consecutive_failures: 0,
            });
        }
        Ok(port)
    }

    async fn fetch_public_nodes(&self, client: &reqwest::Client) -> Vec<String> {
        if let Ok(guard) = self.cached_public_nodes.lock() {
            if let Some(list) = guard.as_ref() {
                return list.clone();
            }
        }
        let body = match client
            .get(TERRACOTTA_NODE_LIST_URL)
            .timeout(Duration::from_secs(8))
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
            _ => None,
        };
        let nodes = merge_and_filter_nodes(body.as_deref(), &[]);
        if !nodes.is_empty() {
            if let Ok(mut guard) = self.cached_public_nodes.lock() {
                *guard = Some(nodes.clone());
            }
        }
        nodes
    }

    async fn resolve_effective_nodes(
        &self,
        client: &reqwest::Client,
        custom_nodes: &[String],
    ) -> Vec<String> {
        let public = self.fetch_public_nodes(client).await;
        let mut combined = public;
        let mut seen: HashSet<String> = combined.iter().cloned().collect();
        for raw in custom_nodes {
            let trimmed = raw.trim();
            if is_valid_node_url(trimmed) && seen.insert(trimmed.to_string()) {
                combined.push(trimmed.to_string());
            }
        }
        combined
    }

    pub async fn poll_status(&self, client: &reqwest::Client) -> Result<MultiplayerStatus, LauncherError> {
        if self.downloading.load(Ordering::SeqCst) {
            let mut st = MultiplayerStatus::base("downloading", false, self.cached_node_count());
            st.download_progress = self.download_progress.lock().ok().and_then(|g| *g);
            self.record_phase("downloading");
            return Ok(st);
        }

        if !self.is_installed() {
            self.record_phase("not_installed");
            return Ok(MultiplayerStatus::base(
                "not_installed",
                false,
                self.cached_node_count(),
            ));
        }

        let Some(port) = self.running_port().or_else(read_terracotta_lockfile_port) else {
            self.record_phase("waiting");
            return Ok(MultiplayerStatus::base(
                "waiting",
                true,
                self.cached_node_count(),
            ));
        };

        let base_url = format!("http://127.0.0.1:{port}");
        match poll_state_from_base(client, &base_url, self.cached_node_count()).await {
            Ok(status) => {
                if let Ok(mut guard) = self.daemon.lock() {
                    match guard.as_mut() {
                        Some(h) => {
                            h.port = port;
                            h.consecutive_failures = 0;
                        }
                        None => {
                            *guard = Some(DaemonHandle {
                                bootstrap: None,
                                port,
                                consecutive_failures: 0,
                            });
                        }
                    }
                }
                self.record_phase(&status.phase);
                Ok(status)
            }
            Err(_) => {
                let mut dead = true;
                if let Ok(mut guard) = self.daemon.lock() {
                    if let Some(h) = guard.as_mut() {
                        h.consecutive_failures += 1;
                        if h.consecutive_failures < 3 {
                            dead = false;
                        } else {
                            *guard = None;
                        }
                    }
                }
                if dead {
                    self.record_phase("waiting");
                }
                Ok(MultiplayerStatus::base(
                    "waiting",
                    true,
                    self.cached_node_count(),
                ))
            }
        }
    }

    pub async fn start_hosting(
        &self,
        client: &reqwest::Client,
        player_name: &str,
        custom_nodes: &[String],
    ) -> Result<MultiplayerStatus, LauncherError> {
        let port = self.ensure_daemon_running(client).await?;
        let nodes = self.resolve_effective_nodes(client, custom_nodes).await;
        let base_url = format!("http://127.0.0.1:{port}");
        // Terracotta silently ignores /state/scanning if not in `waiting` state; reset first if needed.
        if let Ok(cur) = poll_state_from_base(client, &base_url, nodes.len()).await {
            if cur.phase != "waiting" {
                let _ = send_idle_request(client, &base_url).await;
            }
        }
        send_scanning_request(client, &base_url, player_name, &nodes).await?;
        self.record_phase("host_scanning");
        let mut st = MultiplayerStatus::base("host_scanning", true, nodes.len());
        if let Ok(polled) = poll_state_from_base(client, &base_url, nodes.len()).await {
            self.record_phase(&polled.phase);
            st = polled;
        }
        Ok(st)
    }

    pub async fn join_room(
        &self,
        client: &reqwest::Client,
        room_code: &str,
        player_name: &str,
        custom_nodes: &[String],
    ) -> Result<MultiplayerStatus, LauncherError> {
        let code = room_code.trim();
        if code.is_empty() {
            return Err(LauncherError::InvalidInput("请输入房主分享的联机码".into()));
        }
        let port = self.ensure_daemon_running(client).await?;
        let nodes = self.resolve_effective_nodes(client, custom_nodes).await;
        let base_url = format!("http://127.0.0.1:{port}");
        // Terracotta returns 400 on /state/guesting if not in `waiting` state; reset first if needed.
        if let Ok(cur) = poll_state_from_base(client, &base_url, nodes.len()).await {
            if cur.phase != "waiting" {
                let _ = send_idle_request(client, &base_url).await;
            }
        }
        send_guesting_request(client, &base_url, code, player_name, &nodes).await?;
        self.record_phase("guest_connecting");
        let mut st = MultiplayerStatus::base("guest_connecting", true, nodes.len());
        if let Ok(polled) = poll_state_from_base(client, &base_url, nodes.len()).await {
            self.record_phase(&polled.phase);
            st = polled;
        }
        Ok(st)
    }

    pub async fn stop_session(
        &self,
        client: &reqwest::Client,
    ) -> Result<MultiplayerStatus, LauncherError> {
        if let Some(port) = self.running_port().or_else(read_terracotta_lockfile_port) {
            let base_url = format!("http://127.0.0.1:{port}");
            let _ = send_idle_request(client, &base_url).await;
        }
        self.record_phase("waiting");
        Ok(MultiplayerStatus::base(
            "waiting",
            self.is_installed(),
            self.cached_node_count(),
        ))
    }

    pub async fn fetch_logs(&self, client: &reqwest::Client) -> Result<String, LauncherError> {
        let Some(port) = self.running_port().or_else(read_terracotta_lockfile_port) else {
            return Ok("联机内核当前未运行，暂无日志。".into());
        };
        let base_url = format!("http://127.0.0.1:{port}");
        fetch_logs_from_base(client, &base_url).await
    }

    /// Gracefully stop any active session and terminate the Terracotta worker process.
    pub fn shutdown(&self) {
        let port_to_stop = if let Ok(mut guard) = self.daemon.lock() {
            if let Some(mut handle) = guard.take() {
                if let Some(mut child) = handle.bootstrap.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                Some(handle.port)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(port) = port_to_stop {
            send_peaceful_shutdown_sync(port);
        }
        self.record_phase("waiting");
    }
}

impl Drop for MultiplayerManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub async fn poll_state_from_base(
    client: &reqwest::Client,
    base_url: &str,
    public_node_count: usize,
) -> Result<MultiplayerStatus, LauncherError> {
    let url = format!("{}/state", base_url.trim_end_matches('/'));
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "读取联机状态失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let body = resp.text().await?;
    parse_terracotta_state_json(&body, public_node_count)
}

pub async fn send_scanning_request(
    client: &reqwest::Client,
    base_url: &str,
    player_name: &str,
    nodes: &[String],
) -> Result<(), LauncherError> {
    let url = format!("{}/state/scanning", base_url.trim_end_matches('/'));
    let name = if player_name.trim().is_empty() {
        "Player"
    } else {
        player_name.trim()
    };
    let mut query: Vec<(&str, &str)> = Vec::with_capacity(nodes.len() + 1);
    query.push(("player", name));
    for n in nodes {
        query.push(("public_nodes", n.as_str()));
    }
    let resp = client
        .get(&url)
        .query(&query)
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "开启房主扫描失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    Ok(())
}

pub async fn send_guesting_request(
    client: &reqwest::Client,
    base_url: &str,
    room_code: &str,
    player_name: &str,
    nodes: &[String],
) -> Result<(), LauncherError> {
    let url = format!("{}/state/guesting", base_url.trim_end_matches('/'));
    let name = if player_name.trim().is_empty() {
        "Player"
    } else {
        player_name.trim()
    };
    let mut query: Vec<(&str, &str)> = Vec::with_capacity(nodes.len() + 2);
    query.push(("room", room_code));
    query.push(("player", name));
    for n in nodes {
        query.push(("public_nodes", n.as_str()));
    }
    let resp = client
        .get(&url)
        .query(&query)
        .timeout(Duration::from_secs(10))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "加入房间失败，请检查联机码是否正确: HTTP {}",
            resp.status().as_u16()
        )));
    }
    Ok(())
}

pub async fn send_idle_request(
    client: &reqwest::Client,
    base_url: &str,
) -> Result<(), LauncherError> {
    let url = format!("{}/state/ide", base_url.trim_end_matches('/'));
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "断开联机失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    Ok(())
}

pub async fn fetch_logs_from_base(
    client: &reqwest::Client,
    base_url: &str,
) -> Result<String, LauncherError> {
    let url = format!("{}/log", base_url.trim_end_matches('/'));
    let resp = client
        .get(&url)
        .query(&[("fetch", "true")])
        .timeout(Duration::from_secs(5))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "获取联机日志失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    Ok(resp.text().await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn parses_terracotta_host_guest_and_exception_states() {
        let host_json = r#"{
            "index": 3,
            "state": "host-ok",
            "room": "U/AAAA-BBBB-CCCC-DDDD",
            "profile_index": 2,
            "profiles": [
                {"name": "Steve", "kind": "HOST", "vendor": "MC-Launcher", "machine_id": "m1"},
                {"name": "Alex", "kind": "GUEST", "vendor": "HMCL", "machine_id": "m2"}
            ]
        }"#;
        let host = parse_terracotta_state_json(host_json, 5).unwrap();
        assert_eq!(host.phase, "host_ok");
        assert_eq!(host.room_code.as_deref(), Some("U/AAAA-BBBB-CCCC-DDDD"));
        assert_eq!(host.profiles.len(), 2);
        assert_eq!(host.profiles[0].kind, "host");
        assert!(MultiplayerStatus::is_active_session_phase(&host.phase));

        let guest_starting_json = r#"{
            "index": 4,
            "state": "guest-starting",
            "difficulty": "SIMPLE"
        }"#;
        let gs = parse_terracotta_state_json(guest_starting_json, 5).unwrap();
        assert_eq!(gs.phase, "guest_starting");
        assert!(gs.difficulty.as_deref().unwrap().contains("良好"));

        let guest_ok_json = r#"{
            "index": 5,
            "state": "guest-ok",
            "url": "127.0.0.1:45565",
            "profile_index": 1,
            "profiles": [{"name": "Steve", "kind": "HOST"}]
        }"#;
        let gok = parse_terracotta_state_json(guest_ok_json, 5).unwrap();
        assert_eq!(gok.phase, "guest_ok");
        assert_eq!(gok.local_url.as_deref(), Some("127.0.0.1:45565"));

        let exc_json = r#"{"index": 6, "state": "exception", "type": 0}"#;
        let exc = parse_terracotta_state_json(exc_json, 5).unwrap();
        assert_eq!(exc.phase, "exception");
        assert!(exc.error_message.as_deref().unwrap().contains("Ping 超时"));
        assert!(!MultiplayerStatus::is_active_session_phase(&exc.phase));
    }

    #[test]
    fn filters_public_nodes_by_region_and_merges_valid_custom_nodes() {
        let json = r#"[
            {"url": "tcp://cn1.example.com:11010", "region": "CN"},
            {"url": "tcp://global.example.com:11010", "region": null},
            {"url": "tcp://us.example.com:11010", "region": "US"}
        ]"#;
        let custom = vec![
            "udp://my-node.example.com:11010".into(),
            "tcp://cn1.example.com:11010".into(), // duplicate
            "not-a-valid-url".into(),
        ];
        let merged = merge_and_filter_nodes(Some(json), &custom);
        assert_eq!(
            merged,
            vec![
                "tcp://cn1.example.com:11010",
                "tcp://global.example.com:11010",
                "udp://my-node.example.com:11010",
            ]
        );
    }

    #[tokio::test]
    async fn terracotta_http_client_calls_expected_endpoints() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/state/scanning"))
            .and(query_param("player", "Steve"))
            .and(query_param("public_nodes", "tcp://node1:11010"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/state/guesting"))
            .and(query_param("room", "U/1111-2222"))
            .and(query_param("player", "Alex"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/state/ide"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/log"))
            .and(query_param("fetch", "true"))
            .respond_with(ResponseTemplate::new(200).set_body_string("INFO terracotta ready\n"))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let nodes = vec!["tcp://node1:11010".to_string()];
        send_scanning_request(&client, &server.uri(), "Steve", &nodes)
            .await
            .unwrap();
        send_guesting_request(&client, &server.uri(), "U/1111-2222", "Alex", &nodes)
            .await
            .unwrap();
        send_idle_request(&client, &server.uri()).await.unwrap();
        let log = fetch_logs_from_base(&client, &server.uri()).await.unwrap();
        assert!(log.contains("terracotta ready"));
    }
}
