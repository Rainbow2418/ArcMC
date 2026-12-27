use crate::config::models::DownloadSource;
use crate::download::mirror::{candidate_urls, BMCLAPI_BASE};
use crate::download::{verify_file_sha1, DownloadPool, DownloadProgress};
use crate::error::LauncherError;
use crate::minecraft::installer::vanilla::{
    collect_library_download_items, ensure_vanilla_installed,
};
use crate::minecraft::installer::LoaderVersionOption;
use crate::minecraft::manifest::{maven_coord_to_relative_path, Library, VersionJson};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeDataEntry {
    pub client: String,
    pub server: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeProcessor {
    pub sides: Option<Vec<String>>,
    pub jar: String,
    #[serde(default)]
    pub classpath: Vec<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub outputs: HashMap<String, String>,
}

#[derive(Deserialize)]
struct ModernInstallProfile {
    #[serde(default)]
    data: HashMap<String, ForgeDataEntry>,
    #[serde(default)]
    processors: Vec<ForgeProcessor>,
    #[serde(default)]
    libraries: Vec<Library>,
}

pub fn filter_client_processors(processors: &[ForgeProcessor]) -> Vec<&ForgeProcessor> {
    processors
        .iter()
        .filter(|p| match &p.sides {
            None => true,
            Some(sides) if sides.is_empty() => true,
            Some(sides) => sides.iter().any(|s| s.eq_ignore_ascii_case("client")),
        })
        .collect()
}

fn resolve_data_value(
    raw: &str,
    mc_root: &Path,
    extracted_dir: &Path,
) -> Result<String, LauncherError> {
    if raw.starts_with('[') && raw.ends_with(']') {
        let coord = &raw[1..raw.len() - 1];
        let rel = maven_coord_to_relative_path(coord)?;
        return Ok(mc_root
            .join("libraries")
            .join(rel)
            .to_string_lossy()
            .to_string());
    }
    if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
        return Ok(raw[1..raw.len() - 1].to_string());
    }
    if let Some(rel) = raw.strip_prefix('/') {
        let mut p = extracted_dir.to_path_buf();
        for seg in rel.split('/') {
            if !seg.is_empty() {
                p.push(seg);
            }
        }
        return Ok(p.to_string_lossy().to_string());
    }
    Ok(raw.to_string())
}

pub fn resolve_processor_token(
    token: &str,
    data: &HashMap<String, ForgeDataEntry>,
    mc_root: &Path,
    mc_jar: &Path,
    extracted_dir: &Path,
) -> Result<String, LauncherError> {
    resolve_processor_token_full(
        token,
        data,
        mc_root,
        mc_jar,
        extracted_dir,
        Path::new(""),
        "",
    )
}

pub fn resolve_processor_token_full(
    token: &str,
    data: &HashMap<String, ForgeDataEntry>,
    mc_root: &Path,
    mc_jar: &Path,
    extracted_dir: &Path,
    installer_jar: &Path,
    mc_version: &str,
) -> Result<String, LauncherError> {
    if token.starts_with('\'') && token.ends_with('\'') && token.len() >= 2 {
        return Ok(token[1..token.len() - 1].to_string());
    }
    if token.starts_with('[') && token.ends_with(']') {
        let coord = &token[1..token.len() - 1];
        let rel = maven_coord_to_relative_path(coord)?;
        return Ok(mc_root
            .join("libraries")
            .join(rel)
            .to_string_lossy()
            .to_string());
    }
    if token.starts_with('{') && token.ends_with('}') && token.len() >= 2 {
        let key = &token[1..token.len() - 1];
        return match key {
            "MINECRAFT_JAR" => Ok(mc_jar.to_string_lossy().to_string()),
            "SIDE" => Ok("client".to_string()),
            "ROOT" => Ok(mc_root.to_string_lossy().to_string()),
            "LIBRARY_DIR" => Ok(mc_root.join("libraries").to_string_lossy().to_string()),
            "INSTALLER" => Ok(installer_jar.to_string_lossy().to_string()),
            "MINECRAFT_VERSION" => Ok(mc_version.to_string()),
            other => {
                let entry = data.get(other).ok_or_else(|| {
                    LauncherError::Install(format!("Forge install_profile 缺少数据键: {other}"))
                })?;
                resolve_data_value(&entry.client, mc_root, extracted_dir)
            }
        };
    }
    Ok(token.to_string())
}

