use crate::download::mirror::candidate_urls;
use crate::download::{DownloadItem, DownloadPool, DownloadProgress};
use crate::error::LauncherError;
use crate::minecraft::manifest::{
    fetch_version_manifest, maven_coord_to_relative_path, Library, VersionJson,
};
use crate::minecraft::rules::{evaluate_rules, RuleContext};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const OFFICIAL_ASSETS_BASE: &str = "https://resources.download.minecraft.net";
const OFFICIAL_LIBRARIES_BASE: &str = "https://libraries.minecraft.net/";

#[derive(Deserialize)]
struct AssetIndexDocument {
    objects: HashMap<String, AssetObject>,
}

#[derive(Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

pub fn collect_library_download_items(
    libraries: &[Library],
    mc_root: &Path,
    default_repo_base: &str,
) -> Result<Vec<DownloadItem>, LauncherError> {
    let ctx = RuleContext::windows_x64();
    let lib_root = mc_root.join("libraries");
    let mut items = Vec::new();
    let mut seen_dest = HashSet::new();

    for lib in libraries {
        if let Some(rules) = &lib.rules {
            if !evaluate_rules(rules, &ctx) {
                continue;
            }
        }

        if let Some(downloads) = &lib.downloads {
            if let Some(art) = &downloads.artifact {
                if !art.url.is_empty() {
                    let rel = match &art.path {
                        Some(p) if !p.is_empty() => p.clone(),
                        _ => maven_coord_to_relative_path(&lib.name)?,
                    };
                    let dest = lib_root.join(&rel);
                    if seen_dest.insert(dest.clone()) {
                        items.push(DownloadItem {
                            url: art.url.clone(),
                            dest,
                            sha1: art.sha1.clone(),
                            size: art.size,
                        });
                    }
                }
            }
            if let Some(natives) = &lib.natives {
                if let Some(classifier_tpl) = natives.get("windows") {
                    let classifier = classifier_tpl.replace("${arch}", "64");
                    if let Some(native_dl) = downloads.classifiers.get(&classifier) {
                        if !native_dl.url.is_empty() {
                            let rel = match &native_dl.path {
                                Some(p) if !p.is_empty() => p.clone(),
                                _ => maven_coord_to_relative_path(&format!(
                                    "{}:{classifier}",
                                    lib.name
                                ))?,
                            };
                            let dest = lib_root.join(&rel);
                            if seen_dest.insert(dest.clone()) {
                                items.push(DownloadItem {
                                    url: native_dl.url.clone(),
                                    dest,
                                    sha1: native_dl.sha1.clone(),
                                    size: native_dl.size,
                                });
                            }
                        }
                    }
                }
            }
        } else {
            let rel = maven_coord_to_relative_path(&lib.name)?;
            let dest = lib_root.join(&rel);
            if seen_dest.insert(dest.clone()) {
                let repo = lib
                    .url
                    .as_deref()
                    .unwrap_or(default_repo_base)
                    .trim_end_matches('/');
                items.push(DownloadItem {
                    url: format!("{repo}/{rel}"),
                    dest,
                    sha1: None,
                    size: None,
                });
            }
        }
    }

    Ok(items)
}

pub async fn install_vanilla_from_json(
    client: &reqwest::Client,
    pool: &DownloadPool,
    mc_root: &Path,
    version_id: &str,
    version_json: &VersionJson,
    task_id: &str,
    cancel: CancellationToken,
    on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
) -> Result<(), LauncherError> {
    install_vanilla_from_json_with_assets_base(
        client,
        pool,
        mc_root,
        version_id,
        version_json,
        task_id,
        OFFICIAL_ASSETS_BASE,
        cancel,
        on_progress,
    )
    .await
}

