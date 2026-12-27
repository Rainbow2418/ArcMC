pub mod download;

use crate::error::LauncherError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JavaInstallation {
    pub path: PathBuf,
    pub full_version: String,
    pub major_version: u32,
    pub vendor: String,
    pub is_64bit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JavaMatchResult {
    pub selected: Option<JavaInstallation>,
    pub required_major: u32,
    pub warning: Option<String>,
}

pub(crate) fn parse_major_version(version_str: &str) -> Option<u32> {
    let trimmed = version_str.trim().trim_matches('"');
    let mut parts = trimmed.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next().and_then(|s| s.parse().ok()).or(Some(1))
    } else {
        Some(first)
    }
}

pub fn parse_java_release_file(content: &str) -> Option<(String, u32, String, bool)> {
    let mut version: Option<String> = None;
    let mut vendor = String::from("Java");
    let mut is_64bit = true;

    for line in content.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let val = v.trim().trim_matches('"').to_string();
        match k.trim() {
            "JAVA_VERSION" => version = Some(val),
            "IMPLEMENTOR" if !val.is_empty() => vendor = val,
            "OS_ARCH" => {
                let lower = val.to_ascii_lowercase();
                is_64bit = lower.contains("64") || lower.contains("aarch64");
            }
            _ => {}
        }
    }

    let full = version?;
    let major = parse_major_version(&full)?;
    Some((full, major, vendor, is_64bit))
}

pub fn parse_java_version_output(stderr: &str) -> Option<(String, u32, String, bool)> {
    let mut full: Option<String> = None;
    for line in stderr.lines() {
        if let Some(idx) = line.find("version \"") {
            let rest = &line[idx + 9..];
            if let Some(end) = rest.find('"') {
                full = Some(rest[..end].to_string());
                break;
            }
        }
    }
    let full = full?;
    let major = parse_major_version(&full)?;
    let lower = stderr.to_ascii_lowercase();
    let is_64bit = lower.contains("64-bit") || lower.contains("amd64") || lower.contains("aarch64");
    let vendor = if lower.contains("temurin") || lower.contains("adoptium") {
        "Eclipse Temurin"
    } else if lower.contains("zulu") {
        "Azul Zulu"
    } else if lower.contains("microsoft") {
        "Microsoft OpenJDK"
    } else if lower.contains("corretto") {
        "Amazon Corretto"
    } else if lower.contains("liberica") || lower.contains("bellsoft") {
        "BellSoft Liberica"
    } else if lower.contains("graal") {
        "GraalVM"
    } else if lower.contains("hotspot") && !lower.contains("openjdk") {
        "Oracle Java"
    } else {
        "OpenJDK"
    }
    .to_string();
    Some((full, major, vendor, is_64bit))
}

pub(crate) fn is_windows_java_shim_dir(dir: &Path) -> bool {
    let norm = dir
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    norm.contains(r"oracle\java\javapath")
        || norm.ends_with(r"\windows\system32")
        || norm.ends_with(r"\windows\syswow64")
        || norm == r"windows\system32"
        || norm == r"windows\syswow64"
}

pub(crate) fn has_java_runtime_dll(bin_dir: &Path) -> bool {
    if bin_dir.join("java.dll").is_file() {
        return true;
    }
    bin_dir
        .parent()
        .map(|root| root.join("jre").join("bin").join("java.dll").is_file())
        .unwrap_or(false)
}

