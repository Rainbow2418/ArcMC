use crate::config::models::ProxyMode;
use serde::Serialize;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

const SYSTEM_PROXY_CACHE_TTL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyRuntimeConfig {
    pub mode: ProxyMode,
    pub custom_url: String,
}

impl Default for ProxyRuntimeConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            custom_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxySnapshot {
    pub enabled: bool,
    pub server: Option<String>,
    pub override_list: Option<String>,
}

pub fn read_windows_system_proxy() -> SystemProxySnapshot {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        else {
            return SystemProxySnapshot::default();
        };
        let enabled = key.get_value::<u32, _>("ProxyEnable").unwrap_or(0) == 1;
        let server = key
            .get_value::<String, _>("ProxyServer")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let override_list = key
            .get_value::<String, _>("ProxyOverride")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        SystemProxySnapshot {
            enabled: enabled && server.is_some(),
            server,
            override_list,
        }
    }
    #[cfg(not(windows))]
    {
        SystemProxySnapshot::default()
    }
}

pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost")
        || h == "::1"
        || h == "127.0.0.1"
        || h.starts_with("127.")
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p_parts: Vec<&str> = pattern.split('*').collect();
    if p_parts.len() == 1 {
        return text == pattern;
    }
    let mut rest = text;
    if !p_parts[0].is_empty() {
        let Some(after) = rest.strip_prefix(p_parts[0]) else {
            return false;
        };
        rest = after;
    }
    let last_idx = p_parts.len() - 1;
    for part in &p_parts[1..last_idx] {
        if part.is_empty() {
            continue;
        }
        let Some(pos) = rest.find(part) else {
            return false;
        };
        rest = &rest[pos + part.len()..];
    }
    let tail = p_parts[last_idx];
    if tail.is_empty() {
        true
    } else {
        rest.ends_with(tail)
    }
}

pub fn matches_override_list(host: &str, override_list: &str) -> bool {
    let host_lc = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if host_lc.is_empty() {
        return false;
    }
    for raw_rule in override_list.split([';', ',']) {
        let rule = raw_rule.trim().to_ascii_lowercase();
        if rule.is_empty() {
            continue;
        }
        if rule == "<local>" {
            if !host_lc.contains('.') {
                return true;
            }
            continue;
        }
        let rule_host = rule
            .split("://")
            .last()
            .unwrap_or(&rule)
            .split(':')
            .next()
            .unwrap_or(&rule)
            .trim();
        if rule_host.is_empty() {
            continue;
        }
        if wildcard_match(rule_host, &host_lc) {
            return true;
        }
    }
    false
}

fn normalize_http_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let parsed = url::Url::parse(&candidate).ok()?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    parsed.host_str()?;
    Some(candidate)
}

pub fn parse_proxy_server_for_scheme(raw: &str, target_scheme: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains('=') {
        return normalize_http_proxy_url(trimmed);
    }

    let mut http_proxy: Option<String> = None;
    let mut https_proxy: Option<String> = None;
    for part in trimmed.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        let proto = k.trim().to_ascii_lowercase();
        if proto == "http" {
            http_proxy = normalize_http_proxy_url(v);
        } else if proto == "https" {
            https_proxy = normalize_http_proxy_url(v);
        }
    }

    if target_scheme.eq_ignore_ascii_case("https") {
        https_proxy.or(http_proxy)
    } else {
        http_proxy.or(https_proxy)
    }
}

fn read_env_proxy(target_scheme: &str, host: &str) -> Option<url::Url> {
    if let Ok(no_proxy) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
        if matches_override_list(host, &no_proxy) {
            return None;
        }
    }
    let vars: &[&str] = if target_scheme.eq_ignore_ascii_case("https") {
        &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"]
    } else {
        &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
    };
    for name in vars {
        if let Ok(val) = std::env::var(name) {
            if let Some(norm) = normalize_http_proxy_url(&val) {
                if let Ok(parsed) = url::Url::parse(&norm) {
                    return Some(parsed);
                }
            }
        }
    }
    None
}