pub async fn install_vanilla_from_json_with_assets_base(
    _client: &reqwest::Client,
    pool: &DownloadPool,
    mc_root: &Path,
    version_id: &str,
    version_json: &VersionJson,
    task_id: &str,
    assets_base_url: &str,
    cancel: CancellationToken,
    on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
) -> Result<(), LauncherError> {
    let ver_dir = mc_root.join("versions").join(version_id);
    tokio::fs::create_dir_all(&ver_dir).await?;

    let mut customized = version_json.clone();
    customized.id = version_id.to_string();
    let json_path = ver_dir.join(format!("{version_id}.json"));
    tokio::fs::write(&json_path, serde_json::to_vec_pretty(&customized)?).await?;

    // 1. Client JAR
    if let Some(client_dl) = customized.downloads.as_ref().and_then(|d| d.client.as_ref()) {
        let client_jar = ver_dir.join(format!("{version_id}.jar"));
        let cb = Arc::clone(&on_progress);
        pool.download_batch(
            task_id,
            "下载游戏核心 JAR",
            vec![DownloadItem {
                url: client_dl.url.clone(),
                dest: client_jar,
                sha1: client_dl.sha1.clone(),
                size: client_dl.size,
            }],
            cancel.clone(),
            move |p| cb(p),
        )
        .await?;
    }

    // 2. Libraries & Natives
    let lib_items =
        collect_library_download_items(&customized.libraries, mc_root, OFFICIAL_LIBRARIES_BASE)?;
    if !lib_items.is_empty() {
        let cb = Arc::clone(&on_progress);
        pool.download_batch(
            task_id,
            "下载运行依赖库",
            lib_items,
            cancel.clone(),
            move |p| cb(p),
        )
        .await?;
    }

    // 3. Logging config
    if let Some(log_file) = customized
        .logging
        .as_ref()
        .and_then(|l| l.client.as_ref())
        .map(|c| &c.file)
    {
        let log_dest = mc_root
            .join("assets")
            .join("log_configs")
            .join(&log_file.id);
        let cb = Arc::clone(&on_progress);
        pool.download_batch(
            task_id,
            "下载日志配置",
            vec![DownloadItem {
                url: log_file.url.clone(),
                dest: log_dest,
                sha1: log_file.sha1.clone(),
                size: log_file.size,
            }],
            cancel.clone(),
            move |p| cb(p),
        )
        .await?;
    }

    // 4. Asset Index & Assets
    if let Some(asset_info) = &customized.asset_index {
        let index_path = mc_root
            .join("assets")
            .join("indexes")
            .join(format!("{}.json", asset_info.id));
        let cb = Arc::clone(&on_progress);
        pool.download_batch(
            task_id,
            "下载资源索引",
            vec![DownloadItem {
                url: asset_info.url.clone(),
                dest: index_path.clone(),
                sha1: asset_info.sha1.clone(),
                size: asset_info.size,
            }],
            cancel.clone(),
            move |p| cb(p),
        )
        .await?;

        let idx_raw = tokio::fs::read_to_string(&index_path).await?;
        let idx_doc: AssetIndexDocument = serde_json::from_str(&idx_raw)?;
        let base = assets_base_url.trim_end_matches('/');
        let mut seen_hashes = HashSet::new();
        let mut asset_items = Vec::with_capacity(idx_doc.objects.len());

        for obj in idx_doc.objects.values() {
            if obj.hash.len() < 2 || !seen_hashes.insert(obj.hash.clone()) {
                continue;
            }
            let prefix = &obj.hash[0..2];
            let dest = mc_root
                .join("assets")
                .join("objects")
                .join(prefix)
                .join(&obj.hash);
            asset_items.push(DownloadItem {
                url: format!("{base}/{prefix}/{}", obj.hash),
                dest,
                sha1: Some(obj.hash.clone()),
                size: Some(obj.size),
            });
        }

        if !asset_items.is_empty() {
            let cb = Arc::clone(&on_progress);
            pool.download_batch(
                task_id,
                "下载游戏资源素材",
                asset_items,
                cancel,
                move |p| cb(p),
            )
            .await?;
        }
    }

    Ok(())
}

