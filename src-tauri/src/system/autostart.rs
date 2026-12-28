//! Windows 当前用户 Run 注册表开机启动（P3-005）。
//!
//! 设计要点：
//! - 仅读写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的值 `LanBridge`，
//!   不触碰 `HKLM` 或其他程序的值，不需要管理员权限；
//! - 值数据为 `"<当前程序完整路径>" --autostart`（路径加引号以支持空格）；
//! - 每次状态查询都会把注册表当前值与「当前程序路径 + 参数」比对，路径不一致（程序移动 /
//!   升级 / 旧残留）标记为 `stale`，界面可一键修复或关闭；
//! - 启用写入后回读校验，禁用删除后回读确认；失败返回可读错误并尽量保留既有值；
//! - 同时读取任务管理器「启动应用」开关（`Explorer\StartupApproved\Run` 下同名 12 字节二进制值，
//!   首字节奇数 = 已禁用），启用 / 修复时若被禁用则写回启用状态（首字节 `0x02`）并回读校验；
//! - 注册表访问经 [`AutostartBackend`] 解耦：生产使用 [`WindowsRunBackend`]，
//!   自动测试只使用内存 `FakeBackend` 与临时注册表键 `HKCU\Software\LanBridge\TestAutostart*`，
//!   不触碰真实 `Run` 项。

use std::path::Path;

use crate::basic::launch::ARG_AUTOSTART;
use crate::core::error::{AppError, AppResult};
use crate::models::basic::AutostartStatus;

/// 当前用户 Run 注册表子键路径。
pub const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// 面向界面展示的完整注册表路径。
pub const REGISTRY_DISPLAY_PATH: &str =
    r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run";
/// 本应用写入的值名称。
pub const VALUE_NAME: &str = "LanBridge";
/// 任务管理器「启动应用」开关所在的当前用户子键（`StartupApproved\Run`）。
pub const STARTUP_APPROVED_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// 重新启用「启动应用」时写入的 12 字节值：首字节 `0x02`（偶数 = 启用）+ 11 个保留字节 0。
pub const STARTUP_APPROVED_ENABLED_VALUE: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// 判断 `StartupApproved\Run` 二进制值是否为「已禁用」：首字节为奇数即禁用
/// （Windows 实测禁用态为 `0x03` / `0x07` 等，启用态为 `0x02` / `0x06` 等偶数）；
/// 空值或值缺失（无记录）视为未禁用。
pub fn startup_approved_is_disabled(state: &[u8]) -> bool {
    state.first().map(|byte| byte & 0x01 == 1).unwrap_or(false)
}

/// 注册表值读写后端（生产：当前用户 Run 键；测试：内存或临时键）。
pub trait AutostartBackend: Send + Sync {
    /// 读取指定值；键或值不存在返回 `Ok(None)`。
    fn read_value(&self, name: &str) -> Result<Option<String>, String>;
    /// 写入 / 覆盖字符串值（`REG_SZ`）。
    fn write_value(&self, name: &str, value: &str) -> Result<(), String>;
    /// 删除值；原本不存在视为成功。
    fn delete_value(&self, name: &str) -> Result<(), String>;

