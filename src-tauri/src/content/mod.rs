pub mod local;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ContentKind {
    Mod,
    Shader,
    ResourcePack,
}

impl ContentKind {
    pub fn subdir(self) -> &'static str {
        match self {
            ContentKind::Mod => "mods",
            ContentKind::Shader => "shaderpacks",
            ContentKind::ResourcePack => "resourcepacks",
        }
    }

    pub fn primary_ext(self) -> &'static str {
        match self {
            ContentKind::Mod => ".jar",
            ContentKind::Shader | ContentKind::ResourcePack => ".zip",
        }
    }

    pub fn modrinth_project_type(self) -> &'static str {
        match self {
            ContentKind::Mod => "mod",
            ContentKind::Shader => "shader",
            ContentKind::ResourcePack => "resourcepack",
        }
    }

    pub fn curseforge_class_id(self) -> u32 {
        match self {
            ContentKind::Mod => 6,
            ContentKind::ResourcePack => 12,
            ContentKind::Shader => 6552,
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
    pub version: Option<String>,
    pub mod_id: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub size_bytes: u64,
    pub sha1: String,
    pub sha512: String,
    pub modified_at: i64,
}
