use crate::commands::AppState;
use crate::config::models::AppConfig;
use crate::error::LauncherError;
use chrono::Utc;
use std::path::Path;
use tauri::State;

#[tauri::command]
pub fn import_theme_wallpaper(
    state: State<'_, AppState>,
    source_path: String,
) -> Result<AppConfig, LauncherError> {
    let src = Path::new(&source_path);
    if !src.exists() {
        return Err(LauncherError::InvalidInput("所选壁纸文件不存在".into()));
    }
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp"))
        .ok_or_else(|| {
            LauncherError::InvalidInput("仅支持 PNG / JPG / WEBP / BMP 格式图片".into())
        })?;

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let themes_dir = cfg_mgr.app_data_dir().join("themes");
    std::fs::create_dir_all(&themes_dir)?;

    let file_name = format!("wallpaper-{}.{ext}", Utc::now().timestamp_millis());
    let dest = themes_dir.join(file_name);
    std::fs::copy(src, &dest)?;

    let mut cfg = cfg_mgr.get();
    // Clean up old copied wallpaper if inside our themes dir
    if let Some(old) = &cfg.theme.background_image {
        let old_p = Path::new(old);
        if old_p.starts_with(&themes_dir) && old_p.exists() {
            let _ = std::fs::remove_file(old_p);
        }
    }
    cfg.theme.background_image = Some(dest.to_string_lossy().to_string());
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn clear_theme_wallpaper(state: State<'_, AppState>) -> Result<AppConfig, LauncherError> {
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let themes_dir = cfg_mgr.app_data_dir().join("themes");
    let mut cfg = cfg_mgr.get();
    if let Some(old) = cfg.theme.background_image.take() {
        let old_p = Path::new(&old);
        if old_p.starts_with(&themes_dir) && old_p.exists() {
            let _ = std::fs::remove_file(old_p);
        }
    }
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}