    /// 读取任务管理器「启动应用」开关（`StartupApproved\Run` 同名二进制值）；
    /// 不存在返回 `Ok(None)`；默认实现视为无记录（不影响 Run 判定）。
    fn read_approved_state(&self, _name: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    /// 写入任务管理器「启动应用」启用状态（`REG_BINARY`）；默认实现忽略。
    fn write_approved_state(&self, _name: &str, _state: &[u8]) -> Result<(), String> {
        Ok(())
    }

    /// 删除任务管理器「启动应用」开关记录（`StartupApproved\Run` 同名值）；默认实现忽略。
    fn delete_approved_state(&self, _name: &str) -> Result<(), String> {
        Ok(())
    }
}

/// 生成期望的开机启动命令：`"<exe 完整路径>" --autostart`。
pub fn expected_command(exe: &Path) -> String {
    format!("\"{}\" {ARG_AUTOSTART}", exe.display())
}

/// 比较注册表值与期望命令（Windows 路径 / 参数大小写不敏感，忽略首尾空白）。
fn commands_match(stored: &str, expected: &str) -> bool {
    stored.trim().eq_ignore_ascii_case(expected.trim())
}

/// 读取真实状态并计算 `enabled / matchesCurrent / stale / error`。
pub fn status(backend: &dyn AutostartBackend, exe: &Path) -> AutostartStatus {
    let expected = expected_command(exe);
    let (entry_command, run_error) = match backend.read_value(VALUE_NAME) {
        Ok(value) => (value, None),
        Err(err) => (None, Some(err)),
    };
    // 「启动应用」开关读取失败时并入 error（不伪造禁用状态）；成功时按首字节判定
    let (approved_state, approved_error) = match backend.read_approved_state(VALUE_NAME) {
        Ok(state) => (state, None),
        Err(err) => (None, Some(err)),
    };
    let error = run_error.or(approved_error);
    let enabled = entry_command.is_some();
    let matches_current = entry_command
        .as_deref()
        .map(|value| commands_match(value, &expected))
        .unwrap_or(false);
    let stale = enabled && !matches_current && error.is_none();
    let startup_approved_disabled = approved_state
        .as_deref()
        .map(startup_approved_is_disabled)
        .unwrap_or(false);

    AutostartStatus {
        supported: cfg!(windows),
        enabled,
        matches_current,
        stale,
        startup_approved_disabled,
        value_name: VALUE_NAME.to_string(),
        registry_key: REGISTRY_DISPLAY_PATH.to_string(),
        entry_command,
        expected_command: expected,
        current_exe: exe.display().to_string(),
        startup_arg: ARG_AUTOSTART.to_string(),
        error,
    }
}

/// 启用 / 关闭开机启动；启用时写入期望命令并回读校验，禁用时删除并回读确认。
pub fn set_enabled(
    backend: &dyn AutostartBackend,
    exe: &Path,
    enabled: bool,
) -> AppResult<AutostartStatus> {
    if !cfg!(windows) {
        return Err(AppError::Basic(
            "当前平台不支持开机启动设置（仅支持 Windows 当前用户注册表）".to_string(),
        ));
    }

    if enabled {
        let expected = expected_command(exe);
        // 读取失败时仍继续尝试覆盖写入：例如值类型被改成非字符串时，覆盖写入可以修复损坏项；
        // 若确实是权限 / 注册表不可写，随后写入或回读校验会返回可读错误。
        let already_matches = backend
            .read_value(VALUE_NAME)
            .ok()
            .flatten()
            .map(|value| commands_match(&value, &expected))
            .unwrap_or(false);
        if !already_matches {
            backend
                .write_value(VALUE_NAME, &expected)
                .map_err(|err| AppError::Basic(format!("写入开机启动项失败：{err}")))?;
            let verified = backend
                .read_value(VALUE_NAME)
                .map_err(|err| AppError::Basic(format!("校验开机启动项失败：{err}")))?;
            let verified_ok = verified
                .as_deref()
                .map(|value| commands_match(value, &expected))
                .unwrap_or(false);
            if !verified_ok {
                return Err(AppError::Basic(
                    "写入开机启动项后校验失败：注册表值未更新为预期命令".to_string(),
                ));
            }
        }

        // 任务管理器「启动应用」若已禁用本项，回写启用值并回读校验
        // （Run 值已一致但被「启动应用」禁用时同样修复）
        let approved_disabled = backend
            .read_approved_state(VALUE_NAME)
            .map_err(|err| AppError::Basic(format!("读取「启动应用」状态失败：{err}")))?
            .as_deref()
            .map(startup_approved_is_disabled)
            .unwrap_or(false);
        if approved_disabled {
            backend
                .write_approved_state(VALUE_NAME, &STARTUP_APPROVED_ENABLED_VALUE)
                .map_err(|err| AppError::Basic(format!("重新启用「启动应用」开关失败：{err}")))?;
            let verified = backend
                .read_approved_state(VALUE_NAME)
                .map_err(|err| AppError::Basic(format!("校验「启动应用」状态失败：{err}")))?;
            let still_disabled = verified
                .as_deref()
                .map(startup_approved_is_disabled)
                .unwrap_or(true);
            if still_disabled {
                return Err(AppError::Basic(
                    "重新启用开机启动后校验失败：「启动应用」开关仍处于禁用状态".to_string(),
                ));
            }
        }
    } else {
        backend
            .delete_value(VALUE_NAME)
            .map_err(|err| AppError::Basic(format!("删除开机启动项失败：{err}")))?;
        let remaining = backend
            .read_value(VALUE_NAME)
            .map_err(|err| AppError::Basic(format!("校验开机启动项失败：{err}")))?;
        if remaining.is_some() {
            return Err(AppError::Basic(
                "关闭开机启动后校验失败：注册表值仍然存在".to_string(),
            ));
        }
    }

    let latest = status(backend, exe);
    if let Some(err) = &latest.error {
        return Err(AppError::Basic(format!("读取开机启动状态失败：{err}")));
    }
    Ok(latest)
}

/// 卸载清理：删除开机启动 `Run` 值、任务管理器「启动应用」开关记录（`StartupApproved\Run`）
/// 并回读校验；不存在的值视为成功（重复执行幂等）。
///
/// 与关闭开机启动的差异：关闭只删除 `Run` 值（保留任务管理器里的启用状态供下次启用沿用），
/// 卸载时两项一并删除，避免残留指向已卸载程序的开关记录。
pub fn purge_entry(backend: &dyn AutostartBackend) -> Result<(), String> {
    backend
        .delete_value(VALUE_NAME)
        .map_err(|err| format!("删除开机启动项失败：{err}"))?;
    backend
        .delete_approved_state(VALUE_NAME)
        .map_err(|err| format!("删除「启动应用」记录失败：{err}"))?;

    let remaining_value = backend
        .read_value(VALUE_NAME)
        .map_err(|err| format!("校验开机启动项失败：{err}"))?;
    if remaining_value.is_some() {
        return Err("清理开机启动项后校验失败：注册表值仍然存在".to_string());
    }
    let remaining_approved = backend
        .read_approved_state(VALUE_NAME)
        .map_err(|err| format!("校验「启动应用」记录失败：{err}"))?;
    if remaining_approved.is_some() {
        return Err("清理「启动应用」记录后校验失败：注册表值仍然存在".to_string());
    }
    Ok(())
}

/// 默认系统后端（Windows：真实当前用户 Run 键；其他平台：不支持占位）。
pub fn system_backend() -> Box<dyn AutostartBackend> {
    #[cfg(windows)]
    {
        Box::new(WindowsRunBackend::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(UnsupportedBackend)
    }
}

// ---------------------------------------------------------------------------
// Windows 真实注册表后端
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub struct WindowsRunBackend {
    /// UTF-16 + NUL 的 Run 子键路径（相对 `HKEY_CURRENT_USER`）
    subkey: Vec<u16>,
    /// UTF-16 + NUL 的 `StartupApproved\Run` 子键路径（相对 `HKEY_CURRENT_USER`）
    approved_subkey: Vec<u16>,
}

#[cfg(windows)]
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod registry_impl {
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY,
        REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };

    use super::{wide, AutostartBackend, WindowsRunBackend};

    struct RegKey(HKEY);

    impl Drop for RegKey {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 句柄由注册表 API 成功返回，且仅在此处关闭一次。
                unsafe { RegCloseKey(self.0) };
            }
        }
    }

    fn encode_sz(value: &str) -> Vec<u8> {
        let mut bytes = Vec::with_capacity((value.len() + 1) * 2);
        for unit in value.encode_utf16().chain(std::iter::once(0)) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    fn decode_sz(bytes: &[u8], name: &str) -> Result<String, String> {
        if bytes.len() % 2 != 0 {
            return Err(format!("开机启动注册表值 {name} 字符串长度异常"));
        }
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        let mut end = units.len();
        while end > 0 && units[end - 1] == 0 {
            end -= 1;
        }
        String::from_utf16(&units[..end])
            .map_err(|_| format!("开机启动注册表值 {name} 字符串编码无效"))
    }

    impl WindowsRunBackend {
        fn open_existing(&self, access: u32) -> Result<Option<RegKey>, String> {
            let mut key: HKEY = ptr::null_mut();
            // SAFETY: subkey 以 NUL 结尾；key 指向有效可写句柄存储。
            let rc = unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    self.subkey.as_ptr(),
                    0,
                    access,
                    &mut key,
                )
            };
            if rc == ERROR_SUCCESS {
                Ok(Some(RegKey(key)))
            } else if rc == ERROR_FILE_NOT_FOUND {
                Ok(None)
            } else {
                Err(format!(
                    "无法打开开机启动注册表项（Windows 错误码 {rc}）"
                ))
            }
        }

        fn open_or_create(&self) -> Result<RegKey, String> {
            let mut key: HKEY = ptr::null_mut();
            // SAFETY: subkey 以 NUL 结尾；可选参数为 null；key 指向有效可写句柄存储。
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    self.subkey.as_ptr(),
                    0,
                    ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    ptr::null(),
                    &mut key,
                    ptr::null_mut(),
                )
            };
            if rc == ERROR_SUCCESS {
                Ok(RegKey(key))
            } else {
                Err(format!(
                    "无法打开或创建开机启动注册表项（Windows 错误码 {rc}）"
                ))
            }
        }
    }

    /// 读取指定 HKCU 子键下的二进制值（`StartupApproved\Run`）。
    pub(super) fn read_binary_value(subkey: &[u16], name: &str) -> Result<Option<Vec<u8>>, String> {
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: subkey 以 NUL 结尾；key 指向有效可写句柄存储。
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_QUERY_VALUE,
                &mut key,
            )
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "无法打开「启动应用」注册表项（Windows 错误码 {rc}）"
            ));
        }
        let hkey = RegKey(key);
        let wide_name = wide(name);
        let mut value_type: REG_VALUE_TYPE = 0;
        let mut size: u32 = 0;
        // SAFETY: 首次查询只取类型与所需字节数；wide_name 以 NUL 结尾，句柄有效。
        let rc = unsafe {
            RegQueryValueExW(
                hkey.0,
                wide_name.as_ptr(),
                ptr::null(),
                &mut value_type,
                ptr::null_mut(),
                &mut size,
            )
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "读取「启动应用」注册表值 {name} 失败（Windows 错误码 {rc}）"
            ));
        }
        if value_type != REG_BINARY {
            return Err(format!(
                "「启动应用」注册表值 {name} 类型异常（预期二进制）"
            ));
        }
        let mut buffer = vec![0u8; (size as usize).max(1)];
        let mut actual_size = size.max(1);
        // SAFETY: buffer 容量不小于 actual_size；wide_name / 句柄仍有效。
        let rc = unsafe {
            RegQueryValueExW(
                hkey.0,
                wide_name.as_ptr(),
                ptr::null(),
                &mut value_type,
                buffer.as_mut_ptr(),
                &mut actual_size,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "读取「启动应用」注册表值 {name} 数据失败（Windows 错误码 {rc}）"
            ));
        }
        if value_type != REG_BINARY {
            return Err(format!(
                "「启动应用」注册表值 {name} 类型异常（预期二进制）"
            ));
        }
        buffer.truncate(actual_size as usize);
        Ok(Some(buffer))
    }

    /// 写入指定 HKCU 子键下的二进制值（不存在时创建子键）。
    pub(super) fn write_binary_value(
        subkey: &[u16],
        name: &str,
        data: &[u8],
    ) -> Result<(), String> {
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: subkey 以 NUL 结尾；可选参数为 null；key 指向有效可写句柄存储。
        let rc = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                ptr::null(),
                &mut key,
                ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "无法打开或创建「启动应用」注册表项（Windows 错误码 {rc}）"
            ));
        }
        let hkey = RegKey(key);
        let wide_name = wide(name);
        let size =
            u32::try_from(data.len()).map_err(|_| "「启动应用」状态长度超出范围".to_string())?;
        // SAFETY: data 在调用期间有效，wide_name 以 NUL 结尾，句柄有效且具有写权限。
        let rc = unsafe {
            RegSetValueExW(hkey.0, wide_name.as_ptr(), 0, REG_BINARY, data.as_ptr(), size)
        };
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "写入「启动应用」注册表值 {name} 失败（Windows 错误码 {rc}）"
            ));
        }
        Ok(())
    }

    /// 删除指定 HKCU 子键下的二进制值（键或值不存在视为成功）。
    pub(super) fn delete_binary_value(subkey: &[u16], name: &str) -> Result<(), String> {
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: subkey 以 NUL 结尾；key 指向有效可写句柄存储。
        let rc = unsafe {
            RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut key)
        };
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if rc != ERROR_SUCCESS {
            return Err(format!(
                "无法打开「启动应用」注册表项（Windows 错误码 {rc}）"
            ));
        }
        let hkey = RegKey(key);
        let wide_name = wide(name);
        // SAFETY: wide_name 以 NUL 结尾，句柄有效且具有写权限。
        let rc = unsafe { RegDeleteValueW(hkey.0, wide_name.as_ptr()) };
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "删除「启动应用」注册表值 {name} 失败（Windows 错误码 {rc}）"
            ))
        }
    }

    impl AutostartBackend for WindowsRunBackend {
        fn read_value(&self, name: &str) -> Result<Option<String>, String> {
            let Some(hkey) = self.open_existing(KEY_QUERY_VALUE)? else {
                return Ok(None);
            };
            let wide_name = wide(name);
            let mut value_type: REG_VALUE_TYPE = 0;
            let mut size: u32 = 0;
            // SAFETY: 首次查询只取类型与所需字节数；wide_name 以 NUL 结尾，句柄有效。
            let rc = unsafe {
                RegQueryValueExW(
                    hkey.0,
                    wide_name.as_ptr(),
                    ptr::null(),
                    &mut value_type,
                    ptr::null_mut(),
                    &mut size,
                )
            };
            if rc == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "读取开机启动注册表值 {name} 失败（Windows 错误码 {rc}）"
                ));
            }
            if value_type != REG_SZ && value_type != REG_EXPAND_SZ {
                return Err(format!(
                    "开机启动注册表值 {name} 类型异常（预期字符串）"
                ));
            }

            let mut buffer = vec![0u8; (size as usize).max(2)];
            let mut actual_size = size.max(2);
            // SAFETY: buffer 容量不小于 actual_size；wide_name / 句柄仍有效。
            let rc = unsafe {
                RegQueryValueExW(
                    hkey.0,
                    wide_name.as_ptr(),
                    ptr::null(),
                    &mut value_type,
                    buffer.as_mut_ptr(),
                    &mut actual_size,
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "读取开机启动注册表值 {name} 数据失败（Windows 错误码 {rc}）"
                ));
            }
            if value_type != REG_SZ && value_type != REG_EXPAND_SZ {
                return Err(format!(
                    "开机启动注册表值 {name} 类型异常（预期字符串）"
                ));
            }
            buffer.truncate(actual_size as usize);
            decode_sz(&buffer, name).map(Some)
        }

        fn write_value(&self, name: &str, value: &str) -> Result<(), String> {
            let hkey = self.open_or_create()?;
            let wide_name = wide(name);
            let bytes = encode_sz(value);
            let size = u32::try_from(bytes.len())
                .map_err(|_| "开机启动命令长度超出范围".to_string())?;
            // SAFETY: bytes 在调用期间有效，wide_name 以 NUL 结尾，句柄有效且具有写权限。
            let rc = unsafe {
                RegSetValueExW(
                    hkey.0,
                    wide_name.as_ptr(),
                    0,
                    REG_SZ,
                    bytes.as_ptr(),
                    size,
                )
            };
            if rc != ERROR_SUCCESS {
                return Err(format!(
                    "写入开机启动注册表值 {name} 失败（Windows 错误码 {rc}）"
                ));
            }
            Ok(())
        }

        fn delete_value(&self, name: &str) -> Result<(), String> {
            let Some(hkey) = self.open_existing(KEY_SET_VALUE)? else {
                return Ok(());
            };
            let wide_name = wide(name);
            // SAFETY: wide_name 以 NUL 结尾，句柄有效且具有写权限。
            let rc = unsafe { RegDeleteValueW(hkey.0, wide_name.as_ptr()) };
            if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!(
                    "删除开机启动注册表值 {name} 失败（Windows 错误码 {rc}）"
                ))
            }
        }

        fn read_approved_state(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
            read_binary_value(&self.approved_subkey, name)
        }

        fn write_approved_state(&self, name: &str, state: &[u8]) -> Result<(), String> {
            write_binary_value(&self.approved_subkey, name, state)
        }

        fn delete_approved_state(&self, name: &str) -> Result<(), String> {
            delete_binary_value(&self.approved_subkey, name)
        }
    }
}

