use crate::error::LauncherError;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_ICON_BYTES: usize = 256 * 1024;
const MAX_SCREENSHOT_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorldSaveSummary {
    pub folder_name: String,
    pub world_name: String,
    pub size_bytes: u64,
    pub last_modified: i64,
    pub backup_count: usize,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SaveBackupEntry {
    pub file_name: String,
    pub file_path: String,
    pub world_folder: String,
    pub size_bytes: u64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotEntry {
    pub file_name: String,
    pub file_path: String,
    pub size_bytes: u64,
    pub created_at: i64,
}

pub fn validate_single_segment(name: &str) -> Result<&str, LauncherError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
    {
        return Err(LauncherError::InvalidInput(format!(
            "非法名称: {name}"
        )));
    }
    Ok(trimmed)
}

fn system_time_to_secs(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|st| st.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn calc_dir_size_bytes(dir: &Path) -> u64 {
    if !dir.exists() {
        return 0;
    }
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if meta.is_file() {
            return meta.len();
        }
        if meta.file_type().is_symlink() {
            return 0;
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(calc_dir_size_bytes(&p));
        }
    }
    total
}

fn backups_dir_for_world(game_dir: &Path, world_folder: &str) -> PathBuf {
    game_dir.join("arcmc-backups").join(world_folder)
}

fn read_world_icon_data_url(world_dir: &Path) -> Option<String> {
    let icon_path = world_dir.join("icon.png");
    let meta = std::fs::metadata(&icon_path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() as usize > MAX_ICON_BYTES {
        return None;
    }
    let bytes = std::fs::read(&icon_path).ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

pub fn list_world_saves(game_dir: &Path) -> Result<Vec<WorldSaveSummary>, LauncherError> {
    let saves_dir = game_dir.join("saves");
    if !saves_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&saves_dir)? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        if folder_name.starts_with(".restore_tmp_") {
            continue;
        }
        let level_dat = path.join("level.dat");
        let last_modified = if level_dat.exists() {
            system_time_to_secs(std::fs::metadata(&level_dat).and_then(|m| m.modified()))
        } else {
            system_time_to_secs(entry.metadata().and_then(|m| m.modified()))
        };
        let size_bytes = calc_dir_size_bytes(&path);
        let backup_dir = backups_dir_for_world(game_dir, &folder_name);
        let backup_count = if backup_dir.is_dir() {
            std::fs::read_dir(&backup_dir)
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| {
                            e.path()
                                .extension()
                                .and_then(|x| x.to_str())
                                .map(|x| x.eq_ignore_ascii_case("zip"))
                                .unwrap_or(false)
                        })
                        .count()
                })
                .unwrap_or(0)
        } else {
            0
        };
        let icon_data_url = read_world_icon_data_url(&path);
        out.push(WorldSaveSummary {
            world_name: folder_name.clone(),
            folder_name,
            size_bytes,
            last_modified,
            backup_count,
            icon_data_url,
        });
    }
    out.sort_by(|a, b| b.last_modified.cmp(&a.last_modified).then_with(|| a.folder_name.cmp(&b.folder_name)));
    Ok(out)
}

pub fn list_save_backups(
    game_dir: &Path,
    world_folder: &str,
) -> Result<Vec<SaveBackupEntry>, LauncherError> {
    let folder = validate_single_segment(world_folder)?;
    let backup_dir = backups_dir_for_world(game_dir, folder);
    if !backup_dir.exists() {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    for entry in std::fs::read_dir(&backup_dir)? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if !file_name.to_ascii_lowercase().ends_with(".zip") {
            continue;
        }
        let meta = entry.metadata()?;
        list.push(SaveBackupEntry {
            file_name,
            file_path: path.to_string_lossy().to_string(),
            world_folder: folder.to_string(),
            size_bytes: meta.len(),
            created_at: system_time_to_secs(meta.modified()),
        });
    }
    list.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.file_name.cmp(&a.file_name)));
    Ok(list)
}

