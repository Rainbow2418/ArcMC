use crate::error::LauncherError;
use serde::{Deserialize, Serialize};
use std::io;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerPingResult {
    pub address: String,
    pub online: bool,
    pub latency_ms: Option<u64>,
    pub players_online: Option<u64>,
    pub players_max: Option<u64>,
    pub version_name: Option<String>,
    pub motd: String,
    pub favicon: Option<String>,
    pub error: Option<String>,
}

pub fn parse_server_address(input: &str) -> Result<(String, u16), LauncherError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(LauncherError::InvalidInput("服务器地址不能为空".into()));
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err(LauncherError::InvalidInput("服务器地址不能包含空格".into()));
    }

    if let Some(rest) = trimmed.strip_prefix('[') {
        let Some(end) = rest.find(']') else {
            return Err(LauncherError::InvalidInput("IPv6 地址格式无效".into()));
        };
        let host = &rest[..end];
        if host.is_empty() {
            return Err(LauncherError::InvalidInput("服务器主机名不能为空".into()));
        }
        let after = &rest[end + 1..];
        let port = if after.is_empty() {
            25565
        } else if let Some(p_str) = after.strip_prefix(':') {
            let p: u16 = p_str
                .parse()
                .map_err(|_| LauncherError::InvalidInput("服务器端口号无效".into()))?;
            if p == 0 {
                return Err(LauncherError::InvalidInput("服务器端口号不能为 0".into()));
            }
            p
        } else {
            return Err(LauncherError::InvalidInput("服务器地址格式无效".into()));
        };
        return Ok((host.to_string(), port));
    }

    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return Err(LauncherError::InvalidInput(
                "IPv6 地址请使用 [host]:port 格式".into(),
            ));
        }
        let port: u16 = port_str
            .parse()
            .map_err(|_| LauncherError::InvalidInput("服务器端口号无效".into()))?;
        if port == 0 {
            return Err(LauncherError::InvalidInput("服务器端口号不能为 0".into()));
        }
        return Ok((host.to_string(), port));
    }

    Ok((trimmed.to_string(), 25565))
}

fn strip_mc_formatting(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
            continue;
        }
        out.push(c);
    }
    out
}

fn collect_motd_parts(val: &serde_json::Value, out: &mut String) {
    match val {
        serde_json::Value::String(s) => out.push_str(s),
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(t)) = map.get("text") {
                out.push_str(t);
            }
            if let Some(serde_json::Value::Array(arr)) = map.get("extra") {
                for item in arr {
                    collect_motd_parts(item, out);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_motd_parts(item, out);
            }
        }
        _ => {}
    }
}

pub fn extract_motd_text(val: &serde_json::Value) -> String {
    let mut raw = String::new();
    collect_motd_parts(val, &mut raw);
    strip_mc_formatting(&raw).trim().to_string()
}

fn encode_varint(mut val: i32, out: &mut Vec<u8>) {
    let mut u = val as u32;
    loop {
        let byte = (u & 0x7F) as u8;
        u >>= 7;
        if u == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    let _ = &mut val;
}

fn encode_mc_string(s: &str, out: &mut Vec<u8>) {
    let bytes = s.as_bytes();
    encode_varint(bytes.len() as i32, out);
    out.extend_from_slice(bytes);
}

fn wrap_packet(payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(5 + payload.len());
    encode_varint(payload.len() as i32, &mut pkt);
    pkt.extend_from_slice(payload);
    pkt
}

async fn read_varint<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<i32> {
    let mut num_read = 0u8;
    let mut result = 0i32;
    loop {
        let byte = reader.read_u8().await?;
        let val = (byte & 0x7F) as i32;
        result |= val << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "VarInt too big"));
        }
        if (byte & 0x80) == 0 {
            break;
        }
    }
    Ok(result)
}

