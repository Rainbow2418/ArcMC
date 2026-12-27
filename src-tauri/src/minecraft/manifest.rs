use crate::config::models::DownloadSource;
use crate::download::mirror::candidate_urls;
use crate::error::LauncherError;
use crate::minecraft::installer::validate_version_id;
use crate::minecraft::rules::{evaluate_rules, Rule, RuleContext};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const VERSION_MANIFEST_V2_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<RemoteVersionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteVersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub release_time: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgEntry {
    Simple(String),
    Ruled {
        rules: Vec<Rule>,
        value: ArgValue,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    Single(String),
    Multiple(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<ArgEntry>,
    #[serde(default)]
    pub jvm: Vec<ArgEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadFile {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LibraryDownloads {
    pub artifact: Option<DownloadFile>,
    #[serde(default)]
    pub classifiers: HashMap<String, DownloadFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExtractRules {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    pub url: Option<String>,
    pub downloads: Option<LibraryDownloads>,
    pub rules: Option<Vec<Rule>>,
    pub natives: Option<HashMap<String, String>>,
    pub extract: Option<ExtractRules>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetIndexInfo {
    pub id: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    #[serde(rename = "totalSize")]
    pub total_size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersionInfo {
    pub component: Option<String>,
    pub major_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionDownloads {
    pub client: Option<DownloadFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    pub client: Option<LoggingClient>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    pub inherits_from: Option<String>,
    pub jar: Option<String>,
    #[serde(rename = "type")]
    pub version_type: Option<String>,
    pub main_class: Option<String>,
    pub minecraft_arguments: Option<String>,
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    pub asset_index: Option<AssetIndexInfo>,
    pub assets: Option<String>,
    pub downloads: Option<VersionDownloads>,
    pub java_version: Option<JavaVersionInfo>,
    pub logging: Option<LoggingConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedVersion {
    pub id: String,
    pub jar_id: String,
    pub mc_version: String,
    pub main_class: String,
    pub version_type: String,
    pub assets_id: String,
    pub asset_index: Option<AssetIndexInfo>,
    pub java_major: u32,
    pub minecraft_arguments: Option<String>,
    pub arguments: Arguments,
    pub libraries: Vec<Library>,
    pub logging: Option<LoggingConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalVersionSummary {
    pub id: String,
    pub inherits_from: Option<String>,
    pub mc_version: String,
    pub loader_kind: String,
    pub required_java_major: u32,
    pub has_jar: bool,
}

pub fn maven_coord_to_relative_path(coord: &str) -> Result<String, LauncherError> {
    let (base, ext) = match coord.split_once('@') {
        Some((b, e)) => (b, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = base.split(':').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(LauncherError::InvalidInput(format!(
            "无效的 Maven 坐标: {coord}"
        )));
    }
    let group_path = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let file_name = if parts.len() == 4 {
        format!("{artifact}-{version}-{}.{ext}", parts[3])
    } else {
        format!("{artifact}-{version}.{ext}")
    };
    Ok(format!("{group_path}/{artifact}/{version}/{file_name}"))
}

pub fn maven_artifact_key(coord: &str) -> String {
    let base = coord.split_once('@').map(|(b, _)| b).unwrap_or(coord);
    let parts: Vec<&str> = base.split(':').collect();
    match parts.len() {
        4 => format!("{}:{}:{}", parts[0], parts[1], parts[3]),
        3 => format!("{}:{}", parts[0], parts[1]),
        _ => base.to_string(),
    }
}

pub async fn fetch_version_manifest(
    client: &reqwest::Client,
    source: DownloadSource,
) -> Result<VersionManifest, LauncherError> {
    let candidates = candidate_urls(VERSION_MANIFEST_V2_URL, source);
    let mut last_err: Option<LauncherError> = None;
    for url in candidates {
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<VersionManifest>().await {
                Ok(manifest) => return Ok(manifest),
                Err(e) => last_err = Some(LauncherError::Network(e)),
            },
            Ok(resp) => {
                last_err = Some(LauncherError::Install(format!(
                    "拉取版本清单返回 HTTP {}",
                    resp.status()
                )));
            }
            Err(e) => {
                last_err = Some(LauncherError::Network(e));
            }
        }
    }
    Err(last_err.unwrap_or_else(|| LauncherError::Install("拉取版本清单失败".into())))
}

pub fn read_version_json(mc_root: &Path, version_id: &str) -> Result<VersionJson, LauncherError> {
    validate_version_id(version_id)?;
    let json_path = mc_root
        .join("versions")
        .join(version_id)
        .join(format!("{version_id}.json"));
    if !json_path.exists() {
        return Err(LauncherError::InvalidInput(format!(
            "版本配置文件不存在: {}",
            json_path.display()
        )));
    }
    let content = std::fs::read_to_string(&json_path)?;
    Ok(serde_json::from_str(&content)?)
}

fn detect_loader_kind(v: &VersionJson, resolved_libs: &[Library]) -> String {
    let id_lower = v.id.to_ascii_lowercase();
    let main_lower = v
        .main_class
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();

    let has_lib = |needle: &str| {
        resolved_libs
            .iter()
            .any(|l| l.name.to_ascii_lowercase().contains(needle))
    };

    if id_lower.contains("neoforge") || has_lib("net.neoforged") {
        "neoforge".into()
    } else if id_lower.contains("fabric")
        || main_lower.contains("fabricmc")
        || has_lib("net.fabricmc:fabric-loader")
    {
        "fabric".into()
    } else if id_lower.contains("forge")
        || main_lower.contains("cpw.mods")
        || main_lower.contains("minecraftforge")
        || has_lib("net.minecraftforge")
    {
        "forge".into()
    } else {
        "vanilla".into()
    }
}

pub fn scan_local_versions(mc_root: &Path) -> Result<Vec<LocalVersionSummary>, LauncherError> {
    let versions_dir = mc_root.join("versions");
    if !versions_dir.exists() {
        return Ok(Vec::new());
    }

    let mut list = Vec::new();
    for entry in std::fs::read_dir(&versions_dir)?.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(id) = path.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()) else {
            continue;
        };
        let json_path = path.join(format!("{id}.json"));
        if !json_path.exists() {
            continue;
        }
        let Ok(raw) = read_version_json(mc_root, &id) else {
            continue;
        };
        if let Ok(resolved) = resolve_version(mc_root, &id) {
            let jar_path = versions_dir
                .join(&resolved.jar_id)
                .join(format!("{}.jar", resolved.jar_id));
            let loader_kind = detect_loader_kind(&raw, &resolved.libraries);
            list.push(LocalVersionSummary {
                id,
                inherits_from: raw.inherits_from,
                mc_version: resolved.mc_version,
                loader_kind,
                required_java_major: resolved.java_major,
                has_jar: jar_path.exists(),
            });
        } else {
            let jar_path = path.join(format!("{id}.jar"));
            let loader_kind = detect_loader_kind(&raw, &raw.libraries);
            list.push(LocalVersionSummary {
                id: id.clone(),
                inherits_from: raw.inherits_from.clone(),
                mc_version: raw.inherits_from.clone().unwrap_or(id),
                loader_kind,
                required_java_major: raw.java_version.map(|j| j.major_version).unwrap_or(8),
                has_jar: jar_path.exists(),
            });
        }
    }

    list.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(list)
}

pub fn resolve_version(mc_root: &Path, version_id: &str) -> Result<ResolvedVersion, LauncherError> {
    let mut visited = HashSet::new();
    let mut chain: Vec<VersionJson> = Vec::new();
    let mut current_id = version_id.to_string();

    loop {
        if !visited.insert(current_id.clone()) {
            return Err(LauncherError::InvalidInput(format!(
                "检测到循环继承 inheritsFrom: {current_id}"
            )));
        }
        let json = read_version_json(mc_root, &current_id)?;
        let next = json.inherits_from.clone();
        chain.push(json);
        match next {
            Some(parent_id) => current_id = parent_id,
            None => break,
        }
    }

    // chain[0] is child-most, chain.last() is root parent (vanilla)
    let child = &chain[0];
    let root = chain.last().unwrap();
    let rule_ctx = RuleContext::windows_x64();

    let mut seen_artifact_keys: HashSet<String> = HashSet::new();
    let mut seen_native_keys: HashSet<String> = HashSet::new();
    let mut merged_libraries: Vec<Library> = Vec::new();
    for layer in &chain {
        for lib in &layer.libraries {
            if let Some(rules) = &lib.rules {
                if !evaluate_rules(rules, &rule_ctx) {
                    continue;
                }
            }
            let base_key = maven_artifact_key(&lib.name);
            let has_natives = lib.natives.is_some();
            let has_artifact = lib
                .downloads
                .as_ref()
                .map(|d| d.artifact.is_some())
                .unwrap_or(!has_natives);

            let keep_artifact = has_artifact && seen_artifact_keys.insert(base_key.clone());
            let keep_natives = has_natives && seen_native_keys.insert(base_key);

            if !keep_artifact && !keep_natives {
                continue;
            }

            let mut cloned = lib.clone();
            if !keep_artifact {
                if let Some(dl) = cloned.downloads.as_mut() {
                    dl.artifact = None;
                }
            }
            if !keep_natives {
                cloned.natives = None;
            }
            merged_libraries.push(cloned);
        }
    }

    let mut merged_args = Arguments::default();
    for layer in chain.iter().rev() {
        if let Some(args) = &layer.arguments {
            merged_args.jvm.extend(args.jvm.clone());
            merged_args.game.extend(args.game.clone());
        }
    }

    let main_class = chain
        .iter()
        .find_map(|v| v.main_class.clone())
        .ok_or_else(|| LauncherError::InvalidInput(format!("版本 {version_id} 缺少 mainClass")))?;

    let minecraft_arguments = chain.iter().find_map(|v| v.minecraft_arguments.clone());
    let asset_index = chain.iter().find_map(|v| v.asset_index.clone());
    let assets_id = chain
        .iter()
        .find_map(|v| v.assets.clone())
        .or_else(|| asset_index.as_ref().map(|a| a.id.clone()))
        .unwrap_or_else(|| "legacy".into());
    let java_major = chain
        .iter()
        .find_map(|v| v.java_version.as_ref().map(|j| j.major_version))
        .unwrap_or(8);
    let logging = chain.iter().find_map(|v| v.logging.clone());
    let version_type = child
        .version_type
        .clone()
        .or_else(|| root.version_type.clone())
        .unwrap_or_else(|| "release".into());

    let jar_id = chain
        .iter()
        .find_map(|v| v.jar.clone())
        .unwrap_or_else(|| {
            let child_jar = mc_root
                .join("versions")
                .join(&child.id)
                .join(format!("{}.jar", child.id));
            if child_jar.exists() {
                child.id.clone()
            } else {
                root.id.clone()
            }
        });

    Ok(ResolvedVersion {
        id: child.id.clone(),
        jar_id,
        mc_version: root.id.clone(),
        main_class,
        version_type,
        assets_id,
        asset_index,
        java_major,
        minecraft_arguments,
        arguments: merged_args,
        libraries: merged_libraries,
        logging,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn maven_coord_parses_classifier_and_extension() {
        assert_eq!(
            maven_coord_to_relative_path("net.fabricmc:fabric-loader:0.16.10").unwrap(),
            "net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar"
        );
        assert_eq!(
            maven_coord_to_relative_path("net.minecraftforge:forge:1.20.1-47.3.0:universal@jar")
                .unwrap(),
            "net/minecraftforge/forge/1.20.1-47.3.0/forge-1.20.1-47.3.0-universal.jar"
        );
        assert_eq!(
            maven_coord_to_relative_path("com.example:foo:1.0:natives-windows").unwrap(),
            "com/example/foo/1.0/foo-1.0-natives-windows.jar"
        );
        assert_eq!(
            maven_artifact_key("org.ow2.asm:asm:9.7.1"),
            "org.ow2.asm:asm"
        );
        assert_eq!(
            maven_artifact_key("org.lwjgl:lwjgl:3.3.3:natives-windows"),
            "org.lwjgl:lwjgl:natives-windows"
        );
    }

    #[test]
    fn inherits_from_deduplicates_overridden_libraries_keeping_child_version() {
        let dir = tempdir().unwrap();
        let v_root = dir.path().join("versions");
        std::fs::create_dir_all(v_root.join("1.21.4")).unwrap();
        std::fs::create_dir_all(v_root.join("1.21.4-Fabric")).unwrap();

        let parent = serde_json::json!({
            "id": "1.21.4",
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "assets": "19",
            "javaVersion": { "majorVersion": 21 },
            "arguments": {
                "game": ["--username", "${auth_player_name}"],
                "jvm": ["-Djava.library.path=${natives_directory}"]
            },
            "libraries": [
                { "name": "org.ow2.asm:asm:9.6" },
                { "name": "com.mojang:brigadier:1.3.10" }
            ]
        });
        let child = serde_json::json!({
            "id": "1.21.4-Fabric",
            "inheritsFrom": "1.21.4",
            "type": "release",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "arguments": {
                "game": [],
                "jvm": ["-DFabricMcEmu=net.minecraft.client.main.Main"]
            },
            "libraries": [
                { "name": "org.ow2.asm:asm:9.7.1" },
                { "name": "net.fabricmc:fabric-loader:0.16.10" }
            ]
        });

        std::fs::write(
            v_root.join("1.21.4").join("1.21.4.json"),
            serde_json::to_vec(&parent).unwrap(),
        )
        .unwrap();
        std::fs::write(
            v_root.join("1.21.4-Fabric").join("1.21.4-Fabric.json"),
            serde_json::to_vec(&child).unwrap(),
        )
        .unwrap();

        let resolved = resolve_version(dir.path(), "1.21.4-Fabric").unwrap();
        let names: Vec<&str> = resolved.libraries.iter().map(|l| l.name.as_str()).collect();
        assert!(names.contains(&"org.ow2.asm:asm:9.7.1"));
        assert!(!names.contains(&"org.ow2.asm:asm:9.6"));
        assert!(names.contains(&"com.mojang:brigadier:1.3.10"));
        assert!(names.contains(&"net.fabricmc:fabric-loader:0.16.10"));
        assert_eq!(resolved.jar_id, "1.21.4");
        assert_eq!(resolved.java_major, 21);
        assert_eq!(resolved.arguments.jvm.len(), 2);
    }

    #[test]
    fn inherits_from_strips_superseded_parent_artifact_when_parent_has_natives_and_validates_id() {
        let dir = tempdir().unwrap();
        let v_root = dir.path().join("versions");
        std::fs::create_dir_all(v_root.join("1.18.2")).unwrap();
        std::fs::create_dir_all(v_root.join("1.18.2-Mod")).unwrap();

        let parent = serde_json::json!({
            "id": "1.18.2",
            "mainClass": "net.minecraft.client.main.Main",
            "libraries": [
                {
                    "name": "com.mojang:text2speech:1.11.3",
                    "downloads": {
                        "artifact": { "path": "com/mojang/text2speech/1.11.3/text2speech-1.11.3.jar", "url": "https://x/old.jar" },
                        "classifiers": {
                            "natives-windows": { "path": "com/mojang/text2speech/1.11.3/text2speech-1.11.3-natives-windows.jar", "url": "https://x/nat.jar" }
                        }
                    },
                    "natives": { "windows": "natives-windows" }
                },
                {
                    "name": "org.example:oslib:1.0",
                    "rules": [{ "action": "allow", "os": { "name": "osx" } }]
                },
                {
                    "name": "org.example:oslib:1.0",
                    "rules": [{ "action": "allow", "os": { "name": "windows" } }]
                }
            ]
        });
        let child = serde_json::json!({
            "id": "1.18.2-Mod",
            "inheritsFrom": "1.18.2",
            "libraries": [
                {
                    "name": "com.mojang:text2speech:1.13.9",
                    "downloads": {
                        "artifact": { "path": "com/mojang/text2speech/1.13.9/text2speech-1.13.9.jar", "url": "https://x/new.jar" }
                    }
                }
            ]
        });
        std::fs::write(v_root.join("1.18.2/1.18.2.json"), serde_json::to_vec(&parent).unwrap()).unwrap();
        std::fs::write(v_root.join("1.18.2-Mod/1.18.2-Mod.json"), serde_json::to_vec(&child).unwrap()).unwrap();

        let resolved = resolve_version(dir.path(), "1.18.2-Mod").unwrap();
        // Only child text2speech should carry an artifact; parent native entry must have artifact stripped
        let artifact_versions: Vec<&str> = resolved
            .libraries
            .iter()
            .filter(|l| l.name.starts_with("com.mojang:text2speech:"))
            .filter(|l| l.downloads.as_ref().map(|d| d.artifact.is_some()).unwrap_or(true))
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(artifact_versions, vec!["com.mojang:text2speech:1.13.9"]);
        // Windows oslib must survive even though osx rule appeared first
        assert!(resolved
            .libraries
            .iter()
            .any(|l| l.name == "org.example:oslib:1.0"
                && l.rules.as_ref().unwrap()[0].os.as_ref().unwrap().name.as_deref() == Some("windows")));
        // Path traversal rejected in read_version_json
        assert!(read_version_json(dir.path(), "../outside").is_err());
    }
}