fn write_world_zip(world_dir: &Path, dest_zip: &Path) -> Result<u64, LauncherError> {
    if let Some(parent) = dest_zip.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp_zip = dest_zip.with_extension("zip.part");
    let file = File::create(&tmp_zip)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    fn add_dir_to_zip(
        zip: &mut ZipWriter<File>,
        base: &Path,
        current: &Path,
        options: SimpleFileOptions,
    ) -> Result<(), LauncherError> {
        for entry in std::fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let rel = path
                .strip_prefix(base)
                .map_err(|e| LauncherError::Internal(e.to_string()))?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.eq_ignore_ascii_case("session.lock") {
                continue;
            }
            if meta.is_dir() {
                zip.add_directory(format!("{rel_str}/"), options)
                    .map_err(|e| LauncherError::Internal(format!("写入 ZIP 目录失败: {e}")))?;
                add_dir_to_zip(zip, base, &path, options)?;
            } else if meta.is_file() {
                zip.start_file(&rel_str, options)
                    .map_err(|e| LauncherError::Internal(format!("写入 ZIP 文件失败: {e}")))?;
                let mut f = File::open(&path)?;
                let mut buf = [0u8; 64 * 1024];
                loop {
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    zip.write_all(&buf[..n])?;
                }
            }
        }
        Ok(())
    }

    if let Err(e) = add_dir_to_zip(&mut zip, world_dir, world_dir, options) {
        let _ = std::fs::remove_file(&tmp_zip);
        return Err(e);
    }
    let finished = zip
        .finish()
        .map_err(|e| LauncherError::Internal(format!("完成 ZIP 归档失败: {e}")))?;
    drop(finished);

    if dest_zip.exists() {
        let _ = std::fs::remove_file(dest_zip);
    }
    std::fs::rename(&tmp_zip, dest_zip)?;
    Ok(std::fs::metadata(dest_zip)?.len())
}

pub fn backup_world_save(
    game_dir: &Path,
    world_folder: &str,
) -> Result<SaveBackupEntry, LauncherError> {
    let folder = validate_single_segment(world_folder)?;
    let world_dir = game_dir.join("saves").join(folder);
    if !world_dir.is_dir() {
        return Err(LauncherError::InvalidInput(format!(
            "存档目录不存在: {folder}"
        )));
    }
    let backup_dir = backups_dir_for_world(game_dir, folder);
    std::fs::create_dir_all(&backup_dir)?;

    let ts = Local::now().format("%Y%m%d-%H%M%S");
    let mut file_name = format!("{folder}_{ts}.zip");
    let mut dest = backup_dir.join(&file_name);
    let mut seq = 1u32;
    while dest.exists() {
        file_name = format!("{folder}_{ts}_{seq}.zip");
        dest = backup_dir.join(&file_name);
        seq += 1;
    }

    let size_bytes = write_world_zip(&world_dir, &dest)?;
    let created_at = system_time_to_secs(std::fs::metadata(&dest).and_then(|m| m.modified()));
    Ok(SaveBackupEntry {
        file_name,
        file_path: dest.to_string_lossy().to_string(),
        world_folder: folder.to_string(),
        size_bytes,
        created_at,
    })
}

pub fn export_world_save_zip(
    game_dir: &Path,
    world_folder: &str,
    dest_zip: &Path,
) -> Result<String, LauncherError> {
    let folder = validate_single_segment(world_folder)?;
    let world_dir = game_dir.join("saves").join(folder);
    if !world_dir.is_dir() {
        return Err(LauncherError::InvalidInput(format!(
            "存档目录不存在: {folder}"
        )));
    }
    write_world_zip(&world_dir, dest_zip)?;
    Ok(dest_zip.to_string_lossy().to_string())
}

fn safe_join_zip_entry(root: &Path, entry_name: &str) -> Result<PathBuf, LauncherError> {
    let rel = Path::new(entry_name);
    let mut clean = PathBuf::from(root);
    for comp in rel.components() {
        match comp {
            Component::Normal(p) => clean.push(p),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(LauncherError::InvalidInput(format!(
                    "备份归档包含非法路径: {entry_name}"
                )));
            }
        }
    }
    Ok(clean)
}