async fn read_packet<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Vec<u8>> {
    let len = read_varint(reader).await?;
    if len <= 0 || len > 2 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid packet length",
        ));
    }
    let mut buf = vec![0u8; len as usize];
    reader.read_exact(&mut buf).await?;
    Ok(buf)
}

fn read_varint_slice(buf: &[u8]) -> io::Result<(i32, usize)> {
    let mut num_read = 0usize;
    let mut result = 0i32;
    loop {
        let byte = *buf
            .get(num_read)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "EOF reading VarInt"))?;
        let val = (byte & 0x7F) as i32;
        result |= val << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "VarInt too big"));
        }
        if (byte & 0x80) == 0 {
            break;
        }
    }
    Ok((result, num_read))
}

async fn ping_inner(address: &str, host: &str, port: u16) -> Result<ServerPingResult, String> {
    let started = Instant::now();
    let mut stream = TcpStream::connect((host, port))
        .await
        .map_err(|e| format!("无法连接服务器: {e}"))?;

    // Handshake packet (id = 0x00)
    let mut hs_payload = Vec::new();
    encode_varint(0x00, &mut hs_payload);
    encode_varint(765, &mut hs_payload);
    encode_mc_string(host, &mut hs_payload);
    hs_payload.extend_from_slice(&port.to_be_bytes());
    encode_varint(1, &mut hs_payload); // Next state = Status
    let hs_pkt = wrap_packet(&hs_payload);

    // Status Request packet (id = 0x00)
    let status_req = wrap_packet(&[0x00]);

    stream
        .write_all(&hs_pkt)
        .await
        .map_err(|e| format!("发送握手失败: {e}"))?;
    stream
        .write_all(&status_req)
        .await
        .map_err(|e| format!("发送状态请求失败: {e}"))?;

    let status_pkt = read_packet(&mut stream)
        .await
        .map_err(|e| format!("读取服务器状态失败: {e}"))?;
    let status_elapsed = started.elapsed().as_millis() as u64;

    let (pkt_id, offset1) = read_varint_slice(&status_pkt).map_err(|e| e.to_string())?;
    if pkt_id != 0x00 {
        return Err(format!("意外的状态响应包 ID: {pkt_id}"));
    }
    let (json_len, offset2) =
        read_varint_slice(&status_pkt[offset1..]).map_err(|e| e.to_string())?;
    let start = offset1 + offset2;
    let end = start + json_len.max(0) as usize;
    if end > status_pkt.len() {
        return Err("状态 JSON 数据不完整".into());
    }
    let json_str =
        std::str::from_utf8(&status_pkt[start..end]).map_err(|_| "状态 JSON 编码无效".to_string())?;
    let val: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("解析状态 JSON 失败: {e}"))?;

    let version_name = val
        .get("version")
        .and_then(|v| v.get("name"))
        .and_then(|n| n.as_str())
        .map(strip_mc_formatting);
    let players_online = val
        .get("players")
        .and_then(|p| p.get("online"))
        .and_then(|n| n.as_u64());
    let players_max = val
        .get("players")
        .and_then(|p| p.get("max"))
        .and_then(|n| n.as_u64());
    let motd = val
        .get("description")
        .map(extract_motd_text)
        .unwrap_or_default();
    let favicon = val
        .get("favicon")
        .and_then(|f| f.as_str())
        .map(str::to_string);

    // Optional Ping/Pong for accurate RTT
    let ping_started = Instant::now();
    let mut ping_payload = vec![0x01];
    ping_payload.extend_from_slice(&123456789i64.to_be_bytes());
    let ping_pkt = wrap_packet(&ping_payload);
    let latency_ms = if stream.write_all(&ping_pkt).await.is_ok() {
        match read_packet(&mut stream).await {
            Ok(pong) if !pong.is_empty() && pong[0] == 0x01 => {
                ping_started.elapsed().as_millis() as u64
            }
            _ => status_elapsed,
        }
    } else {
        status_elapsed
    };

    Ok(ServerPingResult {
        address: address.to_string(),
        online: true,
        latency_ms: Some(latency_ms),
        players_online,
        players_max,
        version_name,
        motd,
        favicon,
        error: None,
    })
}

