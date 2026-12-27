use crate::content::{ContentKind, LocalContentItem};
use crate::error::LauncherError;
use regex::Regex;
use sha1::Sha1;
use sha2::{Digest, Sha512};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

pub fn validate_single_filename(name: &str) -> Result<(), LauncherError> {
    if name.trim().is_empty() || name == "." || name == ".." {
        return Err(LauncherError::InvalidInput("文件名不能为空或非法".into()));
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err(LauncherError::InvalidInput(format!(
            "文件名不能包含路径分隔符: {name}"
        )));
    }
    let mut comps = Path::new(name).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(LauncherError::InvalidInput(format!("非法文件名: {name}"))),
    }
}

pub fn hash_file_sha1_sha512(path: &Path) -> Result<(String, String), LauncherError> {
    let mut file = std::fs::File::open(path)?;
    let mut h1 = Sha1::new();
    let mut h512 = Sha512::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h1.update(&buf[..n]);
        h512.update(&buf[..n]);
    }
    Ok((hex::encode(h1.finalize()), hex::encode(h512.finalize())))
}

#[derive(Default)]
struct ExtractedMeta {
    display_name: Option<String>,
    version: Option<String>,
    mod_id: Option<String>,
    description: Option<String>,
}

fn read_zip_entry_string(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

fn extract_toml_field(content: &str, key: &str) -> Option<String> {
    // Handle triple-quoted or single/double quoted values under [[mods]]
    let pat_triple = format!(r#"(?ms)^\s*{key}\s*=\s*(?:'''(.*?)'''|"""(.*?)""")"#);
    if let Ok(re) = Regex::new(&pat_triple) {
        if let Some(cap) = re.captures(content) {
            let val = cap.get(1).or_else(|| cap.get(2)).map(|m| m.as_str().trim().to_string());
            if let Some(v) = val.filter(|s| !s.is_empty()) {
                return Some(v);
            }
        }
    }
    let pat_line = format!(r#"(?m)^\s*{key}\s*=\s*["']([^"'\r\n]+)["']"#);
    Regex::new(&pat_line)
        .ok()
        .and_then(|re| re.captures(content))
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
}

fn extract_json_text(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::String(s) => {
            let t = s.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }
        serde_json::Value::Object(map) => map
            .get("text")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        _ => None,
    }
}

fn extract_archive_metadata(path: &Path, kind: ContentKind) -> ExtractedMeta {
    let Ok(file) = std::fs::File::open(path) else {
        return ExtractedMeta::default();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return ExtractedMeta::default();
    };

    match kind {
        ContentKind::Mod => {
            if let Some(raw) = read_zip_entry_string(&mut archive, "fabric.mod.json") {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    return ExtractedMeta {
                        display_name: val.get("name").and_then(|v| v.as_str()).map(str::to_string),
                        version: val.get("version").and_then(|v| v.as_str()).map(str::to_string),
                        mod_id: val.get("id").and_then(|v| v.as_str()).map(str::to_string),
                        description: val
                            .get("description")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                    };
                }
            }
            for toml_path in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
                if let Some(raw) = read_zip_entry_string(&mut archive, toml_path) {
                    let section = raw
                        .split("[[mods]]")
                        .nth(1)
                        .unwrap_or(&raw);
                    let version = extract_toml_field(section, "version")
                        .filter(|v| v != "${file.jarVersion}");
                    return ExtractedMeta {
                        display_name: extract_toml_field(section, "displayName"),
                        version,
                        mod_id: extract_toml_field(section, "modId"),
                        description: extract_toml_field(section, "description"),
                    };
                }
            }
            if let Some(raw) = read_zip_entry_string(&mut archive, "mcmod.info") {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let first = val
                        .as_array()
                        .and_then(|a| a.first())
                        .or_else(|| val.get("modList").and_then(|v| v.as_array()).and_then(|a| a.first()));
                    if let Some(obj) = first {
                        return ExtractedMeta {
                            display_name: obj.get("name").and_then(|v| v.as_str()).map(str::to_string),
                            version: obj.get("version").and_then(|v| v.as_str()).map(str::to_string),
                            mod_id: obj.get("modid").and_then(|v| v.as_str()).map(str::to_string),
                            description: obj
                                .get("description")
                                .and_then(|v| v.as_str())
                                .map(str::to_string),
                        };
                    }
                }
            }
            ExtractedMeta::default()
        }
        ContentKind::Shader | ContentKind::ResourcePack | ContentKind::Modpack => {
            if let Some(raw) = read_zip_entry_string(&mut archive, "pack.mcmeta") {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let desc = val
                        .get("pack")
                        .and_then(|p| p.get("description"))
                        .and_then(extract_json_text);
                    return ExtractedMeta {
                        description: desc,
                        ..ExtractedMeta::default()
                    };
                }
            }
            ExtractedMeta::default()
        }
    }
}