#[cfg(windows)]
impl WindowsRunBackend {
    pub fn new() -> Self {
        Self {
            subkey: wide(RUN_SUBKEY),
            approved_subkey: wide(STARTUP_APPROVED_SUBKEY),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_subkeys(subkey: &str, approved_subkey: &str) -> Self {
        Self {
            subkey: wide(subkey),
            approved_subkey: wide(approved_subkey),
        }
    }

    /// 测试清理：删除临时子键下的 Run 值与 StartupApproved 值（不删除子键本身）。
    #[cfg(test)]
    pub(crate) fn cleanup_test_values(&self) {
        let _ = self.delete_value(VALUE_NAME);
        let _ = registry_impl::delete_binary_value(&self.approved_subkey, VALUE_NAME);
    }
}

#[cfg(windows)]
impl Default for WindowsRunBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(windows))]
struct UnsupportedBackend;

#[cfg(not(windows))]
impl AutostartBackend for UnsupportedBackend {
    fn read_value(&self, _name: &str) -> Result<Option<String>, String> {
        Err("当前平台不支持开机启动设置".to_string())
    }

    fn write_value(&self, _name: &str, _value: &str) -> Result<(), String> {
        Err("当前平台不支持开机启动设置".to_string())
    }

    fn delete_value(&self, _name: &str) -> Result<(), String> {
        Err("当前平台不支持开机启动设置".to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct FakeBackend {
        value: Mutex<Option<String>>,
        approved: Mutex<Option<Vec<u8>>>,
        fail_read: bool,
        fail_write: bool,
        fail_delete: bool,
        fail_approved_delete: bool,
        fail_approved_read: bool,
        fail_approved_write: bool,
        write_count: Mutex<u32>,
        approved_write_count: Mutex<u32>,
    }

    impl FakeBackend {
        fn with_value(value: Option<&str>) -> Self {
            Self {
                value: Mutex::new(value.map(str::to_string)),
                ..Self::default()
            }
        }

        fn current(&self) -> Option<String> {
            self.value.lock().unwrap().clone()
        }

        fn writes(&self) -> u32 {
            *self.write_count.lock().unwrap()
        }

        fn approved_writes(&self) -> u32 {
            *self.approved_write_count.lock().unwrap()
        }

        fn set_approved(&self, state: Option<Vec<u8>>) {
            *self.approved.lock().unwrap() = state;
        }

        fn approved(&self) -> Option<Vec<u8>> {
            self.approved.lock().unwrap().clone()
        }
    }

    impl AutostartBackend for FakeBackend {
        fn read_value(&self, _name: &str) -> Result<Option<String>, String> {
            if self.fail_read {
                return Err("模拟读取失败".to_string());
            }
            Ok(self.current())
        }

        fn write_value(&self, _name: &str, value: &str) -> Result<(), String> {
            if self.fail_write {
                return Err("模拟写入失败".to_string());
            }
            *self.write_count.lock().unwrap() += 1;
            *self.value.lock().unwrap() = Some(value.to_string());
            Ok(())
        }

        fn delete_value(&self, _name: &str) -> Result<(), String> {
            if self.fail_delete {
                return Err("模拟删除失败".to_string());
            }
            *self.value.lock().unwrap() = None;
            Ok(())
        }

        fn read_approved_state(&self, _name: &str) -> Result<Option<Vec<u8>>, String> {
            if self.fail_approved_read {
                return Err("模拟启动应用读取失败".to_string());
            }
            Ok(self.approved())
        }

        fn write_approved_state(&self, _name: &str, state: &[u8]) -> Result<(), String> {
            if self.fail_approved_write {
                return Err("模拟启动应用写入失败".to_string());
            }
            *self.approved_write_count.lock().unwrap() += 1;
            *self.approved.lock().unwrap() = Some(state.to_vec());
            Ok(())
        }

        fn delete_approved_state(&self, _name: &str) -> Result<(), String> {
            if self.fail_approved_delete {
                return Err("模拟启动应用删除失败".to_string());
            }
            *self.approved.lock().unwrap() = None;
            Ok(())
        }
    }

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Program Files\LanBridge\lanbridge.exe")
    }

    #[test]
    fn expected_command_quotes_path_with_spaces_and_arg() {
        assert_eq!(
            expected_command(&exe()),
            "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart"
        );
        assert_eq!(
            expected_command(&PathBuf::from(r"D:\apps\lanbridge.exe")),
            "\"D:\\apps\\lanbridge.exe\" --autostart"
        );
    }

    #[test]
    fn enable_writes_quoted_command_and_disable_removes_it() {
        let backend = FakeBackend::with_value(None);
        let initial = status(&backend, &exe());
        assert!(initial.supported);
        assert!(!initial.enabled);
        assert!(!initial.matches_current);
        assert!(!initial.stale);
        assert!(initial.error.is_none());
        assert_eq!(initial.value_name, "LanBridge");
        assert_eq!(initial.startup_arg, "--autostart");
        assert!(initial.entry_command.is_none());
        assert!(initial.registry_key.contains("CurrentVersion\\Run"));

        let enabled = set_enabled(&backend, &exe(), true).expect("enable");
        assert!(enabled.enabled);
        assert!(enabled.matches_current);
        assert!(!enabled.stale);
        assert_eq!(
            enabled.entry_command.as_deref(),
            Some("\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart")
        );
        assert_eq!(
            backend.current().as_deref(),
            Some("\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart")
        );

        // 已一致时再次启用保持幂等，不重复写盘
        let again = set_enabled(&backend, &exe(), true).expect("enable again");
        assert!(again.matches_current);
        assert_eq!(backend.writes(), 1);

        let disabled = set_enabled(&backend, &exe(), false).expect("disable");
        assert!(!disabled.enabled);
        assert!(!disabled.matches_current);
        assert!(disabled.entry_command.is_none());
        assert!(backend.current().is_none());

        // 重复关闭也成功
        let disabled_again = set_enabled(&backend, &exe(), false).expect("disable again");
        assert!(!disabled_again.enabled);
    }

    #[test]
    fn status_detects_stale_entry_and_enable_repairs_it() {
        let backend = FakeBackend::with_value(Some(
            "\"C:\\Old\\LanBridge\\lanbridge.exe\" --autostart",
        ));
        let stale = status(&backend, &exe());
        assert!(stale.enabled);
        assert!(!stale.matches_current);
        assert!(stale.stale);
        assert!(stale.error.is_none());

        // 仅大小写 / 首尾空白差异视为一致（Windows 路径大小写不敏感）
        let backend_case = FakeBackend::with_value(Some(
            "  \"c:\\program files\\lanbridge\\LANBRIDGE.EXE\" --AUTOSTART  ",
        ));
        let matched = status(&backend_case, &exe());
        assert!(matched.enabled);
        assert!(matched.matches_current);
        assert!(!matched.stale);

        let repaired = set_enabled(&backend, &exe(), true).expect("repair");
        assert!(repaired.enabled);
        assert!(repaired.matches_current);
        assert!(!repaired.stale);
        assert_eq!(
            repaired.entry_command.as_deref(),
            Some("\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart")
        );
        assert_eq!(backend.writes(), 1);
    }

    #[test]
    fn status_reports_read_error_without_claiming_enabled() {
        let backend = FakeBackend {
            fail_read: true,
            ..FakeBackend::default()
        };
        let state = status(&backend, &exe());
        assert!(!state.enabled);
        assert!(!state.matches_current);
        assert!(!state.stale);
        assert_eq!(state.error.as_deref(), Some("模拟读取失败"));

        // 读取失败但写入可行时：尝试覆盖写入，随后回读校验失败返回可读错误
        let err = set_enabled(&backend, &exe(), true).expect_err("verify read should fail");
        assert!(err.to_string().contains("校验开机启动项失败"));
        assert_eq!(backend.writes(), 1);

        // 读取与写入都失败（如权限不足）时返回写入失败，不伪造成功
        let read_only = FakeBackend {
            fail_read: true,
            fail_write: true,
            ..FakeBackend::default()
        };
        let err = set_enabled(&read_only, &exe(), true).expect_err("write should fail");
        assert!(err.to_string().contains("写入开机启动项失败"));
        assert!(read_only.current().is_none());
    }

    #[test]
    fn write_or_delete_failure_keeps_existing_value() {
        let backend = FakeBackend {
            value: Mutex::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart".to_string())),
            fail_write: true,
            ..FakeBackend::default()
        };
        let err = set_enabled(&backend, &exe(), true).expect_err("write should fail");
        assert!(err.to_string().contains("写入开机启动项失败"));
        assert_eq!(
            backend.current().as_deref(),
            Some("\"C:\\Old\\lanbridge.exe\" --autostart")
        );

        let delete_backend = FakeBackend {
            value: Mutex::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart".to_string())),
            fail_delete: true,
            ..FakeBackend::default()
        };
        let err = set_enabled(&delete_backend, &exe(), false).expect_err("delete should fail");
        assert!(err.to_string().contains("删除开机启动项失败"));
        assert!(delete_backend.current().is_some());
    }

    #[test]
    fn startup_approved_state_flags_disabled_only_on_odd_first_byte() {
        assert!(!startup_approved_is_disabled(&[]));
        assert!(!startup_approved_is_disabled(&[0x00]));
        assert!(!startup_approved_is_disabled(&[0x02]));
        assert!(!startup_approved_is_disabled(&[0x04]));
        assert!(!startup_approved_is_disabled(&[0x06, 0, 0, 0]));
        assert!(startup_approved_is_disabled(&[0x03]));
        assert!(startup_approved_is_disabled(&[0x05]));
        assert!(startup_approved_is_disabled(&[0x07, 0, 0, 0]));

        // 缺失 / 偶数状态不标记禁用
        let backend = FakeBackend::with_value(Some(
            "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart",
        ));
        let state = status(&backend, &exe());
        assert!(state.enabled && state.matches_current);
        assert!(!state.startup_approved_disabled);

        backend.set_approved(Some(vec![0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        let enabled_state = status(&backend, &exe());
        assert!(enabled_state.enabled);
        assert!(!enabled_state.startup_approved_disabled);
        assert!(enabled_state.error.is_none());
    }

    #[test]
    fn enable_clears_startup_approved_disabled_state() {
        let backend = FakeBackend::with_value(Some(
            "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart",
        ));
        backend.set_approved(Some(vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));

        let blocked = status(&backend, &exe());
        assert!(blocked.enabled && blocked.matches_current && !blocked.stale);
        assert!(blocked.startup_approved_disabled, "奇数首字节应识别为被启动应用禁用");

        // Run 值已一致但被任务管理器「启动应用」禁用：启用操作只回写启动应用状态
        let fixed = set_enabled(&backend, &exe(), true).expect("re-enable startup approved");
        assert!(fixed.enabled && fixed.matches_current);
        assert!(!fixed.startup_approved_disabled);
        assert_eq!(backend.writes(), 0, "Run 值已一致不应重复写入");
        assert_eq!(backend.approved_writes(), 1);
        let written = backend.approved().expect("approved state written");
        assert_eq!(written, STARTUP_APPROVED_ENABLED_VALUE);
        assert_eq!(written.len(), 12);
        assert_eq!(written[0] & 0x01, 0);
    }

    #[test]
    fn startup_approved_errors_are_reported_and_do_not_fake_success() {
        // 读取失败：并入 error，不伪造「被禁用」
        let read_fail = FakeBackend {
            value: Mutex::new(Some(
                "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart".to_string(),
            )),
            fail_approved_read: true,
            ..FakeBackend::default()
        };
        let state = status(&read_fail, &exe());
        assert!(state.enabled);
        assert!(!state.startup_approved_disabled);
        assert_eq!(state.error.as_deref(), Some("模拟启动应用读取失败"));
        let err = set_enabled(&read_fail, &exe(), true).expect_err("approved read failure");
        assert!(err.to_string().contains("读取「启动应用」状态失败"));

        // 写入失败：返回可读错误，状态仍为禁用
        let write_fail = FakeBackend {
            value: Mutex::new(Some(
                "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart".to_string(),
            )),
            approved: Mutex::new(Some(vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
            fail_approved_write: true,
            ..FakeBackend::default()
        };
        assert!(status(&write_fail, &exe()).startup_approved_disabled);
        let err = set_enabled(&write_fail, &exe(), true).expect_err("approved write failure");
        assert!(err.to_string().contains("重新启用「启动应用」开关失败"));
        assert!(status(&write_fail, &exe()).startup_approved_disabled);
    }

    /// 仅在临时注册表键验证真实 Run / StartupApproved 后端（读取 / 写入 / 覆盖 / 删除 / 状态比对），
    /// 不触碰真实 `Run` 与 `StartupApproved\Run` 项，测试结束（含 panic）自动清理。
    #[cfg(windows)]
    #[test]
    fn windows_run_backend_round_trips_under_temporary_key() {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
            KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
        };

        const PARENT_KEY: &str = r"Software\LanBridge";
        const TEST_SUBKEY: &str = r"Software\LanBridge\TestAutostart";
        const TEST_APPROVED_SUBKEY: &str = r"Software\LanBridge\TestAutostartApproved";

        fn create_key(subkey: &str) -> Result<(), u32> {
            let name = wide(subkey);
            let mut key: HKEY = std::ptr::null_mut();
            // SAFETY: name 以 NUL 结尾；HKCU 子键创建在当前用户范围。
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    name.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    std::ptr::null(),
                    &mut key,
                    std::ptr::null_mut(),
                )
            };
            if rc == ERROR_SUCCESS {
                // SAFETY: key 由 RegCreateKeyExW 成功返回。
                unsafe { RegCloseKey(key) };
                Ok(())
            } else {
                Err(rc)
            }
        }

        fn delete_key(subkey: &str) {
            let name = wide(subkey);
            // SAFETY: 删除空的当前用户子键；不存在 / 非空时返回错误并忽略。
            unsafe {
                RegDeleteKeyW(HKEY_CURRENT_USER, name.as_ptr());
            }
        }

        struct TestKeyGuard {
            backend: WindowsRunBackend,
        }

        impl Drop for TestKeyGuard {
            fn drop(&mut self) {
                self.backend.cleanup_test_values();
                delete_key(TEST_SUBKEY);
                delete_key(TEST_APPROVED_SUBKEY);
                delete_key(PARENT_KEY);
            }
        }

        // 预清理（上次异常残留）
        let pre = WindowsRunBackend::for_subkeys(TEST_SUBKEY, TEST_APPROVED_SUBKEY);
        pre.cleanup_test_values();
        delete_key(TEST_SUBKEY);
        delete_key(TEST_APPROVED_SUBKEY);
        delete_key(PARENT_KEY);

        create_key(PARENT_KEY).expect("创建父键 Software\\LanBridge 失败");
        create_key(TEST_SUBKEY).expect("创建临时测试键失败");
        // StartupApproved 子键不预创建：验证键缺失 = 未禁用，写入时自动创建
        let _guard = TestKeyGuard {
            backend: WindowsRunBackend::for_subkeys(TEST_SUBKEY, TEST_APPROVED_SUBKEY),
        };
        let backend = WindowsRunBackend::for_subkeys(TEST_SUBKEY, TEST_APPROVED_SUBKEY);
        let exe = PathBuf::from(r"C:\Program Files\LanBridge\lanbridge.exe");

        assert_eq!(backend.read_value(VALUE_NAME).expect("read empty"), None);
        assert_eq!(
            backend.read_approved_state(VALUE_NAME).expect("read approved"),
            None
        );
        let initial = status(&backend, &exe);
        assert!(!initial.enabled);
        assert!(!initial.startup_approved_disabled);
        assert!(initial.error.is_none());

        let enabled = set_enabled(&backend, &exe, true).expect("enable under temp key");
        assert!(enabled.enabled && enabled.matches_current && !enabled.stale);
        assert!(!enabled.startup_approved_disabled);
        assert_eq!(
            backend.read_value(VALUE_NAME).expect("read after enable").as_deref(),
            Some("\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart")
        );

        // 手工写入旧路径 → 状态标记需修复 → 重新启用修复
        backend
            .write_value(VALUE_NAME, "\"C:\\Old\\lanbridge.exe\" --autostart")
            .expect("write stale value");
        let stale = status(&backend, &exe);
        assert!(stale.enabled && stale.stale && !stale.matches_current);

        let repaired = set_enabled(&backend, &exe, true).expect("repair under temp key");
        assert!(repaired.matches_current && !repaired.stale);

        // 模拟任务管理器「启动应用」禁用：写入奇数首字节
        backend
            .write_approved_state(VALUE_NAME, &[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .expect("write disabled approved state");
        let blocked = status(&backend, &exe);
        assert!(blocked.enabled && blocked.matches_current && !blocked.stale);
        assert!(blocked.startup_approved_disabled, "奇数首字节应识别为禁用");
        assert!(blocked.error.is_none());

        // 启用操作同时修复 StartupApproved，回读为偶数首字节
        let cleared = set_enabled(&backend, &exe, true).expect("clear approved disabled state");
        assert!(!cleared.startup_approved_disabled);
        let approved_bytes = backend
            .read_approved_state(VALUE_NAME)
            .expect("read approved after enable")
            .expect("approved value exists");
        assert_eq!(approved_bytes.len(), 12);
        assert_eq!(approved_bytes[0] & 0x01, 0);

        let disabled = set_enabled(&backend, &exe, false).expect("disable under temp key");
        assert!(!disabled.enabled);
        assert!(!disabled.startup_approved_disabled);
        assert_eq!(backend.read_value(VALUE_NAME).expect("read after disable"), None);

        // 卸载清理：真实注册表后端同时删除临时 Run 值与 StartupApproved 值
        backend
            .write_value(VALUE_NAME, "\"C:\\Old\\lanbridge.exe\" --autostart")
            .expect("write value for purge");
        backend
            .write_approved_state(VALUE_NAME, &[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .expect("write approved for purge");
        purge_entry(&backend).expect("purge under temp key");
        assert_eq!(backend.read_value(VALUE_NAME).expect("read after purge"), None);
        assert_eq!(
            backend.read_approved_state(VALUE_NAME).expect("read approved after purge"),
            None
        );
    }

    #[test]
    fn purge_entry_removes_run_and_approved_and_is_idempotent() {
        let backend = FakeBackend::with_value(Some(
            "\"C:\\Program Files\\LanBridge\\lanbridge.exe\" --autostart",
        ));
        backend.set_approved(Some(vec![0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        purge_entry(&backend).expect("purge");
        assert!(backend.current().is_none());
        assert!(backend.approved().is_none());

        // 已不存在时重复清理也成功
        purge_entry(&backend).expect("purge again");
        assert!(backend.current().is_none());
        assert!(backend.approved().is_none());
    }

    #[test]
    fn purge_entry_reports_delete_failures() {
        let fail_run = FakeBackend {
            value: Mutex::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart".to_string())),
            fail_delete: true,
            ..FakeBackend::default()
        };
        let err = purge_entry(&fail_run).expect_err("delete Run value should fail");
        assert!(err.contains("删除开机启动项失败"));

        let fail_approved = FakeBackend {
            value: Mutex::new(Some("\"C:\\Old\\lanbridge.exe\" --autostart".to_string())),
            approved: Mutex::new(Some(vec![0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
            fail_approved_delete: true,
            ..FakeBackend::default()
        };
        let err = purge_entry(&fail_approved).expect_err("delete StartupApproved should fail");
        assert!(err.contains("删除「启动应用」记录失败"));
        assert!(fail_approved.approved().is_some());
    }
}