pub fn probe_java_executable(path: &Path) -> Result<JavaInstallation, LauncherError> {
    if !path.exists() {
        return Err(LauncherError::Java(format!(
            "Java 路径不存在: {}",
            path.display()
        )));
    }
    if let Some(orig_dir) = path.parent() {
        if is_windows_java_shim_dir(orig_dir) {
            return Err(LauncherError::Java(format!(
                "已跳过系统 Java 代理目录: {}",
                orig_dir.display()
            )));
        }
    }
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    // Strip Windows extended-length \\?\ prefix for clean CLI args
    let clean_path = strip_unc_prefix(&canonical);

    let bin_dir = clean_path.parent().unwrap_or_else(|| Path::new("."));
    if is_windows_java_shim_dir(bin_dir) {
        return Err(LauncherError::Java(format!(
            "已跳过系统 Java 代理目录: {}",
            bin_dir.display()
        )));
    }

    let javaw = bin_dir.join("javaw.exe");
    let java_cli = bin_dir.join("java.exe");
    let launch_exe = if javaw.exists() {
        javaw
    } else {
        clean_path.clone()
    };

    if let Some(jdk_root) = bin_dir.parent() {
        let release_file = jdk_root.join("release");
        if release_file.exists() {
            if let Ok(content) = std::fs::read_to_string(&release_file) {
                if let Some((full_version, major_version, vendor, is_64bit)) =
                    parse_java_release_file(&content)
                {
                    return Ok(JavaInstallation {
                        path: launch_exe,
                        full_version,
                        major_version,
                        vendor,
                        is_64bit,
                    });
                }
            }
        }
    }

    #[cfg(windows)]
    if !has_java_runtime_dll(bin_dir) {
        return Err(LauncherError::Java(format!(
            "无效或已损坏的 Java 目录（缺少 java.dll）: {}",
            bin_dir.display()
        )));
    }

    let probe_bin = if java_cli.exists() {
        &java_cli
    } else {
        &clean_path
    };
    #[cfg(windows)]
    if probe_bin
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("javaw.exe"))
        .unwrap_or(false)
    {
        return Err(LauncherError::Java(format!(
            "跳过无控制台的 javaw.exe 探测（缺少 release 与 java.exe）: {}",
            probe_bin.display()
        )));
    }

    let mut cmd = Command::new(probe_bin);
    cmd.arg("-version");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| LauncherError::Java(format!("执行 {} -version 失败: {e}", probe_bin.display())))?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    let (full_version, major_version, vendor, is_64bit) = parse_java_version_output(&combined)
        .ok_or_else(|| {
            LauncherError::Java(format!(
                "无法解析 Java 版本输出 ({}): {}",
                probe_bin.display(),
                combined.trim()
            ))
        })?;

    Ok(JavaInstallation {
        path: launch_exe,
        full_version,
        major_version,
        vendor,
        is_64bit,
    })
}

fn strip_unc_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

fn collect_java_from_root(root: &Path, max_depth: usize, out: &mut Vec<PathBuf>) {
    if !root.exists() {
        return;
    }
    let bin_javaw = root.join("bin").join("javaw.exe");
    let bin_java = root.join("bin").join("java.exe");
    if bin_javaw.exists() {
        out.push(bin_javaw);
        return;
    }
    if bin_java.exists() {
        out.push(bin_java);
        return;
    }
    if max_depth == 0 {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_java_from_root(&p, max_depth - 1, out);
            }
        }
    }
}

#[cfg(windows)]
fn collect_registry_javas(out: &mut Vec<PathBuf>) {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let keys = [
        r"SOFTWARE\JavaSoft\JDK",
        r"SOFTWARE\JavaSoft\Java Development Kit",
        r"SOFTWARE\JavaSoft\Java Runtime Environment",
        r"SOFTWARE\Eclipse Adoptium\JDK",
        r"SOFTWARE\Eclipse Adoptium\JRE",
        r"SOFTWARE\AdoptOpenJDK\JDK",
        r"SOFTWARE\Azul Systems\Zulu",
        r"SOFTWARE\BellSoft\Liberica",
        r"SOFTWARE\Microsoft\JDK",
    ];

    for key_path in keys {
        let Ok(base) = hklm.open_subkey_with_flags(key_path, KEY_READ) else {
            continue;
        };
        for sub_name in base.enum_keys().flatten() {
            let Ok(sub) = base.open_subkey_with_flags(&sub_name, KEY_READ) else {
                continue;
            };
            for val_name in ["JavaHome", "InstallationPath"] {
                if let Ok(home) = sub.get_value::<String, _>(val_name) {
                    collect_java_from_root(Path::new(&home), 1, out);
                }
            }
            if let Ok(msi) = sub.open_subkey_with_flags(r"hotspot\MSI", KEY_READ) {
                if let Ok(home) = msi.get_value::<String, _>("Path") {
                    collect_java_from_root(Path::new(&home), 1, out);
                }
            }
        }
    }
}