pub fn restore_world_save_backup(
    game_dir: &Path,
    world_folder: &str,
    backup_file_name: &str,
) -> Result<(), LauncherError> {
    let folder = validate_single_segment(world_folder)?;
    let backup_name = validate_single_segment(backup_file_name)?;
    let backup_zip = backups_dir_for_world(game_dir, folder).join(backup_name);
    if !backup_zip.is_file() {
        return Err(LauncherError::InvalidInput(format!(
            "备份文件不存在: {backup_name}"
        )));
    }

    let saves_dir = game_dir.join("saves");
    std::fs::create_dir_all(&saves_dir)?;
    let staging = saves_dir.join(format!(".restore_tmp_{}", chrono::Utc::now().timestamp_millis()));
    if staging.exists() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    std::fs::create_dir_all(&staging)?;

    let extract_res: Result<(), LauncherError> = (|| {
        let file = File::open(&backup_zip)?;
        let mut archive = ZipArchive::new(file)
            .map_err(|e| LauncherError::InvalidInput(format!("无法读取备份 ZIP: {e}")))?;

        for idx in 0..archive.len() {
            let mut entry = archive
                .by_index(idx)
                .map_err(|e| LauncherError::InvalidInput(format!("读取 ZIP 条目失败: {e}")))?;
            let out_path = safe_join_zip_entry(&staging, entry.name())?;
            if entry.is_dir() {
                std::fs::create_dir_all(&out_path)?;
            } else {
                if let Some(parent) = out_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out_file = File::create(&out_path)?;
                std::io::copy(&mut entry, &mut out_file)?;
            }
        }
        Ok(())
    })();

    if let Err(e) = extract_res {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    let target_dir = saves_dir.join(folder);
    let rollback_dir = saves_dir.join(format!(".restore_old_{}", chrono::Utc::now().timestamp_millis()));
    let had_target = target_dir.exists();
    if had_target {
        if let Err(e) = std::fs::rename(&target_dir, &rollback_dir) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e.into());
        }
    }

    if let Err(e) = std::fs::rename(&staging, &target_dir) {
        if had_target && rollback_dir.exists() {
            let _ = std::fs::rename(&rollback_dir, &target_dir);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e.into());
    }

    if had_target && rollback_dir.exists() {
        let _ = std::fs::remove_dir_all(&rollback_dir);
    }
    Ok(())
}

pub fn delete_world_save(game_dir: &Path, world_folder: &str) -> Result<(), LauncherError> {
    let folder = validate_single_segment(world_folder)?;
    let target = game_dir.join("saves").join(folder);
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    Ok(())
}

pub fn delete_save_backup(
    game_dir: &Path,
    world_folder: &str,
    backup_file_name: &str,
) -> Result<(), LauncherError> {
    let folder = validate_single_segment(world_folder)?;
    let backup_name = validate_single_segment(backup_file_name)?;
    let target = backups_dir_for_world(game_dir, folder).join(backup_name);
    if target.exists() {
        std::fs::remove_file(&target)?;
    }
    Ok(())
}

fn screenshot_mime(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".png") {
        Some("image/png")
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        Some("image/jpeg")
    } else if lower.ends_with(".webp") {
        Some("image/webp")
    } else {
        None
    }
}

pub fn list_instance_screenshots(game_dir: &Path) -> Result<Vec<ScreenshotEntry>, LauncherError> {
    let shots_dir = game_dir.join("screenshots");
    if !shots_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&shots_dir)? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if screenshot_mime(&file_name).is_none() {
            continue;
        }
        let meta = entry.metadata()?;
        out.push(ScreenshotEntry {
            file_name,
            file_path: path.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            created_at: system_time_to_secs(meta.modified()),
        });
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.file_name.cmp(&a.file_name)));
    Ok(out)
}

