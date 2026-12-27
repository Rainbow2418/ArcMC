use crate::config::models::DownloadSource;
use crate::download::mirror::candidate_urls;
use crate::download::{DownloadPool, DownloadProgress};
use crate::error::LauncherError;
use crate::minecraft::installer::vanilla::{
    collect_library_download_items, ensure_vanilla_installed,
};
use crate::minecraft::installer::LoaderVersionOption;
use crate::minecraft::manifest::VersionJson;
use serde::Deserialize;
use std::path::Path;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Deserialize)]
struct FabricLoaderEntry {
    loader: FabricLoaderMeta,
}

#[derive(Deserialize)]
struct FabricLoaderMeta {
    version: String,
    stable: bool,
}

pub async fn list_fabric_versions(
    client: &reqwest::Client,
    mc_version: &str,
    source: DownloadSource,
) -> Result<Vec<LoaderVersionOption>, LauncherError> {
    let official = format!("https://meta.fabricmc.net/v2/versions/loader/{mc_version}");
    for url in candidate_urls(&official, source) {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(entries) = resp.json::<Vec<FabricLoaderEntry>>().await {
                    return Ok(entries
                        .into_iter()
                        .map(|e| LoaderVersionOption {
                            version: e.loader.version,
                            stable: e.loader.stable,
                        })
                        .collect());
                }
            }
        }
    }
    Err(LauncherError::Install(format!(
        "获取 MC {mc_version} 的 Fabric 版本列表失败"
    )))
}

pub async fn install_fabric(
    client: &reqwest::Client,
    pool: &DownloadPool,
    mc_root: &Path,
    mc_version: &str,
    loader_version: &str,
    custom_version_id: &str,
    task_id: &str,
    source: DownloadSource,
    cancel: CancellationToken,
    on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
) -> Result<String, LauncherError> {
    // 1. Ensure vanilla base exists under mc_version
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

    // 2. Fetch Fabric profile JSON
    let official_profile = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_version}/profile/json"
    );
    let mut profile_val: Option<serde_json::Value> = None;
    for url in candidate_urls(&official_profile, source) {
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<serde_json::Value>().await {
                    profile_val = Some(parsed);
                    break;
                }
            }
        }
    }
    let mut profile_val = profile_val.ok_or_else(|| {
        LauncherError::Install(format!(
            "无法拉取 Fabric {loader_version} (MC {mc_version}) 配置"
        ))
    })?;

    if let Some(obj) = profile_val.as_object_mut() {
        obj.insert(
            "id".into(),
            serde_json::Value::String(custom_version_id.to_string()),
        );
        obj.insert(
            "inheritsFrom".into(),
            serde_json::Value::String(mc_version.to_string()),
        );
    }

    let ver_dir = mc_root.join("versions").join(custom_version_id);
    tokio::fs::create_dir_all(&ver_dir).await?;
    let json_path = ver_dir.join(format!("{custom_version_id}.json"));
    tokio::fs::write(&json_path, serde_json::to_vec_pretty(&profile_val)?).await?;

    // 3. Download Fabric libraries
    let parsed: VersionJson = serde_json::from_value(profile_val)?;
    let lib_items = collect_library_download_items(
        &parsed.libraries,
        mc_root,
        "https://maven.fabricmc.net/",
    )?;
    if !lib_items.is_empty() {
        let cb = Arc::clone(&on_progress);
        pool.download_batch(
            task_id,
            "下载 Fabric 运行库",
            lib_items,
            cancel,
            move |p| cb(p),
        )
        .await?;
    }

    Ok(custom_version_id.to_string())
}
