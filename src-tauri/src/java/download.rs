use crate::config::models::DownloadSource;
use crate::download::mirror::candidate_urls;
use crate::download::pool::{DownloadItem, DownloadPool, DownloadProgress};
use crate::error::LauncherError;
use crate::java::{parse_major_version, probe_java_executable, JavaInstallation};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;

pub const MOJANG_JAVA_RUNTIMES_URL: &str =
    "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeComponentEntry {
    pub manifest: RuntimeManifestRef,
    #[serde(default)]
    pub version: RuntimeVersionInfo,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeManifestRef {
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuntimeVersionInfo {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeManifest {
    pub files: HashMap<String, RuntimeFileEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeFileEntry {
    #[serde(rename = "type")]
    pub entry_type: String,
    #[serde(default)]
    pub downloads: Option<RuntimeFileDownloads>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeFileDownloads {
    #[serde(default)]
    pub raw: Option<RuntimeRawDownload>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeRawDownload {
    pub sha1: String,
    #[serde(default)]
    pub size: Option<u64>,
    pub url: String,
}

fn platform_key() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "windows-arm64"
    } else {
        "windows-x64"
    }
}

fn canonical_components_for_major(major: u32) -> &'static [&'static str] {
    match major {
        8 => &["jre-legacy"],
        16 => &["java-runtime-alpha"],
        17 => &["java-runtime-gamma", "java-runtime-beta"],
        21 => &["java-runtime-delta"],
        _ => &[],
    }
}

pub fn select_runtime_component(
    platform_map: &HashMap<String, Vec<RuntimeComponentEntry>>,
    required_major: u32,
) -> Option<(String, RuntimeComponentEntry)> {
    for &key in canonical_components_for_major(required_major) {
        if let Some(entries) = platform_map.get(key) {
            if let Some(first) = entries.first() {
                if !first.manifest.url.trim().is_empty() {
                    let ver_ok = first.version.name.trim().is_empty()
                        || parse_major_version(&first.version.name) == Some(required_major);
                    if ver_ok {
                        return Some((key.to_string(), first.clone()));
                    }
                }
            }
        }
    }

    let mut sorted_keys: Vec<&String> = platform_map.keys().collect();
    sorted_keys.sort();
    for key in sorted_keys {
        if let Some(entries) = platform_map.get(key) {
            for entry in entries {
                if !entry.manifest.url.trim().is_empty()
                    && parse_major_version(&entry.version.name) == Some(required_major)
                {
                    return Some((key.clone(), entry.clone()));
                }
            }
        }
    }

    None
}

pub fn safe_join_runtime_path(base: &Path, rel: &str) -> Result<PathBuf, LauncherError> {
    let mut out = base.to_path_buf();
    let mut pushed = false;
    for seg in rel.split(['/', '\\']) {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains(':') || seg.contains('\0') {
            return Err(LauncherError::InvalidInput(format!(
                "Java 运行时清单包含非法路径: {rel}"
            )));
        }
        out.push(seg);
        pushed = true;
    }
    if !pushed {
        return Err(LauncherError::InvalidInput(format!(
            "Java 运行时清单包含空路径: {rel}"
        )));
    }
    Ok(out)
}

async fn fetch_json_with_fallback<T: DeserializeOwned>(
    client: &reqwest::Client,
    official_url: &str,
    source: DownloadSource,
    cancel: &CancellationToken,
) -> Result<T, LauncherError> {
    let candidates = candidate_urls(official_url, source);
    let mut last_err: Option<LauncherError> = None;

    for url in candidates {
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(LauncherError::Cancelled),
            res = client.get(&url).send() => res,
        };
        match resp {
            Ok(r) if r.status().is_success() => {
                let parsed = tokio::select! {
                    _ = cancel.cancelled() => return Err(LauncherError::Cancelled),
                    res = r.json::<T>() => res,
                };
                match parsed {
                    Ok(v) => return Ok(v),
                    Err(e) => last_err = Some(LauncherError::from(e)),
                }
            }
            Ok(r) => {
                last_err = Some(LauncherError::Install(format!(
                    "请求 {url} 返回 HTTP {}",
                    r.status().as_u16()
                )));
            }
            Err(e) => {
                last_err = Some(LauncherError::from(e));
            }
        }
    }

    Err(last_err.unwrap_or_else(|| LauncherError::Java("无法获取 Java 运行时清单".into())))
}

pub async fn download_java_runtime_with_url<F>(
    client: &reqwest::Client,
    pool: &DownloadPool,
    source: DownloadSource,
    all_runtimes_url: &str,
    runtimes_dir: &Path,
    task_id: &str,
    major_version: u32,
    cancel: CancellationToken,
    on_progress: F,
) -> Result<PathBuf, LauncherError>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    on_progress(DownloadProgress {
        task_id: task_id.to_string(),
        stage: format!("正在获取 Java {major_version} 运行时清单..."),
        completed_files: 0,
        total_files: 0,
        downloaded_bytes: 0,
        total_bytes: 0,
        speed_bytes_per_sec: 0,
    });

    let all: HashMap<String, HashMap<String, Vec<RuntimeComponentEntry>>> =
        fetch_json_with_fallback(client, all_runtimes_url, source, &cancel).await?;

    let pkey = platform_key();
    let platform_map = all.get(pkey).ok_or_else(|| {
        LauncherError::Java(format!("Mojang 运行时清单中未找到平台 {pkey} 的条目"))
    })?;

    let (_comp_name, entry) = select_runtime_component(platform_map, major_version).ok_or_else(|| {
        LauncherError::Java(format!(
            "Mojang 官方源暂未提供 Java {major_version} 运行时，请手动安装 Eclipse Temurin Java {major_version} 或在设置中指定路径"
        ))
    })?;

    let ver_label = if entry.version.name.trim().is_empty() {
        major_version.to_string()
    } else {
        entry.version.name.clone()
    };

    let manifest: RuntimeManifest =
        fetch_json_with_fallback(client, &entry.manifest.url, source, &cancel).await?;

    let dest_root = runtimes_dir.join(format!("java-{major_version}"));
    tokio::fs::create_dir_all(&dest_root).await?;

    let mut dirs_to_create = Vec::new();
    let mut items = Vec::new();

    for (rel_path, file_entry) in manifest.files {
        let target = safe_join_runtime_path(&dest_root, &rel_path)?;
        if file_entry.entry_type.eq_ignore_ascii_case("directory") {
            dirs_to_create.push(target);
        } else if file_entry.entry_type.eq_ignore_ascii_case("file") {
            if let Some(raw) = file_entry.downloads.and_then(|d| d.raw) {
                items.push(DownloadItem {
                    url: raw.url,
                    dest: target,
                    sha1: Some(raw.sha1),
                    size: raw.size,
                });
            }
        }
    }

    for dir in dirs_to_create {
        tokio::fs::create_dir_all(&dir).await?;
    }

    let stage = format!("正在下载 Java {major_version} ({ver_label})...");
    pool.download_batch(task_id, &stage, items, cancel, on_progress)
        .await?;

    Ok(dest_root)
}

