pub mod fabric;
pub mod forge;
pub mod vanilla;

use crate::config::models::DownloadSource;
use crate::download::{DownloadPool, DownloadProgress};
use crate::error::LauncherError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LoaderSelection {
    Vanilla,
    Fabric { loader_version: String },
    Forge { forge_version: String },
    #[serde(rename = "neoforge")]
    NeoForge { neoforge_version: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersionOption {
    pub version: String,
    pub stable: bool,
}

pub struct InstallContext {
    pub task_id: String,
    pub mc_root: PathBuf,
    pub mc_version: String,
    pub custom_version_id: String,
    pub loader: LoaderSelection,
    pub java_path: Option<PathBuf>,
    pub client: reqwest::Client,
    pub pool: DownloadPool,
    pub source: DownloadSource,
    pub cancel: CancellationToken,
    pub on_progress: Arc<dyn Fn(DownloadProgress) + Send + Sync>,
}

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub fn validate_version_id(id: &str) -> Result<(), LauncherError> {
    if id.is_empty() || id.trim() != id || id.len() > 128 {
        return Err(LauncherError::InvalidInput(
            "版本名称不能为空、包含首尾空格或超过 128 字符".into(),
        ));
    }
    if id.contains("..") || id.ends_with('.') {
        return Err(LauncherError::InvalidInput(
            "版本名称不能包含 '..' 或以 '.' 结尾".into(),
        ));
    }
    const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
    if id.chars().any(|c| FORBIDDEN.contains(&c) || c.is_control()) {
        return Err(LauncherError::InvalidInput(
            "版本名称包含 Windows 非法文件名字符（/ \\ : * ? \" < > |）".into(),
        ));
    }
    let upper = id.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or(&upper);
    if RESERVED_WINDOWS_NAMES.contains(&stem) {
        return Err(LauncherError::InvalidInput(format!(
            "版本名称 '{id}' 为 Windows 系统保留名称"
        )));
    }
    Ok(())
}

pub async fn install_version(ctx: InstallContext) -> Result<String, LauncherError> {
    validate_version_id(&ctx.custom_version_id)?;

    match ctx.loader {
        LoaderSelection::Vanilla => {
            vanilla::ensure_vanilla_installed(
                &ctx.client,
                &ctx.pool,
                &ctx.mc_root,
                &ctx.mc_version,
                &ctx.custom_version_id,
                &ctx.task_id,
                ctx.cancel,
                ctx.on_progress,
            )
            .await?;
            Ok(ctx.custom_version_id)
        }
        LoaderSelection::Fabric { loader_version } => {
            fabric::install_fabric(
                &ctx.client,
                &ctx.pool,
                &ctx.mc_root,
                &ctx.mc_version,
                &loader_version,
                &ctx.custom_version_id,
                &ctx.task_id,
                ctx.source,
                ctx.cancel,
                ctx.on_progress,
            )
            .await
        }
        LoaderSelection::Forge { forge_version } => {
            let java = ctx.java_path.ok_or_else(|| {
                LauncherError::Java("安装 Forge 需要可用的本机 Java，请先扫描或指定 Java 路径".into())
            })?;
            forge::install_forge_or_neoforge(
                &ctx.client,
                &ctx.pool,
                &ctx.mc_root,
                &ctx.mc_version,
                &forge_version,
                false,
                &ctx.custom_version_id,
                &java,
                &ctx.task_id,
                ctx.source,
                ctx.cancel,
                ctx.on_progress,
            )
            .await
        }
        LoaderSelection::NeoForge { neoforge_version } => {
            let java = ctx.java_path.ok_or_else(|| {
                LauncherError::Java(
                    "安装 NeoForge 需要可用的本机 Java，请先扫描或指定 Java 路径".into(),
                )
            })?;
            forge::install_forge_or_neoforge(
                &ctx.client,
                &ctx.pool,
                &ctx.mc_root,
                &ctx.mc_version,
                &neoforge_version,
                true,
                &ctx.custom_version_id,
                &java,
                &ctx.task_id,
                ctx.source,
                ctx.cancel,
                ctx.on_progress,
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_version_id_rejects_traversal_and_invalid_windows_chars() {
        for bad in ["", "   ", "../evil", "a/b", r"a\b", "1.21:bad", "CON", "aux", "foo."] {
            assert!(
                validate_version_id(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
        for good in ["1.21.4", "1.21.4-Fabric-0.16.10", "1.20.1-Forge 47.3.0"] {
            assert!(
                validate_version_id(good).is_ok(),
                "expected '{good}' to be accepted"
            );
        }
    }

    #[test]
    fn loader_selection_deserializes_frontend_camel_case_payloads() {
        let v: LoaderSelection = serde_json::from_str(r#"{"type":"vanilla"}"#).unwrap();
        assert_eq!(v, LoaderSelection::Vanilla);

        let f: LoaderSelection =
            serde_json::from_str(r#"{"type":"fabric","loaderVersion":"0.16.10"}"#).unwrap();
        assert_eq!(
            f,
            LoaderSelection::Fabric {
                loader_version: "0.16.10".into()
            }
        );

        let fg: LoaderSelection =
            serde_json::from_str(r#"{"type":"forge","forgeVersion":"47.3.0"}"#).unwrap();
        assert_eq!(
            fg,
            LoaderSelection::Forge {
                forge_version: "47.3.0".into()
            }
        );

        let nf: LoaderSelection =
            serde_json::from_str(r#"{"type":"neoforge","neoforgeVersion":"21.4.1"}"#).unwrap();
        assert_eq!(
            nf,
            LoaderSelection::NeoForge {
                neoforge_version: "21.4.1".into()
            }
        );
    }
}
