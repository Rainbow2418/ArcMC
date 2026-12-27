use crate::content::local::hash_file_sha1_sha512;
use crate::content::modrinth::{lookup_modrinth_by_hashes_with_base, MODRINTH_API_BASE};
use crate::download::pool::{BatchDownloadItem, FailedDownloadItem};
use crate::error::LauncherError;
use crate::minecraft::installer::LoaderSelection;
use crate::minecraft::manifest::{read_version_json, resolve_version, ArgEntry, ArgValue};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ModpackFormat {
    Mrpack,
    CurseforgeZip,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModpackPreview {
    pub format: ModpackFormat,
    pub name: String,
    pub suggested_version_id: String,
    pub version: String,
    pub summary: String,
    pub mc_version: String,
    pub loader: LoaderSelection,
    pub file_count: usize,
    pub requires_curseforge_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManualModpackFile {
    pub project_id: u64,
    pub file_id: u64,
    pub file_name: Option<String>,
    pub url: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModpackImportResult {
    pub version_id: String,
    pub installed_files: usize,
    pub failed_files: Vec<FailedDownloadItem>,
    pub manual_files: Vec<ManualModpackFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModpackExportResult {
    pub output_path: String,
    pub indexed_count: usize,
    pub override_count: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackIndex {
    pub format_version: u32,
    pub game: String,
    pub version_id: String,
    pub name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub files: Vec<MrpackFileEntry>,
    #[serde(default)]
    pub dependencies: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MrpackFileEntry {
    pub path: String,
    #[serde(default)]
    pub hashes: HashMap<String, String>,
    #[serde(default)]
    pub env: Option<MrpackEnv>,
    #[serde(default)]
    pub downloads: Vec<String>,
    #[serde(default)]
    pub file_size: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MrpackEnv {
    pub client: Option<String>,
    pub server: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseforgeManifest {
    pub manifest_type: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default = "default_overrides_dir")]
    pub overrides: String,
    pub minecraft: CurseforgeMcBlock,
    #[serde(default)]
    pub files: Vec<CurseforgeFileRef>,
}

fn default_overrides_dir() -> String {
    "overrides".to_string()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseforgeMcBlock {
    pub version: String,
    #[serde(default)]
    pub mod_loaders: Vec<CurseforgeLoaderRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CurseforgeLoaderRef {
    pub id: String,
    #[serde(default)]
    pub primary: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseforgeFileRef {
    #[serde(rename = "projectID")]
    pub project_id: u64,
    #[serde(rename = "fileID")]
    pub file_id: u64,
    #[serde(default = "default_true")]
    pub required: bool,
}

fn default_true() -> bool {
    true
}

pub fn sanitize_suggested_version_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "Modpack".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

pub fn safe_join_under(base: &Path, rel: &str) -> Result<PathBuf, LauncherError> {
    let normalized = rel.replace('\\', "/");
    if normalized.trim().is_empty()
        || normalized.starts_with('/')
        || normalized.contains(':')
        || normalized.contains('\0')
    {
        return Err(LauncherError::InvalidInput(format!(
            "检测到非法整合包文件路径: {rel}"
        )));
    }
    let mut out = base.to_path_buf();
    let mut depth = 0usize;
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(part) => {
                out.push(part);
                depth += 1;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(LauncherError::InvalidInput(format!(
                    "拒绝路径穿越整合包条目: {rel}"
                )));
            }
        }
    }
    if depth == 0 {
        return Err(LauncherError::InvalidInput(format!(
            "空的整合包文件路径: {rel}"
        )));
    }
    Ok(out)
}

fn read_zip_text(archive_path: &Path, entry_name: &str) -> Option<String> {
    let file = std::fs::File::open(archive_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut entry = archive.by_name(entry_name).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    Some(text)
}

pub fn parse_mrpack_index(archive_path: &Path) -> Result<MrpackIndex, LauncherError> {
    let raw = read_zip_text(archive_path, "modrinth.index.json")
        .ok_or_else(|| LauncherError::InvalidInput("压缩包中缺少 modrinth.index.json".into()))?;
    serde_json::from_str(&raw).map_err(|e| {
        LauncherError::InvalidInput(format!("modrinth.index.json 格式无效: {e}"))
    })
}

pub fn parse_curseforge_manifest(archive_path: &Path) -> Result<CurseforgeManifest, LauncherError> {
    let raw = read_zip_text(archive_path, "manifest.json")
        .ok_or_else(|| LauncherError::InvalidInput("压缩包中缺少 manifest.json".into()))?;
    let manifest: CurseforgeManifest = serde_json::from_str(&raw)
        .map_err(|e| LauncherError::InvalidInput(format!("manifest.json 格式无效: {e}")))?;
    if manifest.manifest_type.as_deref() != Some("minecraftModpack") {
        return Err(LauncherError::InvalidInput(
            "该 ZIP 的 manifest.json 不是 Minecraft 整合包清单".into(),
        ));
    }
    Ok(manifest)
}

fn loader_from_mrpack_deps(deps: &HashMap<String, String>) -> Result<(String, LoaderSelection), LauncherError> {
    let mc = deps
        .get("minecraft")
        .cloned()
        .ok_or_else(|| LauncherError::InvalidInput("整合包缺少 minecraft 版本声明".into()))?;
    let loader = if let Some(v) = deps.get("fabric-loader") {
        LoaderSelection::Fabric {
            loader_version: v.clone(),
        }
    } else if let Some(v) = deps.get("neoforge") {
        LoaderSelection::NeoForge {
            neoforge_version: v.clone(),
        }
    } else if let Some(v) = deps.get("forge") {
        LoaderSelection::Forge {
            forge_version: v.clone(),
        }
    } else {
        LoaderSelection::Vanilla
    };
    Ok((mc, loader))
}

fn loader_from_curseforge(mc: &CurseforgeMcBlock) -> LoaderSelection {
    let chosen = mc
        .mod_loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| mc.mod_loaders.first());
    let Some(entry) = chosen else {
        return LoaderSelection::Vanilla;
    };
    let id = entry.id.trim();
    if let Some(v) = id.strip_prefix("neoforge-") {
        LoaderSelection::NeoForge {
            neoforge_version: v.to_string(),
        }
    } else if let Some(v) = id.strip_prefix("forge-") {
        LoaderSelection::Forge {
            forge_version: v.to_string(),
        }
    } else if let Some(v) = id.strip_prefix("fabric-") {
        LoaderSelection::Fabric {
            loader_version: v.to_string(),
        }
    } else {
        LoaderSelection::Vanilla
    }
}

pub fn inspect_modpack(
    archive_path: &Path,
    has_curseforge_key: bool,
) -> Result<ModpackPreview, LauncherError> {
    if !archive_path.is_file() {
        return Err(LauncherError::InvalidInput(format!(
            "整合包文件不存在: {}",
            archive_path.display()
        )));
    }
    if let Ok(index) = parse_mrpack_index(archive_path) {
        let (mc_version, loader) = loader_from_mrpack_deps(&index.dependencies)?;
        let client_file_count = index
            .files
            .iter()
            .filter(|f| {
                f.env
                    .as_ref()
                    .and_then(|e| e.client.as_deref())
                    .map(|c| !c.eq_ignore_ascii_case("unsupported"))
                    .unwrap_or(true)
            })
            .count();
        return Ok(ModpackPreview {
            format: ModpackFormat::Mrpack,
            suggested_version_id: sanitize_suggested_version_id(&index.name),
            name: index.name,
            version: index.version_id,
            summary: index.summary,
            mc_version,
            loader,
            file_count: client_file_count,
            requires_curseforge_key: false,
        });
    }

    if let Ok(cf) = parse_curseforge_manifest(archive_path) {
        let loader = loader_from_curseforge(&cf.minecraft);
        let name = if cf.name.trim().is_empty() {
            "CurseForge-Modpack".to_string()
        } else {
            cf.name.clone()
        };
        return Ok(ModpackPreview {
            format: ModpackFormat::CurseforgeZip,
            suggested_version_id: sanitize_suggested_version_id(&name),
            name,
            version: cf.version,
            summary: String::new(),
            mc_version: cf.minecraft.version,
            loader,
            file_count: cf.files.len(),
            requires_curseforge_key: !has_curseforge_key && !cf.files.is_empty(),
        });
    }

    Err(LauncherError::InvalidInput(
        "不支持的整合包格式（需要包含 modrinth.index.json 的 .mrpack 或包含 manifest.json 的 CurseForge .zip）"
            .into(),
    ))
}

pub fn build_mrpack_download_items(
    index: &MrpackIndex,
    game_dir: &Path,
) -> Result<Vec<BatchDownloadItem>, LauncherError> {
    let mut items = Vec::new();
    for entry in &index.files {
        if entry
            .env
            .as_ref()
            .and_then(|e| e.client.as_deref())
            .map(|c| c.eq_ignore_ascii_case("unsupported"))
            .unwrap_or(false)
        {
            continue;
        }
        let dest = safe_join_under(game_dir, &entry.path)?;
        items.push(BatchDownloadItem {
            candidates: entry.downloads.clone(),
            dest,
            sha1: entry.hashes.get("sha1").cloned(),
            sha512: entry.hashes.get("sha512").cloned(),
            size: Some(entry.file_size),
            display_name: entry.path.clone(),
        });
    }
    Ok(items)
}

pub fn build_curseforge_manual_list(manifest: &CurseforgeManifest) -> Vec<ManualModpackFile> {
    manifest
        .files
        .iter()
        .map(|f| ManualModpackFile {
            project_id: f.project_id,
            file_id: f.file_id,
            file_name: None,
            url: format!(
                "https://www.curseforge.com/projects/{}/files/{}",
                f.project_id, f.file_id
            ),
            reason: "未配置 CurseForge API Key，需手动下载或配置 Key 后重试".into(),
        })
        .collect()
}

pub fn extract_zip_prefix_safely(
    archive_path: &Path,
    prefix: &str,
    dest_root: &Path,
) -> Result<usize, LauncherError> {
    let norm_prefix = prefix.trim_matches('/').replace('\\', "/");
    if norm_prefix.is_empty() {
        return Ok(0);
    }
    let prefix_slash = format!("{norm_prefix}/");
    let file = std::fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut extracted = 0usize;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(LauncherError::InvalidInput(format!(
                "拒绝不安全的整合包路径: {}",
                entry.name()
            )));
        };
        let norm_name = enclosed.to_string_lossy().replace('\\', "/");
        let Some(rel) = norm_name.strip_prefix(&prefix_slash) else {
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        let target = safe_join_under(dest_root, rel)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out_file = std::fs::File::create(&target)?;
        std::io::copy(&mut entry, &mut out_file)?;
        extracted += 1;
    }
    Ok(extracted)
}

pub fn rollback_version_dir(mc_root: &Path, version_id: &str) {
    let ver_dir = mc_root.join("versions").join(version_id);
    if ver_dir.exists() {
        let _ = std::fs::remove_dir_all(&ver_dir);
    }
}

fn flatten_game_args(entries: &[ArgEntry]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            ArgEntry::Simple(s) => out.push(s.clone()),
            ArgEntry::Ruled { value, .. } => match value {
                ArgValue::Single(s) => out.push(s.clone()),
                ArgValue::Multiple(list) => out.extend(list.iter().cloned()),
            },
        }
    }
    out
}

fn detect_export_dependencies(
    mc_root: &Path,
    version_id: &str,
) -> Result<HashMap<String, String>, LauncherError> {
    let mut deps = HashMap::new();
    if let Ok(resolved) = resolve_version(mc_root, version_id) {
        deps.insert("minecraft".to_string(), resolved.mc_version.clone());

        let game_args = flatten_game_args(&resolved.arguments.game);
        for pair in game_args.windows(2) {
            if pair[0] == "--fml.neoForgeVersion" && !pair[1].is_empty() {
                deps.insert("neoforge".to_string(), pair[1].clone());
            } else if pair[0] == "--fml.forgeVersion" && !pair[1].is_empty() {
                deps.insert("forge".to_string(), pair[1].clone());
            }
        }

        for lib in &resolved.libraries {
            let parts: Vec<&str> = lib.name.split(':').collect();
            if parts.len() < 3 {
                continue;
            }
            let (group, artifact, ver) = (parts[0], parts[1], parts[2]);
            if group == "net.fabricmc" && artifact == "fabric-loader" {
                deps.insert("fabric-loader".to_string(), ver.to_string());
            } else if group == "net.neoforged" && artifact == "neoforge" {
                deps.entry("neoforge".to_string())
                    .or_insert_with(|| ver.to_string());
            } else if group == "net.minecraftforge" && (artifact == "forge" || artifact == "fmlloader") {
                let clean = ver.split_once('-').map(|(_, v)| v).unwrap_or(ver);
                deps.entry("forge".to_string())
                    .or_insert_with(|| clean.to_string());
            }
        }
        return Ok(deps);
    }

    // Fallback when parent vanilla json is missing in test fixtures
    let vj = read_version_json(mc_root, version_id)?;
    let mc_version = vj.inherits_from.clone().unwrap_or_else(|| vj.id.clone());
    deps.insert("minecraft".to_string(), mc_version);
    for lib in &vj.libraries {
        let parts: Vec<&str> = lib.name.split(':').collect();
        if parts.len() < 3 {
            continue;
        }
        let (group, artifact, ver) = (parts[0], parts[1], parts[2]);
        if group == "net.fabricmc" && artifact == "fabric-loader" {
            deps.insert("fabric-loader".to_string(), ver.to_string());
        } else if group == "net.neoforged" && artifact == "neoforge" {
            deps.insert("neoforge".to_string(), ver.to_string());
        } else if group == "net.minecraftforge" && (artifact == "forge" || artifact == "fmlloader") {
            let clean = ver.split_once('-').map(|(_, v)| v).unwrap_or(ver);
            deps.insert("forge".to_string(), clean.to_string());
        }
    }
    Ok(deps)
}

fn collect_files_recursive(base: &Path, rel_prefix: &Path, out: &mut Vec<(String, PathBuf)>) {
    let full = base.join(rel_prefix);
    if full.is_file() {
        let rel_str = rel_prefix.to_string_lossy().replace('\\', "/");
        out.push((rel_str, full));
        return;
    }
    if let Ok(entries) = std::fs::read_dir(&full) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name() else {
                continue;
            };
            let next_rel = rel_prefix.join(name);
            if path.is_dir() {
                collect_files_recursive(base, &next_rel, out);
            } else if path.is_file() {
                let rel_str = next_rel.to_string_lossy().replace('\\', "/");
                out.push((rel_str, path));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn build_mrpack_export(
    client: &reqwest::Client,
    mc_root: &Path,
    version_id: &str,
    game_dir: &Path,
    output_path: &Path,
    pack_name: &str,
    pack_version: &str,
    summary: &str,
    include_entries: &[String],
) -> Result<ModpackExportResult, LauncherError> {
    build_mrpack_export_with_base(
        client,
        MODRINTH_API_BASE,
        mc_root,
        version_id,
        game_dir,
        output_path,
        pack_name,
        pack_version,
        summary,
        include_entries,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn build_mrpack_export_with_base(
    client: &reqwest::Client,
    modrinth_base: &str,
    mc_root: &Path,
    version_id: &str,
    game_dir: &Path,
    output_path: &Path,
    pack_name: &str,
    pack_version: &str,
    summary: &str,
    include_entries: &[String],
) -> Result<ModpackExportResult, LauncherError> {
    // Phase 1: Offload filesystem traversal and SHA-1/SHA-512 hashing off Tokio worker
    let mc_root_pb = mc_root.to_path_buf();
    let ver_id_owned = version_id.to_string();
    let game_dir_pb = game_dir.to_path_buf();
    let include_owned = include_entries.to_vec();

    let (deps, indexable, mut override_files) = tokio::task::spawn_blocking(
        move || -> Result<
            (
                HashMap<String, String>,
                Vec<(String, PathBuf, String, String, u64)>,
                Vec<(String, PathBuf)>,
            ),
            LauncherError,
        > {
            let deps = detect_export_dependencies(&mc_root_pb, &ver_id_owned)?;
            let mut collected: Vec<(String, PathBuf)> = Vec::new();
            for entry in &include_owned {
                let clean = entry.trim().trim_matches('/').trim_matches('\\');
                if clean.is_empty() || safe_join_under(&game_dir_pb, clean).is_err() {
                    continue;
                }
                collect_files_recursive(&game_dir_pb, Path::new(clean), &mut collected);
            }

            let mut indexable = Vec::new();
            let mut override_files = Vec::new();
            for (rel, full) in collected {
                let is_indexable = rel.starts_with("mods/")
                    || rel.starts_with("shaderpacks/")
                    || rel.starts_with("resourcepacks/");
                if is_indexable && !rel.to_ascii_lowercase().ends_with(".disabled") {
                    let (sha1, sha512) = hash_file_sha1_sha512(&full)?;
                    let size = std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0);
                    indexable.push((rel, full, sha1, sha512, size));
                } else {
                    override_files.push((rel, full));
                }
            }
            Ok((deps, indexable, override_files))
        },
    )
    .await
    .map_err(|e| LauncherError::Internal(e.to_string()))??;

    // Phase 2: Async Modrinth hash lookup
    let hashes: Vec<String> = indexable.iter().map(|(_, _, _, s512, _)| s512.clone()).collect();
    let matched_map = lookup_modrinth_by_hashes_with_base(client, modrinth_base, &hashes)
        .await
        .unwrap_or_default();

    let mut mr_files: Vec<MrpackFileEntry> = Vec::new();
    for (rel, full, sha1, sha512, size) in indexable {
        if let Some(dto) = matched_map.get(&sha512) {
            if let Some(file_dto) = dto
                .files
                .iter()
                .find(|f| f.hashes.sha512.as_deref() == Some(sha512.as_str()))
                .or_else(|| dto.files.iter().find(|f| f.primary))
                .or_else(|| dto.files.first())
            {
                let mut hmap = HashMap::new();
                hmap.insert("sha1".to_string(), sha1);
                hmap.insert("sha512".to_string(), sha512);
                mr_files.push(MrpackFileEntry {
                    path: rel,
                    hashes: hmap,
                    env: Some(MrpackEnv {
                        client: Some("required".into()),
                        server: Some("optional".into()),
                    }),
                    downloads: vec![file_dto.url.clone()],
                    file_size: size,
                });
                continue;
            }
        }
        override_files.push((rel, full));
    }

    let index = MrpackIndex {
        format_version: 1,
        game: "minecraft".to_string(),
        version_id: pack_version.trim().to_string(),
        name: pack_name.trim().to_string(),
        summary: summary.trim().to_string(),
        files: mr_files.clone(),
        dependencies: deps,
    };

    // Phase 3: Offload ZIP compression and file I/O off Tokio worker
    let out_pb = output_path.to_path_buf();
    let indexed_count = mr_files.len();
    let override_count = override_files.len();
    tokio::task::spawn_blocking(move || -> Result<(), LauncherError> {
        if let Some(parent) = out_pb.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let out_file = std::fs::File::create(&out_pb)?;
        let mut zw = zip::ZipWriter::new(out_file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        zw.start_file("modrinth.index.json", opts)?;
        zw.write_all(&serde_json::to_vec_pretty(&index)?)?;

        for (rel, full) in &override_files {
            let entry_path = format!("overrides/{rel}");
            zw.start_file(&entry_path, opts)?;
            let mut src = std::fs::File::open(full)?;
            std::io::copy(&mut src, &mut zw)?;
        }
        zw.finish()?;
        Ok(())
    })
    .await
    .map_err(|e| LauncherError::Internal(e.to_string()))??;

    Ok(ModpackExportResult {
        output_path: output_path.to_string_lossy().to_string(),
        indexed_count,
        override_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minecraft::installer::LoaderSelection;
    use sha2::{Digest, Sha512};
    use std::io::Write;
    use tempfile::tempdir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn make_zip(path: &std::path::Path, entries: &[(&str, &[u8])]) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        let file = std::fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, bytes) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(bytes).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn inspects_mrpack_and_curseforge_zip_manifests() {
        let dir = tempdir().unwrap();
        let mrpack = dir.path().join("pack.mrpack");
        let mr_json = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "1.2.0",
            "name": "My Cool Pack",
            "summary": "Fast Fabric pack",
            "files": [
                { "path": "mods/sodium.jar", "hashes": { "sha1": "a", "sha512": "b" }, "downloads": ["https://example.com/s.jar"], "fileSize": 100 }
            ],
            "dependencies": {
                "minecraft": "1.21.4",
                "fabric-loader": "0.16.10"
            }
        });
        make_zip(&mrpack, &[("modrinth.index.json", mr_json.to_string().as_bytes())]);

        let prev = inspect_modpack(&mrpack, false).unwrap();
        assert_eq!(prev.format, ModpackFormat::Mrpack);
        assert_eq!(prev.name, "My Cool Pack");
        assert_eq!(prev.mc_version, "1.21.4");
        assert_eq!(
            prev.loader,
            LoaderSelection::Fabric {
                loader_version: "0.16.10".into()
            }
        );
        assert_eq!(prev.file_count, 1);
        assert!(!prev.requires_curseforge_key);

        let cf_zip = dir.path().join("cf.zip");
        let cf_json = serde_json::json!({
            "manifestType": "minecraftModpack",
            "manifestVersion": 1,
            "name": "NeoPack",
            "version": "2.0",
            "overrides": "overrides",
            "minecraft": {
                "version": "1.21.1",
                "modLoaders": [{ "id": "neoforge-21.1.72", "primary": true }]
            },
            "files": [
                { "projectID": 238222, "fileID": 5555, "required": true }
            ]
        });
        make_zip(&cf_zip, &[("manifest.json", cf_json.to_string().as_bytes())]);

        let cf_prev = inspect_modpack(&cf_zip, false).unwrap();
        assert_eq!(cf_prev.format, ModpackFormat::CurseforgeZip);
        assert_eq!(cf_prev.mc_version, "1.21.1");
        assert_eq!(
            cf_prev.loader,
            LoaderSelection::NeoForge {
                neoforge_version: "21.1.72".into()
            }
        );
        assert!(cf_prev.requires_curseforge_key);

        let bad_zip = dir.path().join("bad.zip");
        make_zip(&bad_zip, &[("hello.txt", b"world")]);
        assert!(inspect_modpack(&bad_zip, true).is_err());
    }

    #[test]
    fn safe_join_under_rejects_zip_slip_paths() {
        let dir = tempdir().unwrap();
        for bad in ["../evil.jar", "mods/../../evil.jar", "/abs/path", r"C:\evil.jar", ""] {
            assert!(
                safe_join_under(dir.path(), bad).is_err(),
                "expected zip-slip rejection for {bad:?}"
            );
        }
        let ok = safe_join_under(dir.path(), "mods/sodium.jar").unwrap();
        assert_eq!(ok, dir.path().join("mods").join("sodium.jar"));
    }

    #[test]
    fn mrpack_file_filter_skips_server_only_and_client_overrides_win() {
        let dir = tempdir().unwrap();
        let mrpack = dir.path().join("pack.mrpack");
        let mr_json = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "1.0",
            "name": "EnvTest",
            "files": [
                { "path": "mods/client.jar", "hashes": { "sha1": "a", "sha512": "b" }, "env": { "client": "required", "server": "unsupported" }, "downloads": ["https://example.com/c.jar"], "fileSize": 10 },
                { "path": "mods/server_only.jar", "hashes": { "sha1": "c", "sha512": "d" }, "env": { "client": "unsupported", "server": "required" }, "downloads": ["https://example.com/s.jar"], "fileSize": 10 }
            ],
            "dependencies": { "minecraft": "1.21.4" }
        });
        make_zip(
            &mrpack,
            &[
                ("modrinth.index.json", mr_json.to_string().as_bytes()),
                ("overrides/options.txt", b"fov:70"),
                ("client-overrides/options.txt", b"fov:90"),
            ],
        );

        let index = parse_mrpack_index(&mrpack).unwrap();
        let game_dir = dir.path().join("game");
        let items = build_mrpack_download_items(&index, &game_dir).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].display_name, "mods/client.jar");

        extract_zip_prefix_safely(&mrpack, "overrides/", &game_dir).unwrap();
        extract_zip_prefix_safely(&mrpack, "client-overrides/", &game_dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(game_dir.join("options.txt")).unwrap(),
            "fov:90"
        );
    }

    #[test]
    fn curseforge_manifest_without_api_key_lists_manual_files() {
        let dir = tempdir().unwrap();
        let cf_zip = dir.path().join("cf.zip");
        let cf_json = serde_json::json!({
            "manifestType": "minecraftModpack",
            "manifestVersion": 1,
            "name": "CFPack",
            "version": "1.0",
            "overrides": "overrides",
            "minecraft": { "version": "1.20.1", "modLoaders": [{ "id": "forge-47.2.0", "primary": true }] },
            "files": [
                { "projectID": 238222, "fileID": 5555, "required": true },
                { "projectID": 300000, "fileID": 6666, "required": true }
            ]
        });
        make_zip(
            &cf_zip,
            &[
                ("manifest.json", cf_json.to_string().as_bytes()),
                ("overrides/config/demo.toml", b"enabled = true"),
            ],
        );

        let manifest = parse_curseforge_manifest(&cf_zip).unwrap();
        let manual = build_curseforge_manual_list(&manifest);
        assert_eq!(manual.len(), 2);
        assert!(manual[0].url.contains("238222"));

        let game_dir = dir.path().join("game");
        extract_zip_prefix_safely(&cf_zip, "overrides/", &game_dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(game_dir.join("config/demo.toml")).unwrap(),
            "enabled = true"
        );
    }

    #[tokio::test]
    async fn export_modpack_creates_valid_mrpack_with_modrinth_index_and_overrides() {
        let server = MockServer::start().await;
        let dir = tempdir().unwrap();
        let mc_root = dir.path().join("mc");
        let ver_dir = mc_root.join("versions/MyPack");
        std::fs::create_dir_all(ver_dir.join("mods")).unwrap();
        std::fs::create_dir_all(ver_dir.join("config")).unwrap();
        std::fs::create_dir_all(ver_dir.join("saves/world")).unwrap();

        let ver_json = serde_json::json!({
            "id": "MyPack",
            "inheritsFrom": "1.21.4",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries": [
                { "name": "net.fabricmc:fabric-loader:0.16.10" }
            ]
        });
        std::fs::write(ver_dir.join("MyPack.json"), ver_json.to_string()).unwrap();

        let matched_bytes = b"matched-modrinth-mod-jar";
        let matched_sha512 = hex::encode(Sha512::digest(matched_bytes));
        std::fs::write(ver_dir.join("mods/sodium.jar"), matched_bytes).unwrap();
        std::fs::write(ver_dir.join("mods/custom.jar"), b"custom-local-mod").unwrap();
        std::fs::write(ver_dir.join("config/test.toml"), b"k = 1").unwrap();
        std::fs::write(ver_dir.join("saves/world/level.dat"), b"world-save").unwrap();

        Mock::given(method("POST"))
            .and(path("/version_files"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                matched_sha512.clone(): {
                    "id": "ver1",
                    "project_id": "AANobbMI",
                    "version_number": "0.6.5",
                    "name": "Sodium",
                    "files": [{
                        "url": "https://cdn.modrinth.com/sodium.jar",
                        "filename": "sodium.jar",
                        "primary": true,
                        "size": matched_bytes.len(),
                        "hashes": { "sha1": "1111", "sha512": matched_sha512 }
                    }],
                    "dependencies": []
                }
            })))
            .mount(&server)
            .await;

        let out_mrpack = dir.path().join("out/exported.mrpack");
        let client = reqwest::Client::new();
        let res = build_mrpack_export_with_base(
            &client,
            &server.uri(),
            &mc_root,
            "MyPack",
            &ver_dir,
            &out_mrpack,
            "Exported Pack",
            "1.0.0",
            "Test export",
            &["mods".into(), "config".into()],
        )
        .await
        .unwrap();

        assert_eq!(res.indexed_count, 1);
        assert_eq!(res.override_count, 2); // custom.jar + config/test.toml

        let prev = inspect_modpack(&out_mrpack, true).unwrap();
        assert_eq!(prev.name, "Exported Pack");
        assert_eq!(prev.mc_version, "1.21.4");
        assert_eq!(prev.file_count, 1);

        let file = std::fs::File::open(&out_mrpack).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        assert!(zip.by_name("overrides/mods/custom.jar").is_ok());
        assert!(zip.by_name("overrides/config/test.toml").is_ok());
        assert!(zip.by_name("overrides/saves/world/level.dat").is_err());
    }

    #[test]
    fn rollback_helper_deletes_version_dir_on_failure_or_cancel() {
        let dir = tempdir().unwrap();
        let ver_dir = dir.path().join("versions/BrokenPack");
        std::fs::create_dir_all(ver_dir.join("mods")).unwrap();
        std::fs::write(ver_dir.join("mods/a.jar"), b"x").unwrap();

        rollback_version_dir(dir.path(), "BrokenPack");
        assert!(!ver_dir.exists());
    }

    #[test]
    fn detect_export_dependencies_extracts_modern_forge_and_neoforge_game_args() {
        let dir = tempdir().unwrap();
        let mc_root = dir.path();

        // Parent 1.21.1 vanilla json
        std::fs::create_dir_all(mc_root.join("versions/1.21.1")).unwrap();
        std::fs::write(
            mc_root.join("versions/1.21.1/1.21.1.json"),
            serde_json::json!({
                "id": "1.21.1",
                "mainClass": "net.minecraft.client.main.Main",
                "libraries": []
            })
            .to_string(),
        )
        .unwrap();

        // Modern NeoForge child version.json using --fml.neoForgeVersion in arguments.game
        std::fs::create_dir_all(mc_root.join("versions/1.21.1-NeoForge")).unwrap();
        std::fs::write(
            mc_root.join("versions/1.21.1-NeoForge/1.21.1-NeoForge.json"),
            serde_json::json!({
                "id": "1.21.1-NeoForge",
                "inheritsFrom": "1.21.1",
                "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
                "arguments": {
                    "game": ["--fml.neoForgeVersion", "21.1.72", "--fml.mcVersion", "1.21.1"]
                },
                "libraries": []
            })
            .to_string(),
        )
        .unwrap();

        let neo_deps = detect_export_dependencies(mc_root, "1.21.1-NeoForge").unwrap();
        assert_eq!(neo_deps.get("minecraft").map(String::as_str), Some("1.21.1"));
        assert_eq!(neo_deps.get("neoforge").map(String::as_str), Some("21.1.72"));

        // Modern Forge child version.json using --fml.forgeVersion in arguments.game
        std::fs::create_dir_all(mc_root.join("versions/1.21.1-Forge")).unwrap();
        std::fs::write(
            mc_root.join("versions/1.21.1-Forge/1.21.1-Forge.json"),
            serde_json::json!({
                "id": "1.21.1-Forge",
                "inheritsFrom": "1.21.1",
                "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
                "arguments": {
                    "game": ["--fml.forgeVersion", "52.0.15", "--fml.mcVersion", "1.21.1"]
                },
                "libraries": []
            })
            .to_string(),
        )
        .unwrap();

        let forge_deps = detect_export_dependencies(mc_root, "1.21.1-Forge").unwrap();
        assert_eq!(forge_deps.get("minecraft").map(String::as_str), Some("1.21.1"));
        assert_eq!(forge_deps.get("forge").map(String::as_str), Some("52.0.15"));
    }
}
