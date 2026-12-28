use crate::error::LauncherError;
use serde::{Deserialize, Serialize};

pub const GITHUB_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/Rainbow2418/ArcMC/releases/latest";
pub const GITHUB_RELEASES_PAGE: &str = "https://github.com/Rainbow2418/ArcMC/releases";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub asset_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseDto {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAssetDto>,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubAssetDto {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn normalize_version(raw: &str) -> String {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .trim()
        .to_string()
}

fn parse_semver_parts(raw: &str) -> Option<((u64, u64, u64), bool)> {
    let norm = normalize_version(raw);
    if norm.is_empty() {
        return None;
    }
    let (core, has_pre) = match norm.split_once('-') {
        Some((c, p)) => (c, !p.trim().is_empty()),
        None => (norm.as_str(), false),
    };
    let mut nums = core.split('.');
    let major: u64 = nums.next()?.parse().ok()?;
    let minor: u64 = nums.next().unwrap_or("0").parse().ok()?;
    let patch: u64 = nums.next().unwrap_or("0").parse().ok()?;
    Some(((major, minor, patch), has_pre))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let Some((cur_tuple, cur_pre)) = parse_semver_parts(current) else {
        return false;
    };
    let Some((lat_tuple, lat_pre)) = parse_semver_parts(latest) else {
        return false;
    };
    if lat_tuple != cur_tuple {
        return lat_tuple > cur_tuple;
    }
    // Same numeric version: stable (no prerelease) is newer than prerelease
    cur_pre && !lat_pre
}

pub fn is_allowed_update_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://github.com/Rainbow2418/ArcMC/")
        || trimmed.starts_with("https://objects.githubusercontent.com/")
        || trimmed.starts_with("https://release-assets.githubusercontent.com/")
}

pub fn build_update_download_candidates(
    direct_url: &str,
    use_mirror: bool,
    mirror_prefix: &str,
) -> Result<Vec<String>, LauncherError> {
    let direct = direct_url.trim();
    if !is_allowed_update_url(direct) {
        return Err(LauncherError::InvalidInput(
            "更新包下载地址不受信任，仅允许从 ArcMC 官方 GitHub Release 下载".into(),
        ));
    }
    let mut candidates = Vec::new();
    if use_mirror {
        let prefix = mirror_prefix.trim();
        if prefix.starts_with("https://") {
            let normalized = if prefix.ends_with('/') {
                prefix.to_string()
            } else {
                format!("{prefix}/")
            };
            candidates.push(format!("{normalized}{direct}"));
        }
    }
    candidates.push(direct.to_string());
    Ok(candidates)
}

fn pick_windows_installer_asset(assets: &[GitHubAssetDto]) -> Option<&GitHubAssetDto> {
    assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && l.contains("setup")
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
        })
}

pub async fn check_github_update(
    client: &reqwest::Client,
    current_version: &str,
) -> Result<AppUpdateInfo, LauncherError> {
    check_github_update_with_url(client, GITHUB_LATEST_RELEASE_API, current_version).await
}