pub fn resolve_proxy_url(
    target: &url::Url,
    runtime: &ProxyRuntimeConfig,
    system: &SystemProxySnapshot,
) -> Option<url::Url> {
    let host = target.host_str()?;
    if is_loopback_host(host) {
        return None;
    }
    match runtime.mode {
        ProxyMode::Direct => None,
        ProxyMode::Manual => {
            let norm = normalize_http_proxy_url(&runtime.custom_url)?;
            url::Url::parse(&norm).ok()
        }
        ProxyMode::System => {
            if system.enabled {
                if let Some(ref ov) = system.override_list {
                    if matches_override_list(host, ov) {
                        return None;
                    }
                }
                if let Some(ref srv) = system.server {
                    if let Some(norm) = parse_proxy_server_for_scheme(srv, target.scheme()) {
                        if let Ok(parsed) = url::Url::parse(&norm) {
                            return Some(parsed);
                        }
                    }
                }
            }
            read_env_proxy(target.scheme(), host)
        }
    }
}

pub fn build_dynamic_proxy(runtime: Arc<RwLock<ProxyRuntimeConfig>>) -> reqwest::Proxy {
    let sys_cache: Arc<Mutex<(Instant, SystemProxySnapshot)>> = Arc::new(Mutex::new((
        Instant::now() - SYSTEM_PROXY_CACHE_TTL - Duration::from_secs(1),
        SystemProxySnapshot::default(),
    )));

    reqwest::Proxy::custom(move |target| {
        let rt = runtime
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();

        let sys = if rt.mode == ProxyMode::System {
            if let Ok(mut guard) = sys_cache.lock() {
                if guard.0.elapsed() >= SYSTEM_PROXY_CACHE_TTL {
                    guard.1 = read_windows_system_proxy();
                    guard.0 = Instant::now();
                }
                guard.1.clone()
            } else {
                read_windows_system_proxy()
            }
        } else {
            SystemProxySnapshot::default()
        };

        resolve_proxy_url(target, &rt, &sys)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_and_per_scheme_windows_proxy_strings() {
        assert_eq!(
            parse_proxy_server_for_scheme("127.0.0.1:7897", "https").as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(
            parse_proxy_server_for_scheme("http=127.0.0.1:7890;https=127.0.0.1:7891;socks=127.0.0.1:7892", "https")
                .as_deref(),
            Some("http://127.0.0.1:7891")
        );
        assert_eq!(
            parse_proxy_server_for_scheme("http=127.0.0.1:7890;socks=127.0.0.1:7892", "https")
                .as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(parse_proxy_server_for_scheme("socks=127.0.0.1:7892", "https"), None);
    }

    #[test]
    fn bypasses_loopback_and_windows_override_wildcards() {
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("::1"));
        assert!(!is_loopback_host("github.com"));

        let ov = "localhost;127.*;192.168.*;*.local;<local>";
        assert!(matches_override_list("192.168.1.10", ov));
        assert!(matches_override_list("nas.local", ov));
        assert!(matches_override_list("intranet", ov));
        assert!(!matches_override_list("github.com", ov));
    }

    #[test]
    fn respects_system_manual_and_direct_proxy_modes() {
        let gh = url::Url::parse("https://github.com/Rainbow2418/ArcMC/releases/latest").unwrap();
        let local = url::Url::parse("http://127.0.0.1:8080/state").unwrap();
        let lan = url::Url::parse("http://192.168.1.50:8080/api").unwrap();

        let sys = SystemProxySnapshot {
            enabled: true,
            server: Some("127.0.0.1:7897".into()),
            override_list: Some("192.168.*;<local>".into()),
        };

        let sys_rt = ProxyRuntimeConfig {
            mode: ProxyMode::System,
            custom_url: String::new(),
        };
        assert_eq!(
            resolve_proxy_url(&gh, &sys_rt, &sys).map(|u| u.to_string()),
            Some("http://127.0.0.1:7897/".to_string())
        );
        assert_eq!(resolve_proxy_url(&local, &sys_rt, &sys), None);
        assert_eq!(resolve_proxy_url(&lan, &sys_rt, &sys), None);

        let manual_rt = ProxyRuntimeConfig {
            mode: ProxyMode::Manual,
            custom_url: "127.0.0.1:10809".into(),
        };
        assert_eq!(
            resolve_proxy_url(&gh, &manual_rt, &SystemProxySnapshot::default()).map(|u| u.to_string()),
            Some("http://127.0.0.1:10809/".to_string())
        );
        assert_eq!(resolve_proxy_url(&local, &manual_rt, &sys), None);

        let direct_rt = ProxyRuntimeConfig {
            mode: ProxyMode::Direct,
            custom_url: "127.0.0.1:10809".into(),
        };
        assert_eq!(resolve_proxy_url(&gh, &direct_rt, &sys), None);
    }
}