pub async fn ping_server(address: &str) -> ServerPingResult {
    let trimmed = address.trim().to_string();
    let (host, port) = match parse_server_address(&trimmed) {
        Ok(parsed) => parsed,
        Err(err) => {
            return ServerPingResult {
                address: trimmed,
                online: false,
                latency_ms: None,
                players_online: None,
                players_max: None,
                version_name: None,
                motd: String::new(),
                favicon: None,
                error: Some(err.to_string()),
            };
        }
    };

    match tokio::time::timeout(Duration::from_secs(5), ping_inner(&trimmed, &host, port)).await {
        Ok(Ok(res)) => res,
        Ok(Err(msg)) => ServerPingResult {
            address: trimmed,
            online: false,
            latency_ms: None,
            players_online: None,
            players_max: None,
            version_name: None,
            motd: String::new(),
            favicon: None,
            error: Some(msg),
        },
        Err(_) => ServerPingResult {
            address: trimmed,
            online: false,
            latency_ms: None,
            players_online: None,
            players_max: None,
            version_name: None,
            motd: String::new(),
            favicon: None,
            error: Some("连接超时（5 秒）".into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn parse_server_address_handles_defaults_ports_ipv6_and_invalid() {
        assert_eq!(
            parse_server_address("play.example.com").unwrap(),
            ("play.example.com".to_string(), 25565)
        );
        assert_eq!(
            parse_server_address("mc.example.com:25577").unwrap(),
            ("mc.example.com".to_string(), 25577)
        );
        assert_eq!(
            parse_server_address("[::1]:25566").unwrap(),
            ("::1".to_string(), 25566)
        );
        assert!(parse_server_address("").is_err());
        assert!(parse_server_address("bad host").is_err());
        assert!(parse_server_address("host:0").is_err());
    }

    #[test]
    fn extract_motd_text_strips_formatting_and_joins_extra() {
        let json = serde_json::json!({
            "text": "§aWelcome ",
            "extra": [
                { "text": "§lArcMC " },
                { "text": "Server" }
            ]
        });
        assert_eq!(extract_motd_text(&json), "Welcome ArcMC Server");
        assert_eq!(
            extract_motd_text(&serde_json::json!("§bHello §rWorld")),
            "Hello World"
        );
    }

    #[tokio::test]
    async fn ping_server_against_local_mock_tcp_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _handshake = read_packet(&mut socket).await.unwrap();
            let _status_req = read_packet(&mut socket).await.unwrap();

            let body = serde_json::json!({
                "version": { "name": "§aPaper 1.21.4", "protocol": 769 },
                "players": { "max": 100, "online": 12 },
                "description": { "text": "§eArcMC ", "extra": [{ "text": "Survival" }] },
                "favicon": "data:image/png;base64,AAAA"
            })
            .to_string();

            let mut resp_payload = Vec::new();
            encode_varint(0x00, &mut resp_payload);
            encode_mc_string(&body, &mut resp_payload);
            socket.write_all(&wrap_packet(&resp_payload)).await.unwrap();

            let ping_pkt = read_packet(&mut socket).await.unwrap();
            socket.write_all(&wrap_packet(&ping_pkt)).await.unwrap();
        });

        let res = ping_server(&format!("127.0.0.1:{}", addr.port())).await;
        assert!(res.online);
        assert_eq!(res.players_online, Some(12));
        assert_eq!(res.players_max, Some(100));
        assert_eq!(res.version_name.as_deref(), Some("Paper 1.21.4"));
        assert_eq!(res.motd, "ArcMC Survival");
        assert_eq!(res.favicon.as_deref(), Some("data:image/png;base64,AAAA"));
        assert!(res.latency_ms.is_some());
    }
}
