use crate::content::{
    ContentKind, RemoteContentHit, RemoteContentSource, RemoteContentVersion, RemoteSortBy,
};
use crate::error::LauncherError;
use serde::Deserialize;

pub const CURSEFORGE_API_BASE: &str = "https://api.curseforge.com/v1";

#[derive(Debug, Deserialize)]
struct CfSearchResp {
    data: Vec<CfModDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfModDto {
    id: u64,
    #[serde(default)]
    slug: String,
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    download_count: u64,
    logo: Option<CfLogoDto>,
    #[serde(default)]
    authors: Vec<CfNamedDto>,
    #[serde(default)]
    categories: Vec<CfNamedDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLogoDto {
    thumbnail_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CfNamedDto {
    name: String,
}

#[derive(Debug, Deserialize)]
struct CfFilesResp {
    data: Vec<CfFileDto>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFileDto {
    id: u64,
    mod_id: u64,
    #[serde(default)]
    display_name: String,
    file_name: String,
    #[serde(default)]
    file_length: u64,
    download_url: Option<String>,
    #[serde(default)]
    hashes: Vec<CfHashDto>,
    #[serde(default)]
    game_versions: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CfHashDto {
    value: String,
    algo: u32,
}

#[derive(Debug, Clone)]
pub struct ResolvedCfFile {
    pub file_id: u64,
    pub mod_id: u64,
    pub file_name: String,
    pub file_size: u64,
    pub download_url: Option<String>,
    pub sha1: Option<String>,
    pub manual_url: String,
}

fn cf_loader_type(loader: Option<&str>) -> Option<u32> {
    match loader.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("forge") => Some(1),
        Some("fabric") => Some(4),
        Some("quilt") => Some(5),
        Some("neoforge") => Some(6),
        _ => None,
    }
}

fn cf_web_page_url(mod_id: u64, file_id: u64) -> String {
    format!("https://www.curseforge.com/projects/{mod_id}/files/{file_id}")
}

#[allow(clippy::too_many_arguments)]
pub async fn search_curseforge(
    client: &reqwest::Client,
    api_key: &str,
    query: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
    sort_by: RemoteSortBy,
    offset: usize,
    limit: usize,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    search_curseforge_with_base(
        client,
        CURSEFORGE_API_BASE,
        api_key,
        query,
        kind,
        mc_version,
        loader,
        sort_by,
        offset,
        limit,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn search_curseforge_with_base(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    query: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
    sort_by: RemoteSortBy,
    offset: usize,
    limit: usize,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    let url = format!("{}/mods/search", base_url.trim_end_matches('/'));
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", "432".to_string()),
        ("classId", kind.curseforge_class_id().to_string()),
        ("searchFilter", query.trim().to_string()),
        ("index", offset.to_string()),
        ("pageSize", limit.clamp(1, 50).to_string()),
        ("sortField", sort_by.curseforge_sort_field().to_string()),
        ("sortOrder", "desc".to_string()),
    ];
    if !mc_version.trim().is_empty() {
        params.push(("gameVersion", mc_version.trim().to_string()));
    }
    if matches!(kind, ContentKind::Mod | ContentKind::Modpack) {
        if let Some(lt) = cf_loader_type(loader) {
            params.push(("modLoaderType", lt.to_string()));
        }
    }
    let resp = client
        .get(&url)
        .header("x-api-key", api_key)
        .query(&params)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "CurseForge 搜索失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let body: CfSearchResp = resp.json().await?;
    Ok(body
        .data
        .into_iter()
        .map(|m| RemoteContentHit {
            source: RemoteContentSource::Curseforge,
            project_id: m.id.to_string(),
            slug: m.slug,
            title: m.name,
            zh_title: None,
            description: m.summary,
            icon_url: m.logo.and_then(|l| l.thumbnail_url),
            author: m
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            downloads: m.download_count,
            categories: m.categories.into_iter().map(|c| c.name).collect(),
        })
        .collect())
}

pub async fn list_curseforge_files(
    client: &reqwest::Client,
    api_key: &str,
    mod_id: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<RemoteContentVersion>, LauncherError> {
    let url = format!(
        "{}/mods/{}/files",
        CURSEFORGE_API_BASE,
        mod_id.trim()
    );
    let mut params: Vec<(&str, String)> = vec![("pageSize", "20".to_string())];
    if !mc_version.trim().is_empty() {
        params.push(("gameVersion", mc_version.trim().to_string()));
    }
    if matches!(kind, ContentKind::Mod | ContentKind::Modpack) {
        if let Some(lt) = cf_loader_type(loader) {
            params.push(("modLoaderType", lt.to_string()));
        }
    }
    let resp = client
        .get(&url)
        .header("x-api-key", api_key)
        .query(&params)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "获取 CurseForge 文件列表失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let body: CfFilesResp = resp.json().await?;
    Ok(body
        .data
        .into_iter()
        .map(|f| {
            let sha1 = f.hashes.into_iter().find(|h| h.algo == 1).map(|h| h.value);
            let manual_url = if f.download_url.is_none() {
                Some(cf_web_page_url(f.mod_id, f.id))
            } else {
                None
            };
            let mut loaders = Vec::new();
            let mut game_versions = Vec::new();
            for gv in f.game_versions {
                let lower = gv.to_ascii_lowercase();
                if matches!(lower.as_str(), "fabric" | "forge" | "neoforge" | "quilt") {
                    loaders.push(lower);
                } else {
                    game_versions.push(gv);
                }
            }
            RemoteContentVersion {
                source: RemoteContentSource::Curseforge,
                project_id: f.mod_id.to_string(),
                version_id: f.id.to_string(),
                version_number: f.display_name.clone(),
                name: f.display_name,
                file_name: f.file_name,
                download_url: f.download_url,
                manual_url,
                sha512: None,
                sha1,
                file_size: Some(f.file_length),
                required_dep_project_ids: Vec::new(),
                game_versions,
                loaders,
            }
        })
        .collect())
}

pub async fn resolve_curseforge_files_batch(
    client: &reqwest::Client,
    api_key: &str,
    file_ids: &[u64],
) -> Result<Vec<ResolvedCfFile>, LauncherError> {
    resolve_curseforge_files_batch_with_base(client, CURSEFORGE_API_BASE, api_key, file_ids).await
}

pub async fn resolve_curseforge_files_batch_with_base(
    client: &reqwest::Client,
    base_url: &str,
    api_key: &str,
    file_ids: &[u64],
) -> Result<Vec<ResolvedCfFile>, LauncherError> {
    let mut out = Vec::new();
    if file_ids.is_empty() {
        return Ok(out);
    }
    let url = format!("{}/mods/files", base_url.trim_end_matches('/'));
    for chunk in file_ids.chunks(100) {
        let resp = client
            .post(&url)
            .header("x-api-key", api_key)
            .json(&serde_json::json!({ "fileIds": chunk }))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(LauncherError::Install(format!(
                "批量解析 CurseForge 文件失败: HTTP {}",
                resp.status().as_u16()
            )));
        }
        let body: CfFilesResp = resp.json().await?;
        for f in body.data {
            let sha1 = f.hashes.into_iter().find(|h| h.algo == 1).map(|h| h.value);
            out.push(ResolvedCfFile {
                file_id: f.id,
                mod_id: f.mod_id,
                file_name: f.file_name,
                file_size: f.file_length,
                download_url: f.download_url,
                sha1,
                manual_url: cf_web_page_url(f.mod_id, f.id),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::ContentKind;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn curseforge_search_and_batch_files_handle_null_download_url() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/mods/search"))
            .and(header("x-api-key", "cf-test-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{
                    "id": 238222,
                    "slug": "jei",
                    "name": "Just Enough Items (JEI)",
                    "summary": "View items and recipes",
                    "downloadCount": 300000000,
                    "logo": { "thumbnailUrl": "https://media.forgecdn.net/jei.png" },
                    "authors": [{ "name": "mezz" }],
                    "categories": [{ "name": "API and Library" }]
                }]
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/mods/files"))
            .and(header("x-api-key", "cf-test-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [
                    {
                        "id": 1001,
                        "modId": 238222,
                        "displayName": "jei-1.21.4.jar",
                        "fileName": "jei-1.21.4.jar",
                        "fileLength": 4567,
                        "downloadUrl": "https://edge.forgecdn.net/jei-1.21.4.jar",
                        "hashes": [{ "value": "abc123", "algo": 1 }]
                    },
                    {
                        "id": 1002,
                        "modId": 999999,
                        "displayName": "restricted.jar",
                        "fileName": "restricted.jar",
                        "fileLength": 2000,
                        "downloadUrl": null,
                        "hashes": []
                    }
                ]
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = search_curseforge_with_base(
            &client,
            &server.uri(),
            "cf-test-key",
            "jei",
            ContentKind::Mod,
            "1.21.4",
            Some("neoforge"),
            RemoteSortBy::Follows,
            0,
            20,
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].project_id, "238222");

        let resolved = resolve_curseforge_files_batch_with_base(
            &client,
            &server.uri(),
            "cf-test-key",
            &[1001, 1002],
        )
        .await
        .unwrap();
        assert_eq!(resolved.len(), 2);
        let ok_file = resolved.iter().find(|f| f.file_id == 1001).unwrap();
        assert_eq!(
            ok_file.download_url.as_deref(),
            Some("https://edge.forgecdn.net/jei-1.21.4.jar")
        );
        assert_eq!(ok_file.sha1.as_deref(), Some("abc123"));

        let restricted = resolved.iter().find(|f| f.file_id == 1002).unwrap();
        assert!(restricted.download_url.is_none());
        assert!(restricted.manual_url.contains("1002"));
    }

    #[tokio::test]
    async fn curseforge_search_maps_sort_by_to_sort_field() {
        use wiremock::matchers::query_param;

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/mods/search"))
            .and(header("x-api-key", "cf-key"))
            .and(query_param("sortField", "6"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{
                    "id": 777,
                    "slug": "top-mod",
                    "name": "Top Downloads Mod",
                    "summary": "Most downloaded",
                    "downloadCount": 999999,
                    "logo": null,
                    "authors": [{ "name": "author" }],
                    "categories": []
                }]
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = search_curseforge_with_base(
            &client,
            &server.uri(),
            "cf-key",
            "",
            ContentKind::Mod,
            "1.21.4",
            Some("forge"),
            RemoteSortBy::Downloads,
            0,
            20,
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].project_id, "777");
    }
}