fn inspect_single_item(path: &Path, kind: ContentKind) -> Result<LocalContentItem, LauncherError> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| LauncherError::InvalidInput("无法读取文件名".into()))?
        .to_string();
    let enabled = !file_name.to_ascii_lowercase().ends_with(".disabled");
    let meta = std::fs::metadata(path)?;
    let size_bytes = meta.len();
    let modified_at = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (sha1, sha512) = hash_file_sha1_sha512(path)?;
    let extracted = extract_archive_metadata(path, kind);
    let fallback_name = file_name
        .strip_suffix(".disabled")
        .unwrap_or(&file_name)
        .strip_suffix(kind.primary_ext())
        .unwrap_or(&file_name)
        .to_string();

    Ok(LocalContentItem {
        file_name,
        display_name: extracted
            .display_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_name),
        zh_title: None,
        version: extracted.version,
        mod_id: extracted.mod_id,
        description: extracted.description,
        enabled,
        size_bytes,
        sha1,
        sha512,
        modified_at,
    })
}

pub fn content_dir(game_dir: &Path, kind: ContentKind) -> PathBuf {
    game_dir.join(kind.subdir())
}

pub fn list_local_content(
    game_dir: &Path,
    kind: ContentKind,
) -> Result<Vec<LocalContentItem>, LauncherError> {
    let dir = content_dir(game_dir, kind);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !kind.matches_filename(name) {
            continue;
        }
        if let Ok(item) = inspect_single_item(&path, kind) {
            items.push(item);
        }
    }
    items.sort_by(|a, b| {
        b.enabled
            .cmp(&a.enabled)
            .then_with(|| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()))
    });
    Ok(items)
}

pub fn toggle_local_content(
    game_dir: &Path,
    kind: ContentKind,
    file_name: &str,
    enabled: bool,
) -> Result<LocalContentItem, LauncherError> {
    validate_single_filename(file_name)?;
    let dir = content_dir(game_dir, kind);
    let src = dir.join(file_name);
    if !src.exists() {
        return Err(LauncherError::InvalidInput(format!("找不到文件: {file_name}")));
    }
    let currently_disabled = file_name.to_ascii_lowercase().ends_with(".disabled");
    let target_name = if enabled && currently_disabled {
        file_name[..file_name.len() - ".disabled".len()].to_string()
    } else if !enabled && !currently_disabled {
        format!("{file_name}.disabled")
    } else {
        return inspect_single_item(&src, kind);
    };
    let dest = dir.join(&target_name);
    if dest.exists() {
        return Err(LauncherError::InvalidInput(format!(
            "目标文件已存在，无法切换状态: {target_name}"
        )));
    }
    std::fs::rename(&src, &dest)?;
    inspect_single_item(&dest, kind)
}

pub fn delete_local_content(
    game_dir: &Path,
    kind: ContentKind,
    file_name: &str,
) -> Result<(), LauncherError> {
    validate_single_filename(file_name)?;
    let target = content_dir(game_dir, kind).join(file_name);
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    Ok(())
}