pub fn extract_legacy_v1_version_json(
    install_profile_raw: &str,
    custom_id: &str,
) -> Result<serde_json::Value, LauncherError> {
    let val: serde_json::Value = serde_json::from_str(install_profile_raw)?;
    let mut ver = val
        .get("versionInfo")
        .cloned()
        .ok_or_else(|| LauncherError::Install("旧版 Forge install_profile 缺少 versionInfo".into()))?;
    if let Some(obj) = ver.as_object_mut() {
        obj.insert("id".into(), serde_json::Value::String(custom_id.to_string()));
    }
    Ok(ver)
}

#[derive(Deserialize)]
struct BmclForgeEntry {
    version: String,
}

fn parse_maven_metadata_versions(xml: &str) -> Vec<String> {
    let mut versions = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<version>") {
        let after = &rest[start + 9..];
        if let Some(end) = after.find("</version>") {
            versions.push(after[..end].trim().to_string());
            rest = &after[end + 10..];
        } else {
            break;
        }
    }
    versions
}

pub async fn list_forge_versions(
    client: &reqwest::Client,
    mc_version: &str,
    source: DownloadSource,
) -> Result<Vec<LoaderVersionOption>, LauncherError> {
    if source == DownloadSource::Bmclapi {
        let url = format!("{BMCLAPI_BASE}/forge/minecraft/{mc_version}");
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(mut entries) = resp.json::<Vec<BmclForgeEntry>>().await {
                    entries.reverse();
                    return Ok(entries
                        .into_iter()
                        .map(|e| LoaderVersionOption {
                            version: e.version,
                            stable: true,
                        })
                        .collect());
                }
            }
        }
    }

    let meta_url = "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
    let candidates = candidate_urls(meta_url, source);
    for (idx, url) in candidates.iter().enumerate() {
        let is_last = idx + 1 == candidates.len();
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(xml) = resp.text().await {
                    let parsed = parse_maven_metadata_versions(&xml);
                    if parsed.is_empty() && !is_last {
                        continue;
                    }
                    let prefix = format!("{mc_version}-");
                    let mut matched: Vec<LoaderVersionOption> = parsed
                        .into_iter()
                        .filter_map(|v| {
                            v.strip_prefix(&prefix).map(|ver| LoaderVersionOption {
                                version: ver.to_string(),
                                stable: true,
                            })
                        })
                        .collect();
                    matched.reverse();
                    return Ok(matched);
                }
            }
        }
    }

    Err(LauncherError::Install(format!(
        "获取 MC {mc_version} 的 Forge 版本列表失败"
    )))
}

pub fn neoforge_installer_url(mc_version: &str, loader_version: &str) -> String {
    if mc_version == "1.20.1" {
        let full_ver = if loader_version.starts_with("1.20.1-") {
            loader_version.to_string()
        } else {
            format!("1.20.1-{loader_version}")
        };
        format!(
            "https://maven.neoforged.net/releases/net/neoforged/forge/{full_ver}/forge-{full_ver}-installer.jar"
        )
    } else {
        format!(
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/{loader_version}/neoforge-{loader_version}-installer.jar"
        )
    }
}

fn neoforge_prefix_for_mc(mc_version: &str) -> Option<String> {
    let mut parts = mc_version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch = parts.next().unwrap_or("0");
    if major != "1" {
        return None;
    }
    Some(format!("{minor}.{patch}."))
}