pub async fn ensure_vanilla_installed(
    client: &reqwest::Client,
    pool: &DownloadPool,
    mc_root: &Path,
    mc_version: &str,
    target_version_id: &str,
    task_id: &str,
    cancel: CancellationToken,
    on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
) -> Result<VersionJson, LauncherError> {
    let manifest = fetch_version_manifest(client, pool.source()).await?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == mc_version)
        .ok_or_else(|| LauncherError::Install(format!("在清单中找不到 MC 版本 {mc_version}")))?;

    let candidates = candidate_urls(&entry.url, pool.source());
    let mut version_json: Option<VersionJson> = None;
    for url in candidates {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<VersionJson>().await {
                    version_json = Some(parsed);
                    break;
                }
            }
        }
    }
    let version_json = version_json
        .ok_or_else(|| LauncherError::Install(format!("无法下载 MC {mc_version} 版本元数据 JSON")))?;

    install_vanilla_from_json(
        client,
        pool,
        mc_root,
        target_version_id,
        &version_json,
        task_id,
        cancel,
        on_progress,
    )
    .await?;

    Ok(version_json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::models::DownloadSource;
    use sha1::{Digest, Sha1};
    use tempfile::tempdir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn sha1_hex(b: &[u8]) -> String {
        hex::encode(Sha1::digest(b))
    }

    #[tokio::test]
    async fn vanilla_installer_downloads_jar_libraries_and_assets_via_mock() {
        let server = MockServer::start().await;
        let client_bytes = b"fake-mc-client-jar";
        let win_lib_bytes = b"fake-win-lib-jar";
        let asset_bytes = b"fake-sound-ogg";
        let asset_sha = sha1_hex(asset_bytes);
        let asset_prefix = &asset_sha[0..2];

        let asset_index = serde_json::json!({
            "objects": {
                "minecraft/sounds/step.ogg": { "hash": asset_sha, "size": asset_bytes.len() }
            }
        });
        let asset_index_bytes = serde_json::to_vec(&asset_index).unwrap();

        Mock::given(method("GET"))
            .and(path("/client.jar"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(client_bytes))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/win.jar"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(win_lib_bytes))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/index.json"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(asset_index_bytes.clone()))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(format!("/assets/{asset_prefix}/{asset_sha}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(asset_bytes))
            .mount(&server)
            .await;

        let vj: VersionJson = serde_json::from_value(serde_json::json!({
            "id": "1.21.4",
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "assets": "19",
            "downloads": {
                "client": {
                    "url": format!("{}/client.jar", server.uri()),
                    "sha1": sha1_hex(client_bytes),
                    "size": client_bytes.len()
                }
            },
            "assetIndex": {
                "id": "19",
                "url": format!("{}/index.json", server.uri()),
                "sha1": sha1_hex(&asset_index_bytes),
                "size": asset_index_bytes.len()
            },
            "libraries": [
                {
                    "name": "com.example:winlib:1.0",
                    "downloads": {
                        "artifact": {
                            "path": "com/example/winlib/1.0/winlib-1.0.jar",
                            "url": format!("{}/win.jar", server.uri()),
                            "sha1": sha1_hex(win_lib_bytes),
                            "size": win_lib_bytes.len()
                        }
                    }
                },
                {
                    "name": "com.example:osxonly:1.0",
                    "rules": [{ "action": "allow", "os": { "name": "osx" } }],
                    "downloads": {
                        "artifact": {
                            "path": "com/example/osxonly/1.0/osxonly-1.0.jar",
                            "url": "http://127.0.0.1:9/never.jar"
                        }
                    }
                }
            ]
        }))
        .unwrap();

        let dir = tempdir().unwrap();
        let client = reqwest::Client::new();
        let pool = DownloadPool::new(client.clone(), 4, DownloadSource::Official, 1);

        install_vanilla_from_json_with_assets_base(
            &client,
            &pool,
            dir.path(),
            "1.21.4",
            &vj,
            "t-v1",
            &format!("{}/assets", server.uri()),
            CancellationToken::new(),
            Arc::new(|_| {}),
        )
        .await
        .unwrap();

        assert!(dir.path().join("versions/1.21.4/1.21.4.jar").exists());
        assert!(dir.path().join("versions/1.21.4/1.21.4.json").exists());
        assert!(dir
            .path()
            .join("libraries/com/example/winlib/1.0/winlib-1.0.jar")
            .exists());
        assert!(!dir
            .path()
            .join("libraries/com/example/osxonly/1.0/osxonly-1.0.jar")
            .exists());
        assert!(dir
            .path()
            .join(format!("assets/objects/{asset_prefix}/{asset_sha}"))
            .exists());
    }
}
