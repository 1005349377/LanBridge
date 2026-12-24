//! Windows TUN 系统状态探测与 Wintun 依赖检查（P3-004）。
//!
//! - 通过 `GetAdaptersAddresses` 查询 TUN 适配器（别名与 `tun.device` 一致，描述为 `Meta Tunnel`）；
//! - 通过 `GetIpForwardTable2` 检查是否存在经该适配器的 IPv4 默认路由（`0.0.0.0/0`）；
//! - 通过系统驱动文件 `System32\drivers\wintun.sys` 判断 Wintun 驱动是否已安装；
//!   核心二进制内置 Wintun（内存加载，无需 `wintun.dll`），未安装驱动时由核心在授权后尝试安装。
//!
//! 仅做只读探测，不修改路由或适配器。

/// TUN 适配器别名（`tun.device`）。
pub const TUN_DEVICE_NAME: &str = "LanBridge";
/// Wintun 创建的适配器描述。
pub const TUN_ADAPTER_DESCRIPTION: &str = "Meta Tunnel";

/// 系统 TUN 状态快照（只读探测结果）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TunSystemSnapshot {
    /// 是否存在 TUN 适配器（别名匹配或描述为 `Meta Tunnel`）
    pub adapter_present: bool,
    /// 是否存在别名与 `device` 完全一致的适配器
    pub adapter_matches_device: bool,
    /// TUN 适配器接口索引
    pub adapter_if_index: Option<u32>,
    /// TUN 适配器是否处于 Up 状态
    pub adapter_up: bool,
    /// 是否存在经 TUN 适配器的 IPv4 默认路由
    pub route_active: bool,
    /// 探测失败时的可读说明（失败不伪造成功）
    pub error: Option<String>,
}

/// Wintun 驱动检查结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WintunInspection {
    pub driver_installed: bool,
    pub driver_path: Option<String>,
}

pub fn inspect_wintun() -> WintunInspection {
    #[cfg(windows)]
    {
        let system_root = std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
        let driver = system_root
            .join("System32")
            .join("drivers")
            .join("wintun.sys");
        if driver.is_file() {
            return WintunInspection {
                driver_installed: true,
                driver_path: Some(driver.display().to_string()),
            };
        }
        WintunInspection {
            driver_installed: false,
            driver_path: None,
        }
    }
    #[cfg(not(windows))]
    {
        WintunInspection {
            driver_installed: false,
            driver_path: None,
        }
    }
}