pub async fn download_java_runtime<F>(
    client: &reqwest::Client,
    pool: &DownloadPool,
    source: DownloadSource,
    runtimes_dir: &Path,
    task_id: &str,
    major_version: u32,
    cancel: CancellationToken,
    on_progress: F,
) -> Result<JavaInstallation, LauncherError>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    let dest_root = download_java_runtime_with_url(
        client,
        pool,
        source,
        MOJANG_JAVA_RUNTIMES_URL,
        runtimes_dir,
        task_id,
        major_version,
        cancel,
        on_progress,
    )
    .await?;

    let javaw = dest_root.join("bin").join("javaw.exe");
    let java_exe = dest_root.join("bin").join("java.exe");
    let probe_target = if javaw.is_file() { javaw } else { java_exe };

    tokio::task::spawn_blocking(move || probe_java_executable(&probe_target))
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha1::{Digest, Sha1};
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn select_runtime_component_picks_canonical_and_dynamic_majors() {
        let mut map = HashMap::new();
        map.insert(
            "jre-legacy".into(),
            vec![RuntimeComponentEntry {
                manifest: RuntimeManifestRef {
                    url: "https://example.com/jre8.json".into(),
                    sha1: None,
                    size: None,
                },
                version: RuntimeVersionInfo {
                    name: "8u51".into(),
                },
            }],
        );
        map.insert(
            "java-runtime-delta".into(),
            vec![RuntimeComponentEntry {
                manifest: RuntimeManifestRef {
                    url: "https://example.com/jre21.json".into(),
                    sha1: None,
                    size: None,
                },
                version: RuntimeVersionInfo {
                    name: "21.0.3".into(),
                },
            }],
        );
        map.insert(
            "java-runtime-epsilon".into(),
            vec![RuntimeComponentEntry {
                manifest: RuntimeManifestRef {
                    url: "https://example.com/jre25.json".into(),
                    sha1: None,
                    size: None,
                },
                version: RuntimeVersionInfo {
                    name: "25.0.1".into(),
                },
            }],
        );

        let (k8, _) = select_runtime_component(&map, 8).unwrap();
        assert_eq!(k8, "jre-legacy");
        let (k21, _) = select_runtime_component(&map, 21).unwrap();
        assert_eq!(k21, "java-runtime-delta");
        let (k25, _) = select_runtime_component(&map, 25).unwrap();
        assert_eq!(k25, "java-runtime-epsilon");
        assert!(select_runtime_component(&map, 99).is_none());
    }

    #[test]
    fn safe_join_runtime_path_rejects_traversal() {
        let base = Path::new(r"C:\runtimes\java-21");
        assert!(safe_join_runtime_path(base, "bin/javaw.exe").is_ok());
        assert!(safe_join_runtime_path(base, "../evil.exe").is_err());
        assert!(safe_join_runtime_path(base, r"C:\evil.exe").is_err());
        assert!(safe_join_runtime_path(base, "").is_err());
    }

    #[tokio::test]
    async fn downloads_runtime_files_with_sha1_verification() {
        let server = MockServer::start().await;
        let release_bytes = b"JAVA_VERSION=\"21.0.3\"\nIMPLEMENTOR=\"Microsoft\"\nOS_ARCH=\"amd64\"\n";
        let javaw_bytes = b"MZ-MOCK-JAVAW";
        let release_sha1 = hex::encode(Sha1::digest(release_bytes));
        let javaw_sha1 = hex::encode(Sha1::digest(javaw_bytes));

        let pkey = platform_key();
        let all_json = serde_json::json!({
            pkey: {
                "java-runtime-delta": [{
                    "manifest": {
                        "url": format!("{}/manifest.json", server.uri())
                    },
                    "version": { "name": "21.0.3" }
                }]
            }
        });

        let manifest_json = serde_json::json!({
            "files": {
                "bin": { "type": "directory" },
                "release": {
                    "type": "file",
                    "downloads": {
                        "raw": {
                            "sha1": release_sha1,
                            "size": release_bytes.len(),
                            "url": format!("{}/files/release", server.uri())
                        }
                    }
                },
                "bin/javaw.exe": {
                    "type": "file",
                    "downloads": {
                        "raw": {
                            "sha1": javaw_sha1,
                            "size": javaw_bytes.len(),
                            "url": format!("{}/files/javaw.exe", server.uri())
                        }
                    }
                }
            }
        });

        Mock::given(method("GET"))
            .and(path("/all.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(all_json))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/manifest.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/files/release"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(release_bytes.to_vec()))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/files/javaw.exe"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(javaw_bytes.to_vec()))
            .mount(&server)
            .await;

        let tmp = TempDir::new().unwrap();
        let client = reqwest::Client::new();
        let pool = DownloadPool::new(client.clone(), 4, DownloadSource::Official, 2);

        let dest = download_java_runtime_with_url(
            &client,
            &pool,
            DownloadSource::Official,
            &format!("{}/all.json", server.uri()),
            tmp.path(),
            "java-test",
            21,
            CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap();

        assert!(dest.join("bin").join("javaw.exe").is_file());
        assert!(dest.join("release").is_file());
        let probed = probe_java_executable(&dest.join("bin").join("javaw.exe")).unwrap();
        assert_eq!(probed.major_version, 21);
        assert_eq!(probed.vendor, "Microsoft");
    }
}
