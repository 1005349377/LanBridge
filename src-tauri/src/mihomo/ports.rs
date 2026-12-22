//! 端口冲突检查（真实 bind 探测，仅针对 `127.0.0.1`）。

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};

use crate::models::mihomo::{MihomoPorts, PortCheckItem, PortCheckReport, PortRole};

/// 检查 `ports` 中全部端口在 `127.0.0.1` 上的可用性。
///
/// 说明：
/// - 通过实际调用 `TcpListener::bind` 判断，绑定成功后立即释放；
/// - 这是启动前的提示性检查，不能完全避免检查与真正启动之间的竞争（TOCTOU），
///   进程启动阶段仍需处理绑定失败；
/// - 重复端口配置（例如 HTTP 与 Mixed 相同）会直接被标记为不可用。
pub fn check_ports(ports: &MihomoPorts) -> PortCheckReport {
    let entries: Vec<(PortRole, u16)> = ports
        .entries()
        .into_iter()
        .map(|role| (role, ports.port_of(role)))
        .collect();

    let mut counts: HashMap<u16, usize> = HashMap::new();
    for (_, port) in &entries {
        *counts.entry(*port).or_insert(0) += 1;
    }

    let items = entries
        .into_iter()
        .map(|(role, port)| check_single(role, port, counts.get(&port).copied().unwrap_or(0)))
        .collect::<Vec<_>>();

    let all_available = items.iter().all(|item| item.available);

    PortCheckReport {
        all_available,
        items,
    }
}

fn check_single(role: PortRole, port: u16, duplicate_count: usize) -> PortCheckItem {
    if port == 0 {
        return PortCheckItem {
            role,
            port,
            available: false,
            message: Some("端口号无效（0 不能作为服务端口）".into()),
        };
    }

    if duplicate_count > 1 {
        return PortCheckItem {
            role,
            port,
            available: false,
            message: Some(format!("端口 {port} 在当前配置中被多个角色重复使用")),
        };
    }

    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    match TcpListener::bind(addr) {
        Ok(listener) => {
            drop(listener);
            PortCheckItem {
                role,
                port,
                available: true,
                message: None,
            }
        }
        Err(err) if err.kind() == ErrorKind::AddrInUse => PortCheckItem {
            role,
            port,
            available: false,
            message: Some(format!("端口 {port} 已被其他程序占用")),
        },
        Err(err) if err.kind() == ErrorKind::PermissionDenied => PortCheckItem {
            role,
            port,
            available: false,
            message: Some(format!("端口 {port} 无权限监听（可能被系统保留或被安全软件阻止）")),
        },
        Err(err) => PortCheckItem {
            role,
            port,
            available: false,
            message: Some(format!("端口 {port} 无法监听：{err}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_occupied_port_with_readable_reason() {
        // 占用一个临时端口，再把它放进配置中检查
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).expect("绑定临时端口失败");
        let busy_port = listener.local_addr().unwrap().port();

        let ports = MihomoPorts {
            mixed: busy_port,
            ..MihomoPorts::default()
        };
        let report = check_ports(&ports);

        let item = report
            .items
            .iter()
            .find(|item| item.role == PortRole::Mixed)
            .expect("应包含 mixed 项");
        assert!(!item.available);
        assert!(!report.all_available);
        assert!(item.message.as_deref().unwrap_or("").contains("占用"));
        drop(listener);
    }

    #[test]
    fn flags_duplicate_ports() {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).expect("绑定临时端口失败");
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let ports = MihomoPorts {
            http: port,
            mixed: port,
            ..MihomoPorts::default()
        };
        let report = check_ports(&ports);

        for role in [PortRole::Http, PortRole::Mixed] {
            let item = report.items.iter().find(|item| item.role == role).unwrap();
            assert!(!item.available);
            assert!(item.message.as_deref().unwrap_or("").contains("重复"));
        }
    }

    #[test]
    fn flags_zero_port() {
        let ports = MihomoPorts {
            socks: 0,
            ..MihomoPorts::default()
        };
        let report = check_ports(&ports);
        let item = report.items.iter().find(|item| item.role == PortRole::Socks).unwrap();
        assert!(!item.available);
    }

    #[test]
    fn reports_free_ephemeral_ports_available() {
        // 取 4 个当前空闲的临时端口，释放后立即检查
        let mut chosen = Vec::new();
        let mut listeners = Vec::new();
        for _ in 0..4 {
            let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
            chosen.push(listener.local_addr().unwrap().port());
            listeners.push(listener);
        }
        drop(listeners);

        let ports = MihomoPorts {
            http: chosen[0],
            socks: chosen[1],
            mixed: chosen[2],
            controller: chosen[3],
        };
        let report = check_ports(&ports);
        assert!(report.all_available, "意外不可用：{:?}", report.items);
    }
}