/// 查询当前系统 TUN 适配器与默认路由状态。
pub fn snapshot(device_name: &str) -> TunSystemSnapshot {
    #[cfg(windows)]
    {
        win::snapshot(device_name)
    }
    #[cfg(not(windows))]
    {
        let _ = device_name;
        TunSystemSnapshot {
            error: Some("当前平台不支持 TUN 状态探测".to_string()),
            ..Default::default()
        }
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetAdaptersAddresses, GetIpForwardTable2, GAA_FLAG_INCLUDE_ALL_INTERFACES,
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        IP_ADAPTER_ADDRESSES_LH, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    use super::{TunSystemSnapshot, TUN_ADAPTER_DESCRIPTION};

    pub(super) struct AdapterEntry {
        pub(super) friendly_name: String,
        pub(super) description: String,
        pub(super) if_index: u32,
        pub(super) oper_up: bool,
    }

    /// 读取以 NUL 结尾的 UTF-16 字符串（指针为空视为空字符串）。
    unsafe fn read_wide(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
            if len > 4096 {
                break;
            }
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    fn list_ipv4_adapters() -> Result<Vec<AdapterEntry>, String> {
        let flags = GAA_FLAG_INCLUDE_ALL_INTERFACES
            | GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_SKIP_DNS_SERVER;
        let mut size: u32 = 16 * 1024;
        for _ in 0..4 {
            // 使用 u64 缓冲区保证 8 字节对齐（IP_ADAPTER_ADDRESSES_LH 含指针 / 64 位字段）。
            let mut buffer: Vec<u64> = vec![0; (size as usize).div_ceil(8)];
            let mut used = size;
            // SAFETY: 缓冲区长度 >= size 字节且对齐满足结构体要求；reserved 传空。
            let code = unsafe {
                GetAdaptersAddresses(
                    AF_INET as u32,
                    flags,
                    std::ptr::null(),
                    buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                    &mut used,
                )
            };
            if code == ERROR_BUFFER_OVERFLOW {
                size = used;
                continue;
            }
            if code == ERROR_NO_DATA {
                return Ok(Vec::new());
            }
            if code != NO_ERROR {
                return Err(format!("GetAdaptersAddresses 失败（错误码 {code}）"));
            }

            let mut entries = Vec::new();
            let mut current = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            let mut guard = 0;
            while !current.is_null() && guard < 512 {
                guard += 1;
                // SAFETY: current 指向系统填充的有效结构体，生命周期覆盖本次遍历。
                let adapter = unsafe { &*current };
                entries.push(AdapterEntry {
                    // SAFETY: FriendlyName / Description 为系统填充的 NUL 结尾宽字符串或空指针。
                    friendly_name: unsafe { read_wide(adapter.FriendlyName) },
                    description: unsafe { read_wide(adapter.Description) },
                    if_index: {
                        // IF_INDEX 位于匿名联合中（IPv4 视角），读取 IfIndex 字段。
                        // SAFETY: 联合体由系统初始化，IPv4 适配器均设置 IfIndex。
                        unsafe { adapter.Anonymous1.Anonymous.IfIndex }
                    },
                    oper_up: adapter.OperStatus == IfOperStatusUp,
                });
                current = adapter.Next;
            }
            return Ok(entries);
        }
        Err("GetAdaptersAddresses 缓冲区大小反复不足".to_string())
    }

    fn default_route_via(if_index: u32) -> Result<bool, String> {
        let mut table: *mut MIB_IPFORWARD_TABLE2 = null_mut();
        // SAFETY: table 指向可写指针，成功后由 FreeMibTable 释放。
        let code = unsafe { GetIpForwardTable2(AF_INET, &mut table) };
        if code != NO_ERROR {
            return Err(format!("GetIpForwardTable2 失败（错误码 {code}）"));
        }
        if table.is_null() {
            return Ok(false);
        }
        let mut found = false;
        // SAFETY: 系统填充 table，NumEntries 与后续行数组一致；读取期间不释放表。
        unsafe {
            let count = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts(
                std::ptr::addr_of!((*table).Table[0]) as *const MIB_IPFORWARD_ROW2,
                count,
            );
            for row in rows {
                if row.InterfaceIndex == if_index && row.DestinationPrefix.PrefixLength == 0 {
                    found = true;
                    break;
                }
            }
            FreeMibTable(table as *const c_void);
        }
        Ok(found)
    }

    pub fn snapshot(device_name: &str) -> TunSystemSnapshot {
        let adapters = match list_ipv4_adapters() {
            Ok(entries) => entries,
            Err(err) => {
                return TunSystemSnapshot {
                    error: Some(err),
                    ..Default::default()
                }
            }
        };

        let matched = select_tun_adapter(&adapters, device_name);

        let Some(adapter) = matched else {
            return TunSystemSnapshot::default();
        };

        let route_result = default_route_via(adapter.if_index);
        let (route_active, error) = match route_result {
            Ok(found) => (found, None),
            Err(err) => (false, Some(err)),
        };
        TunSystemSnapshot {
            adapter_present: true,
            adapter_matches_device: adapter.friendly_name.eq_ignore_ascii_case(device_name),
            adapter_if_index: Some(adapter.if_index),
            adapter_up: adapter.oper_up,
            route_active,
            error,
        }
    }

    /// 从 IPv4 适配器列表中选择可用的 TUN 适配器。
    ///
    /// 必须忽略非 Up 状态的条目：Wintun 适配器在核心退出 / 异常终止后会在系统中残留
    /// `Not Present` 的幽灵设备（`GetAdaptersAddresses` 仍会返回描述为 `Meta Tunnel`、
    /// `OperStatus` 非 Up 的条目），若计入会导致误报残留并阻止再次启用 TUN。
    pub(super) fn select_tun_adapter<'a>(
        adapters: &'a [AdapterEntry],
        device_name: &str,
    ) -> Option<&'a AdapterEntry> {
        adapters
            .iter()
            .find(|entry| entry.oper_up && entry.friendly_name.eq_ignore_ascii_case(device_name))
            .or_else(|| {
                adapters.iter().find(|entry| {
                    entry.oper_up && entry.description.eq_ignore_ascii_case(TUN_ADAPTER_DESCRIPTION)
                })
            })
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::win::{select_tun_adapter, AdapterEntry};

    fn entry(friendly: &str, description: &str, if_index: u32, oper_up: bool) -> AdapterEntry {
        AdapterEntry {
            friendly_name: friendly.to_string(),
            description: description.to_string(),
            if_index,
            oper_up,
        }
    }

    #[test]
    fn ignores_not_present_wintun_ghost_adapters() {
        // 失败探测 / 异常退出后的 Wintun 幽灵设备：描述为 Meta Tunnel 但非 Up，必须忽略
        let adapters = vec![
            entry("以太网", "Realtek Gaming GbE Family Controller", 9, true),
            entry("LanBridge", "Meta Tunnel", 26, false),
            entry("LanBridgeProbe", "Meta Tunnel", 27, false),
        ];
        assert!(select_tun_adapter(&adapters, "LanBridge").is_none());
    }

    #[test]
    fn prefers_up_adapter_matching_device_then_description() {
        let adapters = vec![
            entry("以太网", "Realtek Gaming GbE Family Controller", 9, true),
            entry("LanBridge", "Meta Tunnel", 26, false),
            entry("LanBridge", "Meta Tunnel", 30, true),
            entry("OtherName", "Meta Tunnel", 31, true),
        ];
        let selected = select_tun_adapter(&adapters, "LanBridge").expect("应选中 Up 的 TUN 适配器");
        assert_eq!(selected.if_index, 30);
        assert_eq!(selected.friendly_name, "LanBridge");

        // 别名不匹配但描述为 Meta Tunnel 的 Up 适配器也可识别（用于冲突 / 残留检测）
        let adapters2 = vec![entry("OtherName", "Meta Tunnel", 31, true)];
        let selected2 = select_tun_adapter(&adapters2, "LanBridge").expect("应按描述识别 TUN 适配器");
        assert_eq!(selected2.if_index, 31);

        // 仅非 Up 条目时返回 None
        assert!(select_tun_adapter(&[entry("LanBridge", "Meta Tunnel", 26, false)], "LanBridge").is_none());
    }
}
