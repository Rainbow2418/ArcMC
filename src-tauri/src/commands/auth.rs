use crate::auth::microsoft::{
    login_with_auth_code_pkce, poll_device_code_and_login, start_device_code, DeviceCodePrompt,
};
use crate::auth::offline::create_offline_account;
use crate::auth::skin::{
    fetch_mojang_skin_by_username, resolve_account_skin, validate_minecraft_skin_png,
    AccountSkinProfile,
};
use crate::auth::yggdrasil::{
    authenticate, bind_profile, discover_api_root, format_uuid_hyphenated, YggdrasilAuthResult,
    YggdrasilDiscovery, YggdrasilProfile,
};
use crate::commands::AppState;
use crate::config::models::{AccountKind, AccountMeta, AppConfig};
use crate::config::secrets::{AccountSecret, YggdrasilTokens};
use crate::error::LauncherError;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

fn upsert_account(cfg: &mut AppConfig, account: AccountMeta) {
    if let Some(existing) = cfg.accounts.iter_mut().find(|a| a.id == account.id) {
        *existing = account.clone();
    } else {
        cfg.accounts.push(account.clone());
    }
    cfg.active_account_id = Some(account.id);
}

#[tauri::command]
pub fn add_offline_account(
    state: State<'_, AppState>,
    username: String,
) -> Result<AppConfig, LauncherError> {
    let account = create_offline_account(&username)?;
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    upsert_account(&mut cfg, account);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub async fn discover_yggdrasil(
    state: State<'_, AppState>,
    url: String,
) -> Result<YggdrasilDiscovery, LauncherError> {
    let disc = discover_api_root(&state.client, &url).await?;
    if let Ok(mut map) = state.yggdrasil_prefetched.lock() {
        map.insert(disc.api_root.clone(), disc.prefetched_base64.clone());
    }
    Ok(disc)
}

#[tauri::command]
pub async fn authenticate_yggdrasil(
    state: State<'_, AppState>,
    api_root: String,
    username: String,
    password: String,
) -> Result<YggdrasilAuthResult, LauncherError> {
    authenticate(&state.client, &api_root, &username, &password).await
}

#[tauri::command]
pub async fn save_yggdrasil_account(
    state: State<'_, AppState>,
    api_root: String,
    server_name: String,
    prefetched_base64: Option<String>,
    profile: YggdrasilProfile,
    access_token: String,
    client_token: String,
    needs_profile_bind: Option<bool>,
) -> Result<AppConfig, LauncherError> {
    let clean_api = api_root.trim_end_matches('/').to_string();
    let tokens = if needs_profile_bind.unwrap_or(false) {
        bind_profile(
            &state.client,
            &clean_api,
            &YggdrasilTokens {
                access_token,
                client_token,
            },
            &profile,
        )
        .await?
    } else {
        YggdrasilTokens {
            access_token,
            client_token,
        }
    };

    let uuid = format_uuid_hyphenated(&profile.id);
    let account_id = format!("yggdrasil:{}:{}", clean_api, uuid);

    if let Some(b64) = prefetched_base64 {
        if let Ok(mut map) = state.yggdrasil_prefetched.lock() {
            map.insert(clean_api.clone(), b64);
        }
    }

    {
        let mut secrets = state
            .secrets
            .lock()
            .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
        secrets.set(account_id.clone(), AccountSecret::Yggdrasil(tokens))?;
    }

    let account = AccountMeta {
        id: account_id,
        kind: AccountKind::Yggdrasil,
        username: profile.name,
        uuid,
        avatar_url: None,
        yggdrasil_api_url: Some(clean_api),
        yggdrasil_server_name: Some(server_name),
        custom_skin_path: None,
        custom_skin_slim: None,
    };

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    upsert_account(&mut cfg, account);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub async fn start_microsoft_device_code(
    state: State<'_, AppState>,
) -> Result<DeviceCodePrompt, LauncherError> {
    let client_id = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        cfg.get().microsoft.client_id
    };
    start_device_code(&state.client, &client_id).await
}

#[tauri::command]
pub async fn complete_microsoft_device_code(
    state: State<'_, AppState>,
    prompt: DeviceCodePrompt,
) -> Result<AppConfig, LauncherError> {
    let client_id = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        cfg.get().microsoft.client_id
    };
    let (account, tokens) = poll_device_code_and_login(&state.client, &client_id, &prompt).await?;

    {
        let mut secrets = state
            .secrets
            .lock()
            .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
        secrets.set(account.id.clone(), AccountSecret::Microsoft(tokens))?;
    }

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    upsert_account(&mut cfg, account);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub async fn login_microsoft_auth_code(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, LauncherError> {
    let (client_id, redirect_uri) = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        let ms = cfg.get().microsoft;
        (ms.client_id, ms.redirect_uri)
    };
    let (account, tokens) = login_with_auth_code_pkce(
        &state.client,
        &client_id,
        Some(&redirect_uri),
        |url| {
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|e| LauncherError::Auth(format!("打开系统浏览器失败: {e}")))
        },
    )
    .await?;

    {
        let mut secrets = state
            .secrets
            .lock()
            .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
        secrets.set(account.id.clone(), AccountSecret::Microsoft(tokens))?;
    }

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    upsert_account(&mut cfg, account);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn set_active_account(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<AppConfig, LauncherError> {
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    if !cfg.accounts.iter().any(|a| a.id == account_id) {
        return Err(LauncherError::InvalidInput("目标账号不存在".into()));
    }
    cfg.active_account_id = Some(account_id);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn delete_account(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<AppConfig, LauncherError> {
    {
        let mut secrets = state
            .secrets
            .lock()
            .map_err(|_| LauncherError::Internal("凭据锁异常".into()))?;
        let _ = secrets.remove(&account_id);
    }

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    if let Some(removed) = cfg.accounts.iter().find(|a| a.id == account_id) {
        if let Some(ref skin_file) = removed.custom_skin_path {
            if let Ok(safe) = crate::content::saves::validate_single_segment(skin_file) {
                let p = cfg_mgr.app_data_dir().join("cache").join("skins").join("custom").join(safe);
                let _ = std::fs::remove_file(p);
            }
        }
    }
    cfg.accounts.retain(|a| a.id != account_id);
    if cfg.active_account_id.as_deref() == Some(&account_id) {
        cfg.active_account_id = cfg.accounts.first().map(|a| a.id.clone());
    }
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub async fn fetch_account_skin(
    state: State<'_, AppState>,
    account_id: String,
    force_refresh: Option<bool>,
) -> Result<AccountSkinProfile, LauncherError> {
    let (account, cache_dir) = {
        let cfg_mgr = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        let cfg = cfg_mgr.get();
        let acc = cfg
            .accounts
            .into_iter()
            .find(|a| a.id == account_id)
            .ok_or_else(|| LauncherError::InvalidInput("目标账号不存在".into()))?;
        let dir = cfg_mgr.app_data_dir().join("cache").join("skins");
        (acc, dir)
    };

    resolve_account_skin(
        &state.client,
        &cache_dir,
        &account,
        force_refresh.unwrap_or(false),
    )
    .await
}

fn sanitize_skin_filename(account_id: &str) -> String {
    let clean: String = account_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    format!("{clean}.png")
}

#[tauri::command]
pub fn set_offline_account_skin_file(
    state: State<'_, AppState>,
    account_id: String,
    file_path: String,
    slim: Option<bool>,
) -> Result<AppConfig, LauncherError> {
    let bytes = std::fs::read(&file_path)
        .map_err(|e| LauncherError::InvalidInput(format!("无法读取皮肤文件: {e}")))?;
    validate_minecraft_skin_png(&bytes)?;

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    let acc = cfg
        .accounts
        .iter_mut()
        .find(|a| a.id == account_id)
        .ok_or_else(|| LauncherError::InvalidInput("目标账号不存在".into()))?;
    if acc.kind != crate::config::models::AccountKind::Offline {
        return Err(LauncherError::InvalidInput("仅离线账号支持本地自定义皮肤".into()));
    }

    let custom_dir = cfg_mgr.app_data_dir().join("cache").join("skins").join("custom");
    std::fs::create_dir_all(&custom_dir)?;
    let dest_name = sanitize_skin_filename(&account_id);
    std::fs::write(custom_dir.join(&dest_name), &bytes)?;

    acc.custom_skin_path = Some(dest_name);
    if let Some(s) = slim {
        acc.custom_skin_slim = Some(s);
    }
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub async fn import_offline_skin_from_username(
    state: State<'_, AppState>,
    account_id: String,
    mojang_username: String,
) -> Result<AppConfig, LauncherError> {
    {
        let cfg_mgr = state
            .config
            .lock()
            .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
        let cfg = cfg_mgr.get();
        let acc = cfg
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .ok_or_else(|| LauncherError::InvalidInput("目标账号不存在".into()))?;
        if acc.kind != crate::config::models::AccountKind::Offline {
            return Err(LauncherError::InvalidInput("仅离线账号支持导入皮肤".into()));
        }
    }

    let (bytes, slim) = fetch_mojang_skin_by_username(&state.client, &mojang_username).await?;

    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    let acc = cfg
        .accounts
        .iter_mut()
        .find(|a| a.id == account_id)
        .ok_or_else(|| LauncherError::InvalidInput("目标账号不存在".into()))?;

    let custom_dir = cfg_mgr.app_data_dir().join("cache").join("skins").join("custom");
    std::fs::create_dir_all(&custom_dir)?;
    let dest_name = sanitize_skin_filename(&account_id);
    std::fs::write(custom_dir.join(&dest_name), &bytes)?;

    acc.custom_skin_path = Some(dest_name);
    acc.custom_skin_slim = Some(slim);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn set_offline_account_skin_model(
    state: State<'_, AppState>,
    account_id: String,
    slim: bool,
) -> Result<AppConfig, LauncherError> {
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    let acc = cfg
        .accounts
        .iter_mut()
        .find(|a| a.id == account_id)
        .ok_or_else(|| LauncherError::InvalidInput("目标账号不存在".into()))?;
    if acc.kind != crate::config::models::AccountKind::Offline {
        return Err(LauncherError::InvalidInput("仅离线账号支持切换皮肤模型".into()));
    }
    acc.custom_skin_slim = Some(slim);
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}

#[tauri::command]
pub fn clear_offline_account_skin(
    state: State<'_, AppState>,
    account_id: String,
) -> Result<AppConfig, LauncherError> {
    let mut cfg_mgr = state
        .config
        .lock()
        .map_err(|_| LauncherError::Internal("配置锁异常".into()))?;
    let mut cfg = cfg_mgr.get();
    let custom_dir = cfg_mgr.app_data_dir().join("cache").join("skins").join("custom");
    let acc = cfg
        .accounts
        .iter_mut()
        .find(|a| a.id == account_id)
        .ok_or_else(|| LauncherError::InvalidInput("目标账号不存在".into()))?;
    if let Some(ref skin_file) = acc.custom_skin_path {
        if let Ok(safe) = crate::content::saves::validate_single_segment(skin_file) {
            let _ = std::fs::remove_file(custom_dir.join(safe));
        }
    }
    acc.custom_skin_path = None;
    acc.custom_skin_slim = None;
    cfg_mgr.save(cfg.clone())?;
    Ok(cfg)
}
