//! 核心运行状态编排：把进程状态与 Controller API 查询结果合并为面向用户的真实状态。
//!
//! 约定：
//! - 进程未运行时不发起任何 HTTP 请求；
//! - `ready` 仅在「进程存活 + `/version` 成功 + `/configs` 成功」时为 true；
//! - Secret 仅从进程管理器内部获取并交给 `ControllerClient`，不进入返回值；
//! - 失败后复查一次进程状态，避免核心刚好退出时给出误导性提示。

use std::time::{SystemTime, UNIX_EPOCH};

use crate::mihomo::binary::EXPECTED_VERSION;
use crate::mihomo::controller::ControllerClient;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::mihomo::MihomoRuntimeStatus;

/// 查询 Mihomo 核心的真实运行状态。任何失败都通过 `message` 描述，不返回 `Err`。
pub async fn query_runtime(manager: &MihomoProcessManager) -> MihomoRuntimeStatus {
    let status = manager.status();
    let mut snapshot = MihomoRuntimeStatus {
        process_running: status.running,
        ready: false,
        controller_reachable: false,
        pid: if status.running { status.pid } else { None },
        uptime_secs: if status.running { status.uptime_secs } else { None },
        controller_listen: status.controller_listen.clone(),
        version: None,
        meta: None,
        version_matches_expected: None,
        config: None,
        checked_at_ms: now_ms(),
        message: None,
    };

    if !status.running {
        snapshot.message = Some("Mihomo 核心未运行".to_string());
        return snapshot;
    }

    let (listen, secret) = manager.controller_credentials();
    let Some(secret) = secret else {
        snapshot.message =
            Some("Mihomo 核心运行中，但缺少 Controller 访问凭据；请停止后重新启动核心".to_string());
        return snapshot;
    };
    let Some(port) = parse_loopback_port(&listen) else {
        snapshot.message = Some(format!(
            "Controller 监听地址无效（仅允许 127.0.0.1 回环地址）：{listen}"
        ));
        return snapshot;
    };
    let client = match ControllerClient::new(port, secret) {
        Ok(client) => client,
        Err(err) => {
            snapshot.message = Some(err.to_string());
            return snapshot;
        }
    };

    match client.get_version().await {
        Ok(version) => {
            snapshot.controller_reachable = true;
            snapshot.meta = Some(version.meta);
            snapshot.version_matches_expected =
                Some(version.version.trim() == EXPECTED_VERSION);
            snapshot.version = Some(version.version);
            match client.get_configs().await {
                Ok(config) => {
                    snapshot.config = Some(config);
                    snapshot.ready = true;
                }
                Err(err) => snapshot.message = Some(err.to_string()),
            }
        }
        Err(err) => snapshot.message = Some(err.to_string()),
    }

    if !snapshot.ready {
        let latest = manager.status();
        snapshot.process_running = latest.running;
        snapshot.pid = if latest.running { latest.pid } else { None };
        snapshot.uptime_secs = if latest.running { latest.uptime_secs } else { None };
        if !latest.running {
            snapshot.message = Some(match latest.last_exit {
                Some(exit) => format!("Mihomo 核心未运行：{}", exit.message),
                None => "Mihomo 核心未运行".to_string(),
            });
        }
    }

    snapshot
}

/// 仅接受 `127.0.0.1:<port>` 形式的监听地址（端口非 0）。
fn parse_loopback_port(listen: &str) -> Option<u16> {
    let (host, port) = listen.rsplit_once(':')?;
    if host != "127.0.0.1" {
        return None;
    }
    port.parse::<u16>().ok().filter(|port| *port != 0)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_loopback_controller_addresses() {
        assert_eq!(parse_loopback_port("127.0.0.1:9090"), Some(9090));
        assert_eq!(parse_loopback_port("127.0.0.1:1"), Some(1));
        assert_eq!(parse_loopback_port("127.0.0.1:65535"), Some(65535));

        assert_eq!(parse_loopback_port("0.0.0.0:9090"), None);
        assert_eq!(parse_loopback_port("192.168.1.2:9090"), None);
        assert_eq!(parse_loopback_port("localhost:9090"), None);
        assert_eq!(parse_loopback_port("[::1]:9090"), None);
        assert_eq!(parse_loopback_port("127.0.0.1:0"), None);
        assert_eq!(parse_loopback_port("127.0.0.1:70000"), None);
        assert_eq!(parse_loopback_port("127.0.0.1"), None);
        assert_eq!(parse_loopback_port(""), None);
    }
}
