use crate::content::{
    ContentKind, ContentUpdateCandidate, LocalContentItem, RemoteContentHit, RemoteContentSource,
    RemoteContentVersion, RemoteSortBy,
};
use crate::error::LauncherError;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

pub const MODRINTH_API_BASE: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Deserialize)]
struct ModrinthSearchResponse {
    hits: Vec<ModrinthSearchHit>,
}

#[derive(Debug, Deserialize)]
struct ModrinthSearchHit {
    project_id: String,
    slug: String,
    title: String,
    #[serde(default)]
    description: String,
    icon_url: Option<String>,
    #[serde(default)]
    author: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    categories: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthVersionDto {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub files: Vec<ModrinthFileDto>,
    #[serde(default)]
    pub dependencies: Vec<ModrinthDepDto>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthFileDto {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub hashes: ModrinthHashesDto,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ModrinthHashesDto {
    pub sha1: Option<String>,
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModrinthDepDto {
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone)]
pub struct ModrinthInstallPlan {
    pub files_to_replace: Vec<String>,
    pub dependencies: Vec<RemoteContentVersion>,
}

fn normalize_modrinth_loader(loader: Option<&str>) -> Option<&'static str> {
    match loader.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("fabric") => Some("fabric"),
        Some("forge") => Some("forge"),
        Some("neoforge") => Some("neoforge"),
        Some("quilt") => Some("quilt"),
        _ => None,
    }
}

fn pick_primary_file(files: &[ModrinthFileDto]) -> Option<&ModrinthFileDto> {
    files
        .iter()
        .find(|f| f.primary)
        .or_else(|| files.first())
}

fn dto_to_remote_version(v: ModrinthVersionDto) -> Option<RemoteContentVersion> {
    let primary = pick_primary_file(&v.files)?.clone();
    let required_deps = v
        .dependencies
        .into_iter()
        .filter(|d| d.dependency_type.eq_ignore_ascii_case("required"))
        .filter_map(|d| d.project_id)
        .collect();
    Some(RemoteContentVersion {
        source: RemoteContentSource::Modrinth,
        project_id: v.project_id,
        version_id: v.id,
        version_number: v.version_number,
        name: v.name,
        file_name: primary.filename,
        download_url: Some(primary.url),
        manual_url: None,
        sha512: primary.hashes.sha512,
        sha1: primary.hashes.sha1,
        file_size: Some(primary.size),
        required_dep_project_ids: required_deps,
        game_versions: v.game_versions,
        loaders: v.loaders,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn search_modrinth(
    client: &reqwest::Client,
    query: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
    sort_by: RemoteSortBy,
    offset: usize,
    limit: usize,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    search_modrinth_with_base(
        client,
        MODRINTH_API_BASE,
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
pub async fn search_modrinth_with_base(
    client: &reqwest::Client,
    base_url: &str,
    query: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
    sort_by: RemoteSortBy,
    offset: usize,
    limit: usize,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    let mut facets: Vec<Vec<String>> = vec![vec![format!(
        "project_type:{}",
        kind.modrinth_project_type()
    )]];
    if !mc_version.trim().is_empty() {
        facets.push(vec![format!("versions:{}", mc_version.trim())]);
    }
    if matches!(kind, ContentKind::Mod | ContentKind::Modpack) {
        if let Some(l) = normalize_modrinth_loader(loader) {
            facets.push(vec![format!("categories:{l}")]);
        }
    }
    let facets_json = serde_json::to_string(&facets)?;
    let url = format!("{}/search", base_url.trim_end_matches('/'));
    let resp = client
        .get(&url)
        .query(&[
            ("query", query.trim().to_string()),
            ("facets", facets_json),
            ("index", sort_by.modrinth_index().to_string()),
            ("offset", offset.to_string()),
            ("limit", limit.clamp(1, 50).to_string()),
        ])
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "Modrinth 搜索失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let body: ModrinthSearchResponse = resp.json().await?;
    Ok(body
        .hits
        .into_iter()
        .map(|h| RemoteContentHit {
            source: RemoteContentSource::Modrinth,
            project_id: h.project_id,
            slug: h.slug,
            title: h.title,
            zh_title: None,
            description: h.description,
            icon_url: h.icon_url,
            author: h.author,
            downloads: h.downloads,
            categories: h.categories,
        })
        .collect())
}

#[derive(Debug, Deserialize)]
struct ModrinthProjectBatchDto {
    id: String,
    slug: String,
    #[serde(default)]
    project_type: String,
    title: String,
    #[serde(default)]
    description: String,
    icon_url: Option<String>,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
}

pub async fn fetch_modrinth_projects_by_slugs(
    client: &reqwest::Client,
    slugs: &[String],
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    fetch_modrinth_projects_by_slugs_with_base(
        client,
        MODRINTH_API_BASE,
        slugs,
        kind,
        mc_version,
        loader,
    )
    .await
}

pub async fn fetch_modrinth_projects_by_slugs_with_base(
    client: &reqwest::Client,
    base_url: &str,
    slugs: &[String],
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<RemoteContentHit>, LauncherError> {
    if slugs.is_empty() {
        return Ok(Vec::new());
    }
    let slice = &slugs[..slugs.len().min(15)];
    let ids_json = serde_json::to_string(slice)?;
    let url = format!("{}/projects", base_url.trim_end_matches('/'));
    let resp = client
        .get(&url)
        .query(&[("ids", ids_json)])
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "Modrinth 批量查询项目失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let dtos: Vec<ModrinthProjectBatchDto> = resp.json().await?;
    let expected_type = kind.modrinth_project_type();
    let expected_mc = mc_version.trim();
    let expected_loader = if matches!(kind, ContentKind::Mod | ContentKind::Modpack) {
        normalize_modrinth_loader(loader)
    } else {
        None
    };

    let order: HashMap<String, usize> = slice
        .iter()
        .enumerate()
        .map(|(i, s)| (s.to_ascii_lowercase(), i))
        .collect();

    let mut filtered: Vec<(usize, RemoteContentHit)> = dtos
        .into_iter()
        .filter(|p| {
            if !p.project_type.is_empty() && !p.project_type.eq_ignore_ascii_case(expected_type) {
                return false;
            }
            if !expected_mc.is_empty() && !p.game_versions.iter().any(|v| v == expected_mc) {
                return false;
            }
            if let Some(el) = expected_loader {
                if !p.loaders.iter().any(|l| l.eq_ignore_ascii_case(el)) {
                    return false;
                }
            }
            true
        })
        .map(|p| {
            let rank = order
                .get(&p.slug.to_ascii_lowercase())
                .copied()
                .unwrap_or(usize::MAX);
            (
                rank,
                RemoteContentHit {
                    source: RemoteContentSource::Modrinth,
                    project_id: p.id,
                    slug: p.slug,
                    title: p.title,
                    zh_title: None,
                    description: p.description,
                    icon_url: p.icon_url,
                    author: String::new(),
                    downloads: p.downloads,
                    categories: p.categories,
                },
            )
        })
        .collect();

    filtered.sort_by_key(|(rank, _)| *rank);
    Ok(filtered.into_iter().map(|(_, hit)| hit).collect())
}

pub async fn list_modrinth_versions(
    client: &reqwest::Client,
    project_id: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<RemoteContentVersion>, LauncherError> {
    list_modrinth_versions_with_base(
        client,
        MODRINTH_API_BASE,
        project_id,
        kind,
        mc_version,
        loader,
    )
    .await
}

pub async fn list_modrinth_versions_with_base(
    client: &reqwest::Client,
    base_url: &str,
    project_id: &str,
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<RemoteContentVersion>, LauncherError> {
    let url = format!(
        "{}/project/{}/version",
        base_url.trim_end_matches('/'),
        project_id
    );
    let mut params: Vec<(&str, String)> = Vec::new();
    if !mc_version.trim().is_empty() {
        params.push((
            "game_versions",
            serde_json::to_string(&[mc_version.trim()])?,
        ));
    }
    if matches!(kind, ContentKind::Mod | ContentKind::Modpack) {
        if let Some(l) = normalize_modrinth_loader(loader) {
            params.push(("loaders", serde_json::to_string(&[l])?));
        }
    }
    let resp = client.get(&url).query(&params).send().await?;
    if !resp.status().is_success() {
        return Err(LauncherError::Install(format!(
            "获取 Modrinth 版本列表失败: HTTP {}",
            resp.status().as_u16()
        )));
    }
    let dtos: Vec<ModrinthVersionDto> = resp.json().await?;
    Ok(dtos.into_iter().filter_map(dto_to_remote_version).collect())
}

pub async fn lookup_modrinth_by_hashes(
    client: &reqwest::Client,
    sha512_hashes: &[String],
) -> Result<HashMap<String, ModrinthVersionDto>, LauncherError> {
    lookup_modrinth_by_hashes_with_base(client, MODRINTH_API_BASE, sha512_hashes).await
}

pub async fn lookup_modrinth_by_hashes_with_base(
    client: &reqwest::Client,
    base_url: &str,
    sha512_hashes: &[String],
) -> Result<HashMap<String, ModrinthVersionDto>, LauncherError> {
    let mut merged = HashMap::new();
    if sha512_hashes.is_empty() {
        return Ok(merged);
    }
    let url = format!("{}/version_files", base_url.trim_end_matches('/'));
    for chunk in sha512_hashes.chunks(100) {
        let resp = client
            .post(&url)
            .json(&serde_json::json!({
                "hashes": chunk,
                "algorithm": "sha512"
            }))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(LauncherError::Install(format!(
                "Modrinth 哈希查询失败: HTTP {}",
                resp.status().as_u16()
            )));
        }
        let part: HashMap<String, ModrinthVersionDto> = resp.json().await?;
        merged.extend(part);
    }
    Ok(merged)
}

pub async fn check_modrinth_updates(
    client: &reqwest::Client,
    local_items: &[LocalContentItem],
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<ContentUpdateCandidate>, LauncherError> {
    check_modrinth_updates_with_base(
        client,
        MODRINTH_API_BASE,
        local_items,
        kind,
        mc_version,
        loader,
    )
    .await
}

pub async fn check_modrinth_updates_with_base(
    client: &reqwest::Client,
    base_url: &str,
    local_items: &[LocalContentItem],
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<Vec<ContentUpdateCandidate>, LauncherError> {
    if local_items.is_empty() {
        return Ok(Vec::new());
    }
    let hashes: Vec<String> = local_items.iter().map(|i| i.sha512.clone()).collect();
    let by_hash: HashMap<&str, &LocalContentItem> = local_items
        .iter()
        .map(|i| (i.sha512.as_str(), i))
        .collect();

    let loaders: Vec<&str> = if kind == ContentKind::Mod {
        normalize_modrinth_loader(loader).into_iter().collect()
    } else {
        Vec::new()
    };
    let game_versions: Vec<&str> = if mc_version.trim().is_empty() {
        Vec::new()
    } else {
        vec![mc_version.trim()]
    };

    let url = format!("{}/version_files/update", base_url.trim_end_matches('/'));
    let mut updates = Vec::new();
    for chunk in hashes.chunks(100) {
        let resp = client
            .post(&url)
            .json(&serde_json::json!({
                "hashes": chunk,
                "algorithm": "sha512",
                "loaders": loaders,
                "game_versions": game_versions
            }))
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(LauncherError::Install(format!(
                "Modrinth 更新检查失败: HTTP {}",
                resp.status().as_u16()
            )));
        }
        let map: HashMap<String, ModrinthVersionDto> = resp.json().await?;
        for (old_hash, latest_dto) in map {
            let Some(local) = by_hash.get(old_hash.as_str()) else {
                continue;
            };
            let Some(primary) = pick_primary_file(&latest_dto.files) else {
                continue;
            };
            let new_sha512 = primary.hashes.sha512.as_deref().unwrap_or("");
            if !new_sha512.is_empty() && new_sha512.eq_ignore_ascii_case(&local.sha512) {
                continue;
            }
            updates.push(ContentUpdateCandidate {
                local_file_name: local.file_name.clone(),
                project_id: latest_dto.project_id,
                latest_version_id: latest_dto.id,
                latest_version_number: latest_dto.version_number,
                latest_file_name: primary.filename.clone(),
                download_url: primary.url.clone(),
                sha512: primary.hashes.sha512.clone(),
                sha1: primary.hashes.sha1.clone(),
                file_size: Some(primary.size),
            });
        }
    }
    Ok(updates)
}

pub async fn resolve_modrinth_install_targets(
    client: &reqwest::Client,
    target: &RemoteContentVersion,
    local_items: &[LocalContentItem],
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<ModrinthInstallPlan, LauncherError> {
    resolve_modrinth_install_targets_with_base(
        client,
        MODRINTH_API_BASE,
        target,
        local_items,
        kind,
        mc_version,
        loader,
    )
    .await
}

#[derive(Debug, Deserialize)]
struct ModrinthProjectSummary {
    #[serde(default)]
    slug: String,
}

fn normalize_mod_id(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('_', "-")
}

pub async fn resolve_modrinth_install_targets_with_base(
    client: &reqwest::Client,
    base_url: &str,
    target: &RemoteContentVersion,
    local_items: &[LocalContentItem],
    kind: ContentKind,
    mc_version: &str,
    loader: Option<&str>,
) -> Result<ModrinthInstallPlan, LauncherError> {
    let local_hashes: Vec<String> = local_items.iter().map(|i| i.sha512.clone()).collect();
    let hash_to_dto = lookup_modrinth_by_hashes_with_base(client, base_url, &local_hashes)
        .await
        .unwrap_or_default();

    let mut installed_project_ids: HashSet<String> = HashSet::new();
    let mut local_mod_ids: HashSet<String> = HashSet::new();
    let mut files_to_replace: Vec<String> = Vec::new();

    for local in local_items {
        if let Some(mid) = &local.mod_id {
            let norm = normalize_mod_id(mid);
            if !norm.is_empty() {
                local_mod_ids.insert(norm);
            }
        }
        if let Some(dto) = hash_to_dto.get(&local.sha512) {
            installed_project_ids.insert(dto.project_id.clone());
            if dto.project_id == target.project_id && local.file_name != target.file_name {
                files_to_replace.push(local.file_name.clone());
            }
        }
    }

    let mut dependencies: Vec<RemoteContentVersion> = Vec::new();
    if kind == ContentKind::Mod {
        let mut seen_deps: HashSet<String> = HashSet::new();
        seen_deps.insert(target.project_id.clone());
        for dep_pid in &target.required_dep_project_ids {
            if !seen_deps.insert(dep_pid.clone()) {
                continue;
            }
            if installed_project_ids.contains(dep_pid)
                || local_mod_ids.contains(&normalize_mod_id(dep_pid))
            {
                continue;
            }
            // Fallback: check project slug against locally parsed mod_id when hash lookup missed
            if !local_mod_ids.is_empty() {
                let proj_url = format!("{}/project/{}", base_url.trim_end_matches('/'), dep_pid);
                if let Ok(resp) = client.get(&proj_url).send().await {
                    if resp.status().is_success() {
                        if let Ok(proj) = resp.json::<ModrinthProjectSummary>().await {
                            if !proj.slug.is_empty()
                                && local_mod_ids.contains(&normalize_mod_id(&proj.slug))
                            {
                                continue;
                            }
                        }
                    }
                }
            }
            if let Ok(dep_versions) = list_modrinth_versions_with_base(
                client,
                base_url,
                dep_pid,
                ContentKind::Mod,
                mc_version,
                loader,
            )
            .await
            {
                if let Some(first) = dep_versions.into_iter().next() {
                    let already_by_name = local_items.iter().any(|l| {
                        l.file_name == first.file_name
                            || l.file_name == format!("{}.disabled", first.file_name)
                    });
                    if !already_by_name {
                        dependencies.push(first);
                    }
                }
            }
        }
    }

    Ok(ModrinthInstallPlan {
        files_to_replace,
        dependencies,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{ContentKind, LocalContentItem};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test]
    async fn modrinth_search_versions_update_check_and_anti_duplicate_install() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "hits": [{
                    "project_id": "AANobbMI",
                    "slug": "sodium",
                    "title": "Sodium",
                    "description": "Modern rendering engine",
                    "icon_url": "https://cdn.modrinth.com/icon.png",
                    "author": "jellysquid3",
                    "downloads": 50000000,
                    "categories": ["optimization", "fabric"]
                }],
                "total_hits": 1
            })))
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/version_files/update"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "old_sha512_hash": {
                    "id": "ver-new",
                    "project_id": "AANobbMI",
                    "version_number": "0.6.6",
                    "name": "Sodium 0.6.6",
                    "files": [{
                        "url": "https://cdn.modrinth.com/sodium-0.6.6.jar",
                        "filename": "sodium-0.6.6.jar",
                        "primary": true,
                        "size": 1234,
                        "hashes": { "sha512": "new_sha512_hash", "sha1": "new_sha1" }
                    }],
                    "dependencies": []
                }
            })))
            .mount(&server)
            .await;

        // Lookup installed local hashes: old sodium + existing fabric-api
        Mock::given(method("POST"))
            .and(path("/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "old_sha512_hash": {
                    "id": "ver-old",
                    "project_id": "AANobbMI",
                    "version_number": "0.6.5",
                    "name": "Sodium 0.6.5",
                    "files": [],
                    "dependencies": []
                },
                "fapi_sha512": {
                    "id": "fapi-old",
                    "project_id": "P7dR8mSH",
                    "version_number": "0.100.0",
                    "name": "Fabric API",
                    "files": [],
                    "dependencies": []
                }
            })))
            .mount(&server)
            .await;

        // Missing required dependency lookup
        Mock::given(method("GET"))
            .and(path("/project/DEP_MISSING/version"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "dep-ver-1",
                "project_id": "DEP_MISSING",
                "version_number": "1.2.0",
                "name": "Cloth Config 1.2.0",
                "files": [{
                    "url": "https://cdn.modrinth.com/cloth-1.2.0.jar",
                    "filename": "cloth-1.2.0.jar",
                    "primary": true,
                    "size": 500,
                    "hashes": { "sha512": "cloth_sha512", "sha1": "cloth_sha1" }
                }],
                "dependencies": []
            }])))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = search_modrinth_with_base(
            &client,
            &server.uri(),
            "sodium",
            ContentKind::Mod,
            "1.21.4",
            Some("fabric"),
            RemoteSortBy::Relevance,
            0,
            20,
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].project_id, "AANobbMI");

        let local_items = vec![
            LocalContentItem {
                file_name: "sodium-0.6.5.jar".into(),
                display_name: "Sodium".into(),
                zh_title: None,
                version: Some("0.6.5".into()),
                mod_id: Some("sodium".into()),
                description: None,
                enabled: true,
                size_bytes: 1000,
                sha1: "old_sha1".into(),
                sha512: "old_sha512_hash".into(),
                modified_at: 0,
            },
            LocalContentItem {
                file_name: "fabric-api-0.100.jar".into(),
                display_name: "Fabric API".into(),
                zh_title: None,
                version: Some("0.100.0".into()),
                mod_id: Some("fabric-api".into()),
                description: None,
                enabled: true,
                size_bytes: 2000,
                sha1: "fapi_sha1".into(),
                sha512: "fapi_sha512".into(),
                modified_at: 0,
            },
        ];

        let updates = check_modrinth_updates_with_base(
            &client,
            &server.uri(),
            &local_items,
            ContentKind::Mod,
            "1.21.4",
            Some("fabric"),
        )
        .await
        .unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].local_file_name, "sodium-0.6.5.jar");
        assert_eq!(updates[0].latest_version_number, "0.6.6");

        let target_ver = RemoteContentVersion {
            source: RemoteContentSource::Modrinth,
            project_id: "AANobbMI".into(),
            version_id: "ver-new".into(),
            version_number: "0.6.6".into(),
            name: "Sodium 0.6.6".into(),
            file_name: "sodium-0.6.6.jar".into(),
            download_url: Some("https://cdn.modrinth.com/sodium-0.6.6.jar".into()),
            manual_url: None,
            sha512: Some("new_sha512_hash".into()),
            sha1: Some("new_sha1".into()),
            file_size: Some(1234),
            required_dep_project_ids: vec!["P7dR8mSH".into(), "DEP_MISSING".into()],
            game_versions: vec!["1.21.4".into()],
            loaders: vec!["fabric".into()],
        };

        let plan = resolve_modrinth_install_targets_with_base(
            &client,
            &server.uri(),
            &target_ver,
            &local_items,
            ContentKind::Mod,
            "1.21.4",
            Some("fabric"),
        )
        .await
        .unwrap();

        // Older sodium JAR must be marked for replacement; existing fabric-api dep must be skipped; missing dep must be queued
        assert_eq!(plan.files_to_replace, vec!["sodium-0.6.5.jar".to_string()]);
        assert_eq!(plan.dependencies.len(), 1);
        assert_eq!(plan.dependencies[0].project_id, "DEP_MISSING");
        assert_eq!(plan.dependencies[0].file_name, "cloth-1.2.0.jar");
    }

    #[tokio::test]
    async fn skips_required_dependency_matching_local_mod_id_when_hash_unmatched() {
        let server = MockServer::start().await;

        // /version_files returns empty (e.g. local JAR came from CurseForge or custom build)
        Mock::given(method("POST"))
            .and(path("/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/project/P7dR8mSH"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "id": "P7dR8mSH",
                "slug": "fabric-api",
                "title": "Fabric API"
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/project/P7dR8mSH/version"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "fapi-new",
                "project_id": "P7dR8mSH",
                "version_number": "0.110.0",
                "name": "Fabric API 0.110.0",
                "files": [{
                    "url": "https://cdn.modrinth.com/fabric-api-0.110.0.jar",
                    "filename": "fabric-api-0.110.0.jar",
                    "primary": true,
                    "size": 999,
                    "hashes": { "sha512": "fapi_new_512", "sha1": "fapi_new_1" }
                }],
                "dependencies": []
            }])))
            .mount(&server)
            .await;

        let local_items = vec![LocalContentItem {
            file_name: "fabric-api-custom-0.105.0.jar".into(),
            display_name: "Fabric API".into(),
            zh_title: None,
            version: Some("0.105.0".into()),
            mod_id: Some("fabric-api".into()),
            description: None,
            enabled: true,
            size_bytes: 2000,
            sha1: "unmatched_sha1".into(),
            sha512: "unmatched_sha512".into(),
            modified_at: 0,
        }];

        let target = RemoteContentVersion {
            source: RemoteContentSource::Modrinth,
            project_id: "SOME_MOD".into(),
            version_id: "v1".into(),
            version_number: "1.0.0".into(),
            name: "Some Mod".into(),
            file_name: "some-mod-1.0.0.jar".into(),
            download_url: Some("https://cdn.modrinth.com/some-mod.jar".into()),
            manual_url: None,
            sha512: Some("s512".into()),
            sha1: Some("s1".into()),
            file_size: Some(100),
            required_dep_project_ids: vec!["P7dR8mSH".into()],
            game_versions: vec!["1.21.4".into()],
            loaders: vec!["fabric".into()],
        };

        let client = reqwest::Client::new();
        let plan = resolve_modrinth_install_targets_with_base(
            &client,
            &server.uri(),
            &target,
            &local_items,
            ContentKind::Mod,
            "1.21.4",
            Some("fabric"),
        )
        .await
        .unwrap();

        assert!(
            plan.dependencies.is_empty(),
            "existing local fabric-api mod_id must satisfy dependency without downloading duplicate"
        );
    }

    #[tokio::test]
    async fn modrinth_search_forwards_sort_index_query_param() {
        use wiremock::matchers::query_param;

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/search"))
            .and(query_param("index", "newest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "hits": [{
                    "project_id": "NEW_1",
                    "slug": "brand-new",
                    "title": "Brand New Mod",
                    "description": "Fresh release",
                    "icon_url": null,
                    "author": "dev",
                    "downloads": 42,
                    "categories": []
                }],
                "total_hits": 1
            })))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = search_modrinth_with_base(
            &client,
            &server.uri(),
            "",
            ContentKind::Mod,
            "1.21.4",
            Some("fabric"),
            RemoteSortBy::Newest,
            0,
            20,
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].project_id, "NEW_1");
    }

    #[tokio::test]
    async fn fetch_modrinth_projects_by_slugs_filters_and_preserves_order() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/projects"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                {
                    "id": "ID_B",
                    "slug": "sodium-extra",
                    "project_type": "mod",
                    "title": "Sodium Extra",
                    "description": "Extra options",
                    "icon_url": null,
                    "downloads": 500,
                    "categories": ["optimization"],
                    "game_versions": ["1.21.4"],
                    "loaders": ["fabric"]
                },
                {
                    "id": "ID_A",
                    "slug": "sodium",
                    "project_type": "mod",
                    "title": "Sodium",
                    "description": "Fast renderer",
                    "icon_url": null,
                    "downloads": 5000,
                    "categories": ["optimization"],
                    "game_versions": ["1.21.4"],
                    "loaders": ["fabric"]
                },
                {
                    "id": "ID_WRONG_LOADER",
                    "slug": "rubidium",
                    "project_type": "mod",
                    "title": "Rubidium",
                    "description": "Forge port",
                    "icon_url": null,
                    "downloads": 1000,
                    "categories": [],
                    "game_versions": ["1.21.4"],
                    "loaders": ["forge"]
                }
            ])))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = fetch_modrinth_projects_by_slugs_with_base(
            &client,
            &server.uri(),
            &["sodium".into(), "sodium-extra".into(), "rubidium".into()],
            ContentKind::Mod,
            "1.21.4",
            Some("fabric"),
        )
        .await
        .unwrap();

        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].slug, "sodium");
        assert_eq!(hits[1].slug, "sodium-extra");
    }

    #[tokio::test]
    async fn modrinth_modpack_search_and_versions_include_facets_and_metadata() {
        let server = MockServer::start().await;

        Mock::given(method("GET"))
            .and(path("/search"))
            .and(wiremock::matchers::query_param(
                "facets",
                r#"[["project_type:modpack"],["versions:1.20.1"],["categories:fabric"]]"#,
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "hits": [{
                    "project_id": "MP_ID",
                    "slug": "fabulously-optimized",
                    "title": "Fabulously Optimized",
                    "description": "OptiFine alternative pack",
                    "icon_url": null,
                    "author": "robotkoer",
                    "downloads": 9000000,
                    "categories": ["optimization"]
                }]
            })))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/project/MP_ID/version"))
            .and(wiremock::matchers::query_param("loaders", r#"["fabric"]"#))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "id": "MP_VER_1",
                "project_id": "MP_ID",
                "version_number": "5.4.0",
                "name": "FO 5.4.0",
                "game_versions": ["1.20.1"],
                "loaders": ["fabric"],
                "files": [{
                    "url": "https://cdn.modrinth.com/FO-5.4.0.mrpack",
                    "filename": "FO-5.4.0.mrpack",
                    "primary": true,
                    "size": 42000,
                    "hashes": { "sha512": "abc", "sha1": "def" }
                }],
                "dependencies": []
            }])))
            .mount(&server)
            .await;

        let client = reqwest::Client::new();
        let hits = search_modrinth_with_base(
            &client,
            &server.uri(),
            "fabulously",
            ContentKind::Modpack,
            "1.20.1",
            Some("fabric"),
            RemoteSortBy::Downloads,
            0,
            20,
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].project_id, "MP_ID");

        let versions = list_modrinth_versions_with_base(
            &client,
            &server.uri(),
            "MP_ID",
            ContentKind::Modpack,
            "1.20.1",
            Some("fabric"),
        )
        .await
        .unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].game_versions, vec!["1.20.1".to_string()]);
        assert_eq!(versions[0].loaders, vec!["fabric".to_string()]);
    }
}
