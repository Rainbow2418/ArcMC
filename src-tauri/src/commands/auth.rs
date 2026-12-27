use crate::auth::microsoft::{
    login_with_auth_code_pkce, poll_device_code_and_login, start_device_code, DeviceCodePrompt,
};
use crate::auth::offline::create_offline_account;
use crate::auth::skin::{resolve_account_skin, AccountSkinProfile};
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