pub fn import_local_content_files(
    game_dir: &Path,
    kind: ContentKind,
    source_paths: &[PathBuf],
) -> Result<usize, LauncherError> {
    let dir = content_dir(game_dir, kind);
    std::fs::create_dir_all(&dir)?;
    let mut imported = 0usize;
    for src in source_paths {
        if !src.is_file() {
            return Err(LauncherError::InvalidInput(format!(
                "源文件不存在: {}",
                src.display()
            )));
        }
        let file_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| LauncherError::InvalidInput("无效源文件名".into()))?;
        validate_single_filename(file_name)?;
        if !kind.matches_filename(file_name) {
            return Err(LauncherError::InvalidInput(format!(
                "文件 {file_name} 不是有效的 {} 文件（需为 {}）",
                kind.subdir(),
                kind.primary_ext()
            )));
        }
        std::fs::copy(src, dir.join(file_name))?;
        imported += 1;
    }
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    fn write_zip(path: &std::path::Path, files: &[(&str, &str)]) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        let f = std::fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in files {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(body.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn scans_fabric_forge_neoforge_mods_and_resourcepack_metadata() {
        let dir = tempdir().unwrap();
        write_zip(
            &dir.path().join("mods/sodium.jar"),
            &[(
                "fabric.mod.json",
                r#"{"id":"sodium","name":"Sodium","version":"0.6.5","description":"Fast renderer"}"#,
            )],
        );
        write_zip(
            &dir.path().join("mods/jei.jar.disabled"),
            &[(
                "META-INF/neoforge.mods.toml",
                "[[mods]]\nmodId=\"jei\"\ndisplayName=\"Just Enough Items\"\nversion=\"19.21.0\"\ndescription='''Item viewer'''\n",
            )],
        );
        write_zip(
            &dir.path().join("mods/legacy.jar"),
            &[(
                "META-INF/mods.toml",
                "[[mods]]\nmodId=\"oldmod\"\ndisplayName=\"Old Forge Mod\"\nversion=\"1.0.0\"\n",
            )],
        );
        write_zip(
            &dir.path().join("resourcepacks/faithful.zip"),
            &[(
                "pack.mcmeta",
                r#"{"pack":{"pack_format":34,"description":"Faithful 32x"}}"#,
            )],
        );

        let mods = list_local_content(dir.path(), ContentKind::Mod).unwrap();
        assert_eq!(mods.len(), 3);
        let sodium = mods.iter().find(|m| m.file_name == "sodium.jar").unwrap();
        assert_eq!(sodium.display_name, "Sodium");
        assert_eq!(sodium.mod_id.as_deref(), Some("sodium"));
        assert_eq!(sodium.version.as_deref(), Some("0.6.5"));
        assert!(sodium.enabled);
        assert_eq!(sodium.sha1.len(), 40);
        assert_eq!(sodium.sha512.len(), 128);

        let jei = mods.iter().find(|m| m.file_name == "jei.jar.disabled").unwrap();
        assert_eq!(jei.display_name, "Just Enough Items");
        assert_eq!(jei.mod_id.as_deref(), Some("jei"));
        assert!(!jei.enabled);

        let packs = list_local_content(dir.path(), ContentKind::ResourcePack).unwrap();
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].description.as_deref(), Some("Faithful 32x"));
    }

    #[test]
    fn toggles_enabled_and_disabled_suffix_and_rejects_conflict() {
        let dir = tempdir().unwrap();
        write_zip(&dir.path().join("mods/demo.jar"), &[("a.txt", "1")]);
        let disabled = toggle_local_content(dir.path(), ContentKind::Mod, "demo.jar", false).unwrap();
        assert_eq!(disabled.file_name, "demo.jar.disabled");
        assert!(!disabled.enabled);

        let enabled = toggle_local_content(dir.path(), ContentKind::Mod, "demo.jar.disabled", true).unwrap();
        assert_eq!(enabled.file_name, "demo.jar");
        assert!(enabled.enabled);

        write_zip(&dir.path().join("mods/demo.jar.disabled"), &[("a.txt", "2")]);
        let err = toggle_local_content(dir.path(), ContentKind::Mod, "demo.jar", false);
        assert!(err.is_err());
    }

    #[test]
    fn rejects_path_traversal_filenames() {
        for bad in ["", "../evil.jar", "sub/a.jar", r"a\b.jar", "..", "."] {
            assert!(
                validate_single_filename(bad).is_err(),
                "expected error for {bad:?}"
            );
        }
        assert!(validate_single_filename("sodium-0.6.5.jar.disabled").is_ok());
    }

    #[test]
    fn imports_valid_files_and_rejects_wrong_extension() {
        let dir = tempdir().unwrap();
        let src_jar = dir.path().join("incoming/cool.jar");
        let src_exe = dir.path().join("incoming/bad.exe");
        write_zip(&src_jar, &[("fabric.mod.json", r#"{"id":"cool","name":"Cool"}"#)]);
        std::fs::write(&src_exe, b"nope").unwrap();

        let count = import_local_content_files(dir.path(), ContentKind::Mod, &[src_jar]).unwrap();
        assert_eq!(count, 1);
        assert!(dir.path().join("mods/cool.jar").exists());

        let err = import_local_content_files(dir.path(), ContentKind::Mod, &[src_exe]);
        assert!(err.is_err());
    }
}