pub fn read_instance_screenshot(game_dir: &Path, file_name: &str) -> Result<String, LauncherError> {
    let safe = validate_single_segment(file_name)?;
    let mime = screenshot_mime(safe)
        .ok_or_else(|| LauncherError::InvalidInput(format!("不支持的截图格式: {safe}")))?;
    let path = game_dir.join("screenshots").join(safe);
    let meta = std::fs::metadata(&path)
        .map_err(|_| LauncherError::InvalidInput(format!("截图文件不存在: {safe}")))?;
    if !meta.is_file() || meta.len() as usize > MAX_SCREENSHOT_BYTES {
        return Err(LauncherError::InvalidInput("截图文件过大或无效".into()));
    }
    let bytes = std::fs::read(&path)?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

pub fn delete_instance_screenshot(game_dir: &Path, file_name: &str) -> Result<(), LauncherError> {
    let safe = validate_single_segment(file_name)?;
    let path = game_dir.join("screenshots").join(safe);
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn backup_list_and_restore_world_save_round_trip() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        let world_dir = game_dir.join("saves").join("SurvivalWorld");
        std::fs::create_dir_all(world_dir.join("region")).unwrap();
        std::fs::write(world_dir.join("level.dat"), b"level-v1").unwrap();
        std::fs::write(world_dir.join("session.lock"), b"locked").unwrap();
        std::fs::write(world_dir.join("region").join("r.0.0.mca"), b"chunkdata").unwrap();

        let saves = list_world_saves(game_dir).unwrap();
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].folder_name, "SurvivalWorld");
        assert_eq!(saves[0].backup_count, 0);

        let backup = backup_world_save(game_dir, "SurvivalWorld").unwrap();
        assert!(backup.file_name.ends_with(".zip"));

        // Verify session.lock was excluded from backup zip
        let zip_file = File::open(&backup.file_path).unwrap();
        let mut archive = ZipArchive::new(zip_file).unwrap();
        let names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().to_string())
            .collect();
        assert!(names.iter().any(|n| n == "level.dat"));
        assert!(!names.iter().any(|n| n.contains("session.lock")));

        // Corrupt world and restore from backup
        std::fs::write(world_dir.join("level.dat"), b"corrupted").unwrap();
        std::fs::write(world_dir.join("extra.tmp"), b"junk").unwrap();

        restore_world_save_backup(game_dir, "SurvivalWorld", &backup.file_name).unwrap();
        assert_eq!(std::fs::read(world_dir.join("level.dat")).unwrap(), b"level-v1");
        assert!(!world_dir.join("extra.tmp").exists());
        assert_eq!(
            std::fs::read(world_dir.join("region").join("r.0.0.mca")).unwrap(),
            b"chunkdata"
        );
    }

    #[test]
    fn restore_rejects_zip_slip_entries() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        let backup_dir = backups_dir_for_world(game_dir, "WorldA");
        std::fs::create_dir_all(&backup_dir).unwrap();
        let bad_zip = backup_dir.join("evil.zip");
        {
            let f = File::create(&bad_zip).unwrap();
            let mut zw = ZipWriter::new(f);
            zw.start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        let err = restore_world_save_backup(game_dir, "WorldA", "evil.zip").unwrap_err();
        assert!(err.to_string().contains("非法路径"));
    }

    #[test]
    fn screenshots_list_read_and_rejects_traversal() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path();
        let shots_dir = game_dir.join("screenshots");
        std::fs::create_dir_all(&shots_dir).unwrap();
        std::fs::write(shots_dir.join("2026-12-28_1.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(shots_dir.join("notes.txt"), b"ignore").unwrap();

        let list = list_instance_screenshots(game_dir).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].file_name, "2026-12-28_1.png");

        let data_url = read_instance_screenshot(game_dir, "2026-12-28_1.png").unwrap();
        assert!(data_url.starts_with("data:image/png;base64,"));

        assert!(read_instance_screenshot(game_dir, "../secret.png").is_err());
        delete_instance_screenshot(game_dir, "2026-12-28_1.png").unwrap();
        assert!(list_instance_screenshots(game_dir).unwrap().is_empty());
    }
}