pub async fn list_neoforge_versions(
    client: &reqwest::Client,
    mc_version: &str,
    source: DownloadSource,
) -> Result<Vec<LoaderVersionOption>, LauncherError> {
    if source == DownloadSource::Bmclapi {
        let url = format!("{BMCLAPI_BASE}/neoforge/list/{mc_version}");
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(mut entries) = resp.json::<Vec<BmclForgeEntry>>().await {
                    if !entries.is_empty() {
                        entries.reverse();
                        return Ok(entries
                            .into_iter()
                            .map(|e| {
                                let stable =
                                    !e.version.contains("beta") && !e.version.contains("alpha");
                                LoaderVersionOption {
                                    version: e.version,
                                    stable,
                                }
                            })
                            .collect());
                    }
                }
            }
        }
    }

    let (meta_url, filter_prefix, strip_mc_prefix) = if mc_version == "1.20.1" {
        (
            "https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml",
            "1.20.1-47.1.".to_string(),
            true,
        )
    } else {
        (
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
            neoforge_prefix_for_mc(mc_version).unwrap_or_default(),
            false,
        )
    };

    let candidates = candidate_urls(meta_url, source);
    for (idx, url) in candidates.iter().enumerate() {
        let is_last = idx + 1 == candidates.len();
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(xml) = resp.text().await {
                    let parsed = parse_maven_metadata_versions(&xml);
                    if parsed.is_empty() && !is_last {
                        continue;
                    }
                    let mut matched: Vec<LoaderVersionOption> = parsed
                        .into_iter()
                        .filter(|v| !filter_prefix.is_empty() && v.starts_with(&filter_prefix))
                        .map(|v| {
                            let ver = if strip_mc_prefix {
                                v.strip_prefix("1.20.1-").unwrap_or(&v).to_string()
                            } else {
                                v
                            };
                            let stable = !ver.contains("beta") && !ver.contains("alpha");
                            LoaderVersionOption {
                                version: ver,
                                stable,
                            }
                        })
                        .collect();
                    matched.reverse();
                    return Ok(matched);
                }
            }
        }
    }

    Err(LauncherError::Install(format!(
        "获取 MC {mc_version} 的 NeoForge 版本列表失败"
    )))
}

fn read_jar_main_class(jar_path: &Path) -> Result<String, LauncherError> {
    let file = std::fs::File::open(jar_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut mf = archive
        .by_name("META-INF/MANIFEST.MF")
        .map_err(|_| LauncherError::Install(format!("JAR 缺少 MANIFEST.MF: {}", jar_path.display())))?;
    let mut content = String::new();
    mf.read_to_string(&mut content)?;

    // Unfold RFC 822 style manifest continuation lines
    let mut unfolded = String::new();
    for line in content.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(cont) = line.strip_prefix(' ') {
            unfolded.push_str(cont);
        } else {
            if !unfolded.is_empty() {
                unfolded.push('\n');
            }
            unfolded.push_str(line);
        }
    }
    for line in unfolded.lines() {
        if let Some(val) = line.strip_prefix("Main-Class:") {
            return Ok(val.trim().to_string());
        }
    }
    Err(LauncherError::Install(format!(
        "无法在 {} 的 MANIFEST.MF 中找到 Main-Class",
        jar_path.display()
    )))
}

fn java_cli_from_launch_path(java_path: &Path) -> PathBuf {
    if let Some(name) = java_path.file_name().and_then(|s| s.to_str()) {
        if name.eq_ignore_ascii_case("javaw.exe") {
            let cli = java_path.with_file_name("java.exe");
            if cli.exists() {
                return cli;
            }
        }
    }
    java_path.to_path_buf()
}