pub async fn check_github_update_with_url(
    client: &reqwest::Client,
    api_url: &str,
    current_version: &str,
) -> Result<AppUpdateInfo, LauncherError> {
    let norm_cur = normalize_version(current_version);
    let resp = client
        .get(api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;

    if resp.status().as_u16() == 404 {
        return Ok(AppUpdateInfo {
            current_version: norm_cur.clone(),
            latest_version: norm_cur,
            has_update: false,
            release_name: String::new(),
            release_notes: "当前仓库尚未发布正式 Release 版本。".to_string(),
            published_at: None,
            release_url: GITHUB_RELEASES_PAGE.to_string(),
            asset_name: None,
            download_url: None,
            asset_size: None,
        });
    }

    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "检查更新失败: HTTP {}",
            resp.status().as_u16()
        )));
    }

    let dto: GitHubReleaseDto = resp.json().await?;
    let latest_ver = normalize_version(&dto.tag_name);
    let has_update = is_newer_version(&norm_cur, &latest_ver);
    let asset = pick_windows_installer_asset(&dto.assets);

    Ok(AppUpdateInfo {
        current_version: norm_cur,
        latest_version: latest_ver,
        has_update,
        release_name: dto.name,
        release_notes: dto.body,
        published_at: dto.published_at,
        release_url: if dto.html_url.trim().is_empty() {
            GITHUB_RELEASES_PAGE.to_string()
        } else {
            dto.html_url
        },
        asset_name: asset.map(|a| a.name.clone()),
        download_url: asset.map(|a| a.browser_download_url.clone()),
        asset_size: asset.map(|a| a.size),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn is_newer_version_compares_semver_and_prereleases() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.2.0", "0.2.0-rc.1"));
    }

    #[test]
    fn is_allowed_update_url_enforces_github_arcmc_origin() {
        assert!(is_allowed_update_url(
            "https://github.com/Rainbow2418/ArcMC/releases/download/v0.2.0/ArcMC-setup.exe"
        ));
        assert!(is_allowed_update_url(
            "https://objects.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(is_allowed_update_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(!is_allowed_update_url("http://github.com/Rainbow2418/ArcMC/releases/a.exe"));
        assert!(!is_allowed_update_url("https://evil.example.com/ArcMC-setup.exe"));
    }

    #[test]
    fn build_update_download_candidates_prepends_https_mirror_with_direct_fallback() {
        let direct = "https://github.com/Rainbow2418/ArcMC/releases/download/v0.2.2/ArcMC_0.2.2_x64-setup.exe";
        let with_mirror =
            build_update_download_candidates(direct, true, "https://gh-proxy.com").unwrap();
        assert_eq!(
            with_mirror,
            vec![
                format!("https://gh-proxy.com/{direct}"),
                direct.to_string()
            ]
        );

        let no_mirror =
            build_update_download_candidates(direct, false, "https://gh-proxy.com/").unwrap();
        assert_eq!(no_mirror, vec![direct.to_string()]);

        // Invalid mirror protocol is ignored safely, keeping direct URL
        let bad_mirror =
            build_update_download_candidates(direct, true, "http://insecure.local/").unwrap();
        assert_eq!(bad_mirror, vec![direct.to_string()]);

        assert!(build_update_download_candidates(
            "https://evil.example.com/a.exe",
            true,
            "https://gh-proxy.com/"
        )
        .is_err());
    }

    #[test]
    fn pick_windows_installer_prefers_setup_exe_then_msi() {
        let assets = vec![
            GitHubAssetDto {
                name: "ArcMC_0.2.0_x64_en-US.msi".into(),
                browser_download_url: "https://github.com/Rainbow2418/ArcMC/releases/a.msi".into(),
                size: 100,
            },
            GitHubAssetDto {
                name: "ArcMC_0.2.0_x64-setup.exe".into(),
                browser_download_url: "https://github.com/Rainbow2418/ArcMC/releases/setup.exe"
                    .into(),
                size: 200,
            },
        ];
        assert_eq!(
            pick_windows_installer_asset(&assets).map(|a| a.name.as_str()),
            Some("ArcMC_0.2.0_x64-setup.exe")
        );

        let msi_only = vec![assets[0].clone()];
        assert_eq!(
            pick_windows_installer_asset(&msi_only).map(|a| a.name.as_str()),
            Some("ArcMC_0.2.0_x64_en-US.msi")
        );
    }

    #[tokio::test]
    async fn check_github_update_parses_release_and_handles_404() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/latest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "tag_name": "v0.2.0",
                "name": "ArcMC v0.2.0",
                "body": "- 新增在线整合包市场\n- 新增 3D 皮肤预览",
                "html_url": "https://github.com/Rainbow2418/ArcMC/releases/tag/v0.2.0",
                "published_at": "2026-12-28T00:00:00Z",
                "assets": [{
                    "name": "ArcMC_0.2.0_x64-setup.exe",
                    "browser_download_url": "https://github.com/Rainbow2418/ArcMC/releases/download/v0.2.0/ArcMC_0.2.0_x64-setup.exe",
                    "size": 12345678
                }]
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/empty"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let info = check_github_update_with_url(&client, &format!("{}/latest", server.uri()), "0.1.0")
            .await
            .unwrap();
        assert!(info.has_update);
        assert_eq!(info.latest_version, "0.2.0");
        assert_eq!(info.asset_name.as_deref(), Some("ArcMC_0.2.0_x64-setup.exe"));

        let empty = check_github_update_with_url(&client, &format!("{}/empty", server.uri()), "0.1.0")
            .await
            .unwrap();
        assert!(!empty.has_update);
        assert_eq!(empty.latest_version, "0.1.0");
    }
}