pub fn scan_local_javas(extra_paths: &[String]) -> Vec<JavaInstallation> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    for p in extra_paths {
        let path = PathBuf::from(p);
        if path.is_file() {
            candidates.push(path);
        } else {
            collect_java_from_root(&path, 2, &mut candidates);
        }
    }

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        collect_java_from_root(Path::new(&java_home), 1, &mut candidates);
    }

    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if is_windows_java_shim_dir(&dir) {
                continue;
            }
            for exe in ["javaw.exe", "java.exe"] {
                let candidate = dir.join(exe);
                if candidate.exists() {
                    candidates.push(candidate);
                    break;
                }
            }
        }
    }

    #[cfg(windows)]
    collect_registry_javas(&mut candidates);

    let mut search_roots: Vec<PathBuf> = vec![
        PathBuf::from(r"C:\Program Files\Java"),
        PathBuf::from(r"C:\Program Files\Eclipse Adoptium"),
        PathBuf::from(r"C:\Program Files\Zulu"),
        PathBuf::from(r"C:\Program Files\Microsoft"),
        PathBuf::from(r"C:\Program Files\BellSoft"),
        PathBuf::from(r"C:\Program Files\Amazon Corretto"),
        PathBuf::from(r"C:\Program Files (x86)\Java"),
    ];
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let up = PathBuf::from(profile);
        search_roots.push(up.join(".jdks"));
        search_roots.push(up.join("scoop").join("apps"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        search_roots.push(PathBuf::from(appdata).join(".minecraft").join("runtime"));
    }
    search_roots.push(crate::config::models::default_app_data_dir().join("runtimes"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        search_roots.push(
            PathBuf::from(local)
                .join("Packages")
                .join("Microsoft.4297127D64EC6_8wekyb3d8bbwe")
                .join("LocalCache")
                .join("Local")
                .join("runtime"),
        );
    }

    for root in search_roots {
        collect_java_from_root(&root, 3, &mut candidates);
    }

    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for cand in candidates {
        let key_path = std::fs::canonicalize(&cand).unwrap_or_else(|_| cand.clone());
        let clean_cand = strip_unc_prefix(&key_path);
        let bin_key = clean_cand
            .parent()
            .unwrap_or(&clean_cand)
            .to_string_lossy()
            .to_ascii_lowercase();
        if !seen.insert(bin_key) {
            continue;
        }
        if let Ok(info) = probe_java_executable(&cand) {
            let final_key = info.path.to_string_lossy().to_ascii_lowercase();
            // Also dedup if java.exe resolved to already-seen javaw.exe
            if results
                .iter()
                .any(|j: &JavaInstallation| j.path.to_string_lossy().to_ascii_lowercase() == final_key)
            {
                continue;
            }
            results.push(info);
        }
    }

    results.sort_by(|a, b| {
        b.is_64bit
            .cmp(&a.is_64bit)
            .then_with(|| b.major_version.cmp(&a.major_version))
            .then_with(|| b.full_version.cmp(&a.full_version))
    });
    results
}

pub fn select_best_java(javas: &[JavaInstallation], required_major: u32) -> JavaMatchResult {
    if javas.is_empty() {
        return JavaMatchResult {
            selected: None,
            required_major,
            warning: Some(format!(
                "未检测到本机 Java，该版本需要 Java {required_major}（请安装后点击重新扫描或手动指定路径）"
            )),
        };
    }

    if let Some(exact) = javas
        .iter()
        .find(|j| j.is_64bit && j.major_version == required_major)
        .or_else(|| javas.iter().find(|j| j.major_version == required_major))
    {
        return JavaMatchResult {
            selected: Some(exact.clone()),
            required_major,
            warning: None,
        };
    }

    if required_major <= 8 {
        let fallback = javas.first().cloned();
        let detected = fallback
            .as_ref()
            .map(|j| j.major_version)
            .unwrap_or_default();
        return JavaMatchResult {
            selected: fallback,
            required_major,
            warning: Some(format!(
                "该版本需要 Java {required_major}，当前未找到 Java 8（仅检测到 Java {detected}，直接启动大概率崩溃，建议安装 Java 8）"
            )),
        };
    }

    // Prefer lowest 64-bit major >= required_major
    let higher = javas
        .iter()
        .filter(|j| j.is_64bit && j.major_version > required_major)
        .min_by_key(|j| j.major_version)
        .or_else(|| {
            javas
                .iter()
                .filter(|j| j.major_version > required_major)
                .min_by_key(|j| j.major_version)
        });

    if let Some(h) = higher {
        return JavaMatchResult {
            selected: Some(h.clone()),
            required_major,
            warning: Some(format!(
                "该版本推荐 Java {required_major}，本机未找到精确匹配，已回退至 Java {}（部分 Mod 可能存在兼容风险）",
                h.major_version
            )),
        };
    }

    let highest = javas.first().cloned();
    let detected = highest
        .as_ref()
        .map(|j| j.major_version)
        .unwrap_or_default();
    JavaMatchResult {
        selected: highest,
        required_major,
        warning: Some(format!(
            "该版本需要 Java {required_major}，但本机最高仅检测到 Java {detected}，请升级 Java 后再启动"
        )),
    }
}

pub fn needs_auto_download(matched: &JavaMatchResult) -> bool {
    match &matched.selected {
        None => true,
        Some(sel) => {
            if matched.required_major <= 8 {
                sel.major_version != 8
            } else {
                sel.major_version < matched.required_major
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_java_8_17_21_27_release_and_stderr_formats() {
        let rel_8 = "JAVA_VERSION=\"1.8.0_402\"\nIMPLEMENTOR=\"Temurin\"\nOS_ARCH=\"amd64\"\n";
        let (v, m, vendor, x64) = parse_java_release_file(rel_8).unwrap();
        assert_eq!(v, "1.8.0_402");
        assert_eq!(m, 8);
        assert_eq!(vendor, "Temurin");
        assert!(x64);

        let stderr_27 = "java version \"27.0.1.1\" 2026-11-17\nJava(TM) SE Runtime Environment (build 27.0.1.1+4-22)\nJava HotSpot(TM) 64-Bit Server VM (build 27.0.1.1+4-22, mixed mode, sharing)";
        let (v27, m27, _, x64_27) = parse_java_version_output(stderr_27).unwrap();
        assert_eq!(v27, "27.0.1.1");
        assert_eq!(m27, 27);
        assert!(x64_27);

        let stderr_17 = "openjdk version \"17.0.10\" 2024-01-16\nOpenJDK Runtime Environment Temurin-17.0.10+7\nOpenJDK 64-Bit Server VM";
        let (_, m17, _, x64_17) = parse_java_version_output(stderr_17).unwrap();
        assert_eq!(m17, 17);
        assert!(x64_17);
    }

    #[test]
    fn select_best_java_prefers_exact_64bit_match_and_warns_on_mismatch() {
        let j8 = JavaInstallation {
            path: PathBuf::from(r"C:\Java\jdk8\bin\javaw.exe"),
            full_version: "1.8.0_402".into(),
            major_version: 8,
            vendor: "Temurin".into(),
            is_64bit: true,
        };
        let j21 = JavaInstallation {
            path: PathBuf::from(r"C:\Java\jdk21\bin\javaw.exe"),
            full_version: "21.0.5".into(),
            major_version: 21,
            vendor: "Temurin".into(),
            is_64bit: true,
        };
        let j27 = JavaInstallation {
            path: PathBuf::from(r"C:\Java\jdk27\bin\javaw.exe"),
            full_version: "27.0.1.1".into(),
            major_version: 27,
            vendor: "Oracle".into(),
            is_64bit: true,
        };

        let exact = select_best_java(&[j8.clone(), j21.clone(), j27.clone()], 21);
        assert_eq!(exact.selected.unwrap().major_version, 21);
        assert!(exact.warning.is_none());

        let higher = select_best_java(&[j27.clone()], 21);
        assert_eq!(higher.selected.unwrap().major_version, 27);
        assert!(higher.warning.as_deref().unwrap().contains("21"));
        assert!(higher.warning.as_deref().unwrap().contains("27"));

        let legacy_mismatch = select_best_java(&[j21.clone()], 8);
        assert!(legacy_mismatch.warning.as_deref().unwrap().contains("8"));
    }

    #[test]
    fn probes_actual_installed_java_on_host() {
        let found = scan_local_javas(&[]);
        assert!(
            !found.is_empty(),
            "expected at least one local Java installation on host"
        );
        assert!(
            found.iter().all(|j| {
                j.path
                    .parent()
                    .map(|p| !is_windows_java_shim_dir(p))
                    .unwrap_or(true)
            }),
            "shim dirs should never be returned in scan_local_javas: {found:?}"
        );
    }

    #[test]
    fn skips_windows_java_shim_dirs_and_validates_runtime_dll_layouts() {
        assert!(is_windows_java_shim_dir(Path::new(
            r"C:\Program Files\Common Files\Oracle\Java\javapath"
        )));
        assert!(is_windows_java_shim_dir(Path::new(
            r"C:\Program Files\Common Files\Oracle\Java\javapath_target_1422937"
        )));
        assert!(is_windows_java_shim_dir(Path::new(
            r"C:\Program Files (x86)\Common Files\Oracle\Java\javapath"
        )));
        assert!(is_windows_java_shim_dir(Path::new(
            r"C:\ProgramData\Oracle\Java\javapath"
        )));
        assert!(is_windows_java_shim_dir(Path::new(r"C:\Windows\System32")));
        assert!(is_windows_java_shim_dir(Path::new(r"C:\Windows\SysWOW64")));
        assert!(!is_windows_java_shim_dir(Path::new(
            r"C:\Program Files\Java\jdk-27.0.1.1\bin"
        )));
        assert!(!is_windows_java_shim_dir(Path::new(
            r"C:\Users\demo\AppData\Roaming\mc-launcher\runtimes\java-21\bin"
        )));

        let tmp = tempfile::tempdir().unwrap();

        // 1. Broken directory missing java.dll must error without spawning dummy executables
        let broken_bin = tmp.path().join("broken").join("bin");
        std::fs::create_dir_all(&broken_bin).unwrap();
        std::fs::write(broken_bin.join("java.exe"), b"dummy").unwrap();
        std::fs::write(broken_bin.join("javaw.exe"), b"dummy").unwrap();
        let broken_res = probe_java_executable(&broken_bin.join("java.exe"));
        assert!(broken_res.is_err());

        // 2. JDK 8 layout (jdk8/jre/bin/java.dll + jdk8/release)
        let jdk8_root = tmp.path().join("jdk8");
        std::fs::create_dir_all(jdk8_root.join("bin")).unwrap();
        std::fs::create_dir_all(jdk8_root.join("jre").join("bin")).unwrap();
        std::fs::write(jdk8_root.join("bin").join("javaw.exe"), b"dummy").unwrap();
        std::fs::write(jdk8_root.join("jre").join("bin").join("java.dll"), b"dll").unwrap();
        std::fs::write(
            jdk8_root.join("release"),
            "JAVA_VERSION=\"1.8.0_402\"\nIMPLEMENTOR=\"Temurin\"\nOS_ARCH=\"amd64\"\n",
        )
        .unwrap();
        let j8 = probe_java_executable(&jdk8_root.join("bin").join("javaw.exe")).unwrap();
        assert_eq!(j8.major_version, 8);
        assert_eq!(j8.vendor, "Temurin");

        // 3. Modern JDK layout (jdk21/bin/java.dll + jdk21/release)
        let jdk21_root = tmp.path().join("jdk21");
        std::fs::create_dir_all(jdk21_root.join("bin")).unwrap();
        std::fs::write(jdk21_root.join("bin").join("javaw.exe"), b"dummy").unwrap();
        std::fs::write(jdk21_root.join("bin").join("java.dll"), b"dll").unwrap();
        std::fs::write(
            jdk21_root.join("release"),
            "JAVA_VERSION=\"21.0.5\"\nIMPLEMENTOR=\"Oracle Corporation\"\nOS_ARCH=\"amd64\"\n",
        )
        .unwrap();
        let j21 = probe_java_executable(&jdk21_root.join("bin").join("javaw.exe")).unwrap();
        assert_eq!(j21.major_version, 21);

        // 4. javaw.exe-only dir without release or java.exe must not execute javaw.exe
        let javaw_only = tmp.path().join("javaw_only").join("bin");
        std::fs::create_dir_all(&javaw_only).unwrap();
        std::fs::write(javaw_only.join("javaw.exe"), b"dummy").unwrap();
        std::fs::write(javaw_only.join("java.dll"), b"dll").unwrap();
        assert!(probe_java_executable(&javaw_only.join("javaw.exe")).is_err());
    }

    #[test]
    fn needs_auto_download_flags_missing_and_incompatible_versions() {
        let mk = |major: u32| JavaInstallation {
            path: PathBuf::from(format!(r"C:\Java\jdk{major}\bin\javaw.exe")),
            full_version: format!("{major}.0.1"),
            major_version: major,
            vendor: "Temurin".into(),
            is_64bit: true,
        };

        assert!(needs_auto_download(&JavaMatchResult {
            selected: None,
            required_major: 21,
            warning: Some("missing".into()),
        }));

        assert!(needs_auto_download(&JavaMatchResult {
            selected: Some(mk(21)),
            required_major: 8,
            warning: Some("need 8".into()),
        }));

        assert!(needs_auto_download(&JavaMatchResult {
            selected: Some(mk(17)),
            required_major: 21,
            warning: Some("too old".into()),
        }));

        assert!(!needs_auto_download(&JavaMatchResult {
            selected: Some(mk(21)),
            required_major: 17,
            warning: Some("newer".into()),
        }));

        assert!(!needs_auto_download(&JavaMatchResult {
            selected: Some(mk(21)),
            required_major: 21,
            warning: None,
        }));
    }
}