pub async fn install_forge_or_neoforge(
    client: &reqwest::Client,
    pool: &DownloadPool,
    mc_root: &Path,
    mc_version: &str,
    loader_version: &str,
    is_neoforge: bool,
    custom_version_id: &str,
    java_path: &Path,
    task_id: &str,
    source: DownloadSource,
    cancel: CancellationToken,
    on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
) -> Result<String, LauncherError> {
    // 1. Ensure Vanilla base installed
    ensure_vanilla_installed(
        client,
        pool,
        mc_root,
        mc_version,
        mc_version,
        task_id,
        cancel.clone(),
        Arc::clone(&on_progress),
    )
    .await?;

    // 2. Download installer JAR into a fresh temp directory (cleaned up automatically on exit)
    struct TempDirGuard(PathBuf);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let work_dir = mc_root
        .join("versions")
        .join(custom_version_id)
        .join(".installer_tmp");
    if work_dir.exists() {
        let _ = tokio::fs::remove_dir_all(&work_dir).await;
    }
    tokio::fs::create_dir_all(&work_dir).await?;
    let _cleanup_guard = TempDirGuard(work_dir.clone());
    let installer_jar = work_dir.join("installer.jar");

    let official_installer_url = if is_neoforge {
        neoforge_installer_url(mc_version, loader_version)
    } else {
        let full_ver = if loader_version.starts_with(&format!("{mc_version}-")) {
            loader_version.to_string()
        } else {
            format!("{mc_version}-{loader_version}")
        };
        format!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/{full_ver}/forge-{full_ver}-installer.jar"
        )
    };

    let candidates = candidate_urls(&official_installer_url, source);
    on_progress(DownloadProgress {
        task_id: task_id.into(),
        stage: if is_neoforge {
            "下载 NeoForge 安装器".into()
        } else {
            "下载 Forge 安装器".into()
        },
        completed_files: 0,
        total_files: 1,
        downloaded_bytes: 0,
        total_bytes: 0,
        speed_bytes_per_sec: 0,
    });
    pool.download_item_with_candidates(&candidates, &installer_jar, None, &cancel)
        .await?;

    // 3. Extract installer zip contents (install_profile.json, version.json, data/*, maven/*)
    let extracted_dir = work_dir.join("extracted");
    let (install_profile_raw, version_json_raw) = {
        let file = std::fs::File::open(&installer_jar)?;
        let mut archive = zip::ZipArchive::new(file)?;
        let mut profile_str = String::new();
        {
            let mut f = archive
                .by_name("install_profile.json")
                .map_err(|_| LauncherError::Install("安装器压缩包缺少 install_profile.json".into()))?;
            f.read_to_string(&mut profile_str)?;
        }

        let version_str = match archive.by_name("version.json") {
            Ok(mut f) => {
                let mut s = String::new();
                f.read_to_string(&mut s)?;
                Some(s)
            }
            Err(_) => None,
        };

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i)?;
            if entry.is_dir() {
                continue;
            }
            let Some(enclosed) = entry.enclosed_name() else {
                continue;
            };
            let name = enclosed.to_string_lossy().replace('\\', "/");
            if name.starts_with("data/") {
                let out = extracted_dir.join(&enclosed);
                if let Some(p) = out.parent() {
                    std::fs::create_dir_all(p)?;
                }
                let mut out_f = std::fs::File::create(&out)?;
                std::io::copy(&mut entry, &mut out_f)?;
            } else if let Some(rel_maven) = name.strip_prefix("maven/") {
                let out = mc_root.join("libraries").join(rel_maven);
                if let Some(p) = out.parent() {
                    std::fs::create_dir_all(p)?;
                }
                let mut out_f = std::fs::File::create(&out)?;
                std::io::copy(&mut entry, &mut out_f)?;
            }
        }
        (profile_str, version_str)
    };

    let raw_profile_val: serde_json::Value = serde_json::from_str(&install_profile_raw)?;

    // Branch: Legacy v1 vs Modern v2
    if raw_profile_val.get("versionInfo").is_some() && version_json_raw.is_none() {
        let ver_val = extract_legacy_v1_version_json(&install_profile_raw, custom_version_id)?;
        if let Some(install_obj) = raw_profile_val.get("install") {
            if let (Some(file_path), Some(coord)) = (
                install_obj.get("filePath").and_then(|v| v.as_str()),
                install_obj.get("path").and_then(|v| v.as_str()),
            ) {
                let file = std::fs::File::open(&installer_jar)?;
                let mut archive = zip::ZipArchive::new(file)?;
                if let Ok(mut universal) = archive.by_name(file_path) {
                    let rel = maven_coord_to_relative_path(coord)?;
                    let dest = mc_root.join("libraries").join(rel);
                    if let Some(p) = dest.parent() {
                        std::fs::create_dir_all(p)?;
                    }
                    let mut out_f = std::fs::File::create(&dest)?;
                    std::io::copy(&mut universal, &mut out_f)?;
                };
            }
        }

        let ver_dir = mc_root.join("versions").join(custom_version_id);
        tokio::fs::create_dir_all(&ver_dir).await?;
        tokio::fs::write(
            ver_dir.join(format!("{custom_version_id}.json")),
            serde_json::to_vec_pretty(&ver_val)?,
        )
        .await?;

        let parsed: VersionJson = serde_json::from_value(ver_val)?;
        let lib_items = collect_library_download_items(
            &parsed.libraries,
            mc_root,
            "https://maven.minecraftforge.net/",
        )?;
        if !lib_items.is_empty() {
            let cb = Arc::clone(&on_progress);
            pool.download_batch(task_id, "下载 Forge 依赖库", lib_items, cancel, move |p| {
                cb(p)
            })
            .await?;
        }
        let _ = tokio::fs::remove_dir_all(&work_dir).await;
        return Ok(custom_version_id.to_string());
    }

    // Modern Forge (1.12.2+) & NeoForge
    let profile: ModernInstallProfile = serde_json::from_value(raw_profile_val)?;
    let version_raw = version_json_raw
        .ok_or_else(|| LauncherError::Install("现代安装器缺少 version.json".into()))?;
    let mut ver_val: serde_json::Value = serde_json::from_str(&version_raw)?;
    if let Some(obj) = ver_val.as_object_mut() {
        obj.insert(
            "id".into(),
            serde_json::Value::String(custom_version_id.to_string()),
        );
    }
    let parsed_ver: VersionJson = serde_json::from_value(ver_val.clone())?;

    let default_repo = if is_neoforge {
        "https://maven.neoforged.net/releases/"
    } else {
        "https://maven.minecraftforge.net/"
    };
    let mut all_libs = profile.libraries.clone();
    all_libs.extend(parsed_ver.libraries.clone());
    let lib_items = collect_library_download_items(&all_libs, mc_root, default_repo)?;
    if !lib_items.is_empty() {
        let cb = Arc::clone(&on_progress);
        pool.download_batch(
            task_id,
            if is_neoforge {
                "下载 NeoForge 依赖库"
            } else {
                "下载 Forge 依赖库"
            },
            lib_items,
            cancel.clone(),
            move |p| cb(p),
        )
        .await?;
    }

    // Execute client processors sequentially
    let client_procs = filter_client_processors(&profile.processors);
    let mc_jar = mc_root
        .join("versions")
        .join(mc_version)
        .join(format!("{mc_version}.jar"));
    let java_cli = java_cli_from_launch_path(java_path);
    let total_procs = client_procs.len();

    for (idx, proc_def) in client_procs.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(LauncherError::Cancelled);
        }
        on_progress(DownloadProgress {
            task_id: task_id.into(),
            stage: format!("运行加载器处理器 ({}/{})", idx + 1, total_procs),
            completed_files: idx,
            total_files: total_procs,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bytes_per_sec: 0,
        });

        // Skip processor if all declared outputs already exist and match SHA-1
        if !proc_def.outputs.is_empty() {
            let mut all_valid = true;
            for (k_tok, sha_tok) in &proc_def.outputs {
                let out_path_str = resolve_processor_token_full(
                    k_tok,
                    &profile.data,
                    mc_root,
                    &mc_jar,
                    &extracted_dir,
                    &installer_jar,
                    mc_version,
                )?;
                let expected_sha = resolve_processor_token_full(
                    sha_tok,
                    &profile.data,
                    mc_root,
                    &mc_jar,
                    &extracted_dir,
                    &installer_jar,
                    mc_version,
                )?;
                if !verify_file_sha1(Path::new(&out_path_str), &expected_sha).unwrap_or(false) {
                    all_valid = false;
                    break;
                }
            }
            if all_valid {
                continue;
            }
        }

        let jar_rel = maven_coord_to_relative_path(&proc_def.jar)?;
        let proc_jar_path = mc_root.join("libraries").join(jar_rel);
        let main_class = read_jar_main_class(&proc_jar_path)?;

        let mut cp_entries = vec![proc_jar_path.to_string_lossy().to_string()];
        for cp_coord in &proc_def.classpath {
            let rel = maven_coord_to_relative_path(cp_coord)?;
            cp_entries.push(
                mc_root
                    .join("libraries")
                    .join(rel)
                    .to_string_lossy()
                    .to_string(),
            );
        }
        let cp_str = cp_entries.join(";");

        let mut resolved_args = Vec::with_capacity(proc_def.args.len());
        for tok in &proc_def.args {
            resolved_args.push(resolve_processor_token_full(
                tok,
                &profile.data,
                mc_root,
                &mc_jar,
                &extracted_dir,
                &installer_jar,
                mc_version,
            )?);
        }

        let java_bin = java_cli.clone();
        let output = tokio::task::spawn_blocking(move || {
            let mut cmd = Command::new(&java_bin);
            cmd.arg("-cp").arg(&cp_str).arg(&main_class).args(&resolved_args);
            #[cfg(windows)]
            cmd.creation_flags(CREATE_NO_WINDOW);
            cmd.output()
        })
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(LauncherError::Install(format!(
                "加载器处理器 {} 执行失败 (exit {:?}): {}\n{}",
                proc_def.jar,
                output.status.code(),
                stderr.trim(),
                stdout.trim()
            )));
        }

        for (k_tok, sha_tok) in &proc_def.outputs {
            let out_path_str = resolve_processor_token_full(
                k_tok,
                &profile.data,
                mc_root,
                &mc_jar,
                &extracted_dir,
                &installer_jar,
                mc_version,
            )?;
            let expected_sha = resolve_processor_token_full(
                sha_tok,
                &profile.data,
                mc_root,
                &mc_jar,
                &extracted_dir,
                &installer_jar,
                mc_version,
            )?;
            if !verify_file_sha1(Path::new(&out_path_str), &expected_sha)? {
                return Err(LauncherError::Install(format!(
                    "加载器处理器输出校验失败: {out_path_str}"
                )));
            }
        }
    }

    // Write final version JSON
    let ver_dir = mc_root.join("versions").join(custom_version_id);
    tokio::fs::create_dir_all(&ver_dir).await?;
    tokio::fs::write(
        ver_dir.join(format!("{custom_version_id}.json")),
        serde_json::to_vec_pretty(&ver_val)?,
    )
    .await?;

    let _ = tokio::fs::remove_dir_all(&work_dir).await;
    Ok(custom_version_id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn forge_processor_token_resolution_and_side_filtering() {
        let mut data = HashMap::new();
        data.insert(
            "BINPATCH".into(),
            ForgeDataEntry {
                client: "/data/client.lzma".into(),
                server: Some("/data/server.lzma".into()),
            },
        );
        data.insert(
            "MAPPINGS".into(),
            ForgeDataEntry {
                client: "[net.minecraftforge:srgutils:0.5.4]".into(),
                server: None,
            },
        );
        let mc_root = PathBuf::from(r"C:\mc");
        let mc_jar = PathBuf::from(r"C:\mc\versions\1.20.1\1.20.1.jar");
        let extracted = PathBuf::from(r"C:\tmp\forge");

        assert_eq!(
            resolve_processor_token("{MINECRAFT_JAR}", &data, &mc_root, &mc_jar, &extracted)
                .unwrap(),
            r"C:\mc\versions\1.20.1\1.20.1.jar"
        );
        assert_eq!(
            resolve_processor_token("{SIDE}", &data, &mc_root, &mc_jar, &extracted).unwrap(),
            "client"
        );
        assert_eq!(
            resolve_processor_token("{BINPATCH}", &data, &mc_root, &mc_jar, &extracted).unwrap(),
            extracted.join("data").join("client.lzma").to_string_lossy()
        );
        assert_eq!(
            resolve_processor_token("{MAPPINGS}", &data, &mc_root, &mc_jar, &extracted).unwrap(),
            mc_root
                .join("libraries")
                .join("net/minecraftforge/srgutils/0.5.4/srgutils-0.5.4.jar")
                .to_string_lossy()
        );
        assert_eq!(
            resolve_processor_token("'literal'", &data, &mc_root, &mc_jar, &extracted).unwrap(),
            "literal"
        );

        let procs = vec![
            ForgeProcessor {
                sides: None,
                jar: "a:b:1".into(),
                classpath: vec![],
                args: vec![],
                outputs: HashMap::new(),
            },
            ForgeProcessor {
                sides: Some(vec!["server".into()]),
                jar: "a:server:1".into(),
                classpath: vec![],
                args: vec![],
                outputs: HashMap::new(),
            },
            ForgeProcessor {
                sides: Some(vec!["client".into()]),
                jar: "a:client:1".into(),
                classpath: vec![],
                args: vec![],
                outputs: HashMap::new(),
            },
        ];
        let filtered = filter_client_processors(&procs);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].jar, "a:b:1");
        assert_eq!(filtered[1].jar, "a:client:1");
    }

    #[test]
    fn forge_legacy_v1_profile_extracts_version_json() {
        let raw = serde_json::json!({
            "install": {
                "profileName": "forge",
                "target": "1.7.10-Forge10.13.4.1614",
                "path": "net.minecraftforge:forge:1.7.10-10.13.4.1614",
                "filePath": "forge-1.7.10-10.13.4.1614-universal.jar"
            },
            "versionInfo": {
                "id": "1.7.10-Forge10.13.4.1614",
                "inheritsFrom": "1.7.10",
                "mainClass": "net.minecraft.launchwrapper.Launch",
                "libraries": [{ "name": "net.minecraftforge:forge:1.7.10-10.13.4.1614" }]
            }
        })
        .to_string();

        let extracted = extract_legacy_v1_version_json(&raw, "1.7.10-MyForge").unwrap();
        assert_eq!(extracted["id"], "1.7.10-MyForge");
        assert_eq!(extracted["inheritsFrom"], "1.7.10");
        assert_eq!(extracted["libraries"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn forge_resolves_installer_and_mc_version_tokens_and_neoforge_1201_url() {
        let data = HashMap::new();
        let mc_root = PathBuf::from(r"C:\mc");
        let mc_jar = PathBuf::from(r"C:\mc\versions\1.20.1\1.20.1.jar");
        let extracted = PathBuf::from(r"C:\tmp\forge");
        let installer_jar = PathBuf::from(r"C:\tmp\installer.jar");

        assert_eq!(
            resolve_processor_token_full(
                "{INSTALLER}",
                &data,
                &mc_root,
                &mc_jar,
                &extracted,
                &installer_jar,
                "1.20.1"
            )
            .unwrap(),
            r"C:\tmp\installer.jar"
        );
        assert_eq!(
            resolve_processor_token_full(
                "{MINECRAFT_VERSION}",
                &data,
                &mc_root,
                &mc_jar,
                &extracted,
                &installer_jar,
                "1.20.1"
            )
            .unwrap(),
            "1.20.1"
        );
        assert_eq!(
            neoforge_installer_url("1.20.1", "47.1.106"),
            "https://maven.neoforged.net/releases/net/neoforged/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"
        );
        assert_eq!(
            neoforge_installer_url("1.21.4", "21.4.12"),
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.4.12/neoforge-21.4.12-installer.jar"
        );
    }
}
