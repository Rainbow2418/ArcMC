pub mod curseforge;
pub mod local;
pub mod modrinth;
pub mod saves;
pub mod zh_dict;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ContentKind {
    Mod,
    Shader,
    ResourcePack,
    Modpack,
}

impl ContentKind {
    pub fn subdir(self) -> &'static str {
        match self {
            ContentKind::Mod => "mods",
            ContentKind::Shader => "shaderpacks",
            ContentKind::ResourcePack => "resourcepacks",
            ContentKind::Modpack => "modpacks",
        }
    }

    pub fn primary_ext(self) -> &'static str {
        match self {
            ContentKind::Mod => ".jar",
            ContentKind::Shader | ContentKind::ResourcePack => ".zip",
            ContentKind::Modpack => ".mrpack",
        }
    }

    pub fn modrinth_project_type(self) -> &'static str {
        match self {
            ContentKind::Mod => "mod",
            ContentKind::Shader => "shader",
            ContentKind::ResourcePack => "resourcepack",
            ContentKind::Modpack => "modpack",
        }
    }

    pub fn curseforge_class_id(self) -> u32 {
        match self {
            ContentKind::Mod => 6,
            ContentKind::ResourcePack => 12,
            ContentKind::Shader => 6552,
            ContentKind::Modpack => 4471,
        }
    }

    pub fn matches_filename(self, file_name: &str) -> bool {
        let lower = file_name.to_ascii_lowercase();
        let base = lower.strip_suffix(".disabled").unwrap_or(&lower);
        base.ends_with(self.primary_ext())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalContentItem {
    pub file_name: String,
    pub display_name: String,
    #[serde(default)]
    pub zh_title: Option<String>,
    pub version: Option<String>,
    pub mod_id: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub size_bytes: u64,
    pub sha1: String,
    pub sha512: String,
    pub modified_at: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RemoteContentSource {
    Modrinth,
    Curseforge,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum RemoteSortBy {
    Relevance,
    #[default]
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl RemoteSortBy {
    pub fn modrinth_index(self) -> &'static str {
        match self {
            RemoteSortBy::Relevance => "relevance",
            RemoteSortBy::Downloads => "downloads",
            RemoteSortBy::Follows => "follows",
            RemoteSortBy::Newest => "newest",
            RemoteSortBy::Updated => "updated",
        }
    }

    pub fn curseforge_sort_field(self) -> u32 {
        match self {
            RemoteSortBy::Relevance => 1, // Featured
            RemoteSortBy::Follows => 2,   // Popularity
            RemoteSortBy::Updated => 3,   // LastUpdated
            RemoteSortBy::Downloads => 6, // TotalDownloads
            RemoteSortBy::Newest => 11,   // ReleasedDate
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteContentHit {
    pub source: RemoteContentSource,
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub zh_title: Option<String>,
    pub description: String,
    pub icon_url: Option<String>,
    pub author: String,
    pub downloads: u64,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteContentVersion {
    pub source: RemoteContentSource,
    pub project_id: String,
    pub version_id: String,
    pub version_number: String,
    pub name: String,
    pub file_name: String,
    pub download_url: Option<String>,
    pub manual_url: Option<String>,
    pub sha512: Option<String>,
    pub sha1: Option<String>,
    pub file_size: Option<u64>,
    pub required_dep_project_ids: Vec<String>,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContentUpdateCandidate {
    pub local_file_name: String,
    pub project_id: String,
    pub latest_version_id: String,
    pub latest_version_number: String,
    pub latest_file_name: String,
    pub download_url: String,
    pub sha512: Option<String>,
    pub sha1: Option<String>,
    pub file_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallContentResult {
    pub installed_file_name: String,
    pub installed_dependencies: Vec<String>,
    pub replaced_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ZhDictStatus {
    pub entry_count: usize,
    pub source: String,
    pub updated_at: Option<i64>,
    pub syncing: bool,
}
