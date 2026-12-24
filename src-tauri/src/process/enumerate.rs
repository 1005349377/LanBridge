//! 本机运行进程枚举（P3-003）。
//!
//! Windows 下使用 ToolHelp 快照列出进程名与 PID，再以
//! `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW`
//! 读取完整路径；受保护进程读取失败时仅保留进程名（`path: None`），不阻断枚举。
//! 返回结果按 `(小写进程名, 小写路径)` 去重并按名称 / 路径排序。

use std::collections::HashSet;

use crate::models::process::LocalProcess;

/// 枚举本机当前运行的进程（去重、排序后的结果；失败返回可读中文原因）。
pub fn enumerate_local_processes() -> Result<Vec<LocalProcess>, String> {
    let raw = enumerate_platform()?;
    let mut processes = Vec::with_capacity(raw.len());
    let mut seen: HashSet<(String, String)> = HashSet::new();

    for process in raw {
        let name = process.name.trim().to_string();
        if name.is_empty() || process.pid == 0 {
            continue;
        }
        let path = process
            .path
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let key = (
            name.to_ascii_lowercase(),
            path.as_deref()
                .map(str::to_ascii_lowercase)
                .unwrap_or_default(),
        );
        if !seen.insert(key) {
            continue;
        }
        processes.push(LocalProcess {
            name,
            path,
            pid: process.pid,
        });
    }

    processes.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| {
                let left_path = left
                    .path
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let right_path = right
                    .path
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                left_path.cmp(&right_path)
            })
            .then_with(|| left.pid.cmp(&right.pid))
    });
    Ok(processes)
}

struct RawProcess {
    name: String,
    path: Option<String>,
    pid: u32,
}

#[cfg(windows)]
fn enumerate_platform() -> Result<Vec<RawProcess>, String> {
    use std::mem::size_of;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    fn os_error() -> String {
        let code = unsafe { GetLastError() };
        std::io::Error::from_raw_os_error(code as i32).to_string()
    }

    fn read_process_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 32768];
        let mut len = buffer.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) };
        unsafe {
            CloseHandle(handle);
        }
        if ok == 0 || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buffer[..len as usize])
            .trim()
            .to_string();
        if path.is_empty() {
            None
        } else {
            Some(path)
        }
    }

    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
        return Err(format!("枚举本机进程失败：{}", os_error()));
    }

    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
    if ok == 0 {
        let message = os_error();
        unsafe {
            CloseHandle(snapshot);
        }
        return Err(format!("读取本机进程列表失败：{message}"));
    }

    let mut processes = Vec::new();
    while ok != 0 {
        let end = entry
            .szExeFile
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
        let pid = entry.th32ProcessID;
        processes.push(RawProcess {
            path: read_process_path(pid),
            name,
            pid,
        });
        ok = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    unsafe {
        CloseHandle(snapshot);
    }
    Ok(processes)
}

#[cfg(not(windows))]
fn enumerate_platform() -> Result<Vec<RawProcess>, String> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn enumerates_current_process_with_unique_sorted_entries() {
        let processes = enumerate_local_processes().expect("enumerate local processes");
        assert!(!processes.is_empty(), "本机进程列表不应为空");

        let current_exe = std::env::current_exe().expect("current exe path");
        let current_name = current_exe
            .file_name()
            .and_then(|name| name.to_str())
            .expect("current exe name")
            .to_ascii_lowercase();
        let current_pid = std::process::id();
        let current_canonical = std::fs::canonicalize(&current_exe)
            .unwrap_or_else(|_| current_exe.clone())
            .to_string_lossy()
            .to_ascii_lowercase();

        let me = processes
            .iter()
            .find(|process| {
                process.pid == current_pid && process.name.to_ascii_lowercase() == current_name
            })
            .expect("当前测试进程应出现在枚举结果中");
        assert!(me.path.is_some(), "当前进程完整路径应可读取");
        let path_lower = me.path.as_deref().unwrap().to_ascii_lowercase();
        assert!(
            path_lower == current_canonical || path_lower.ends_with(&current_name),
            "路径应与当前可执行文件匹配：{}",
            me.path.as_deref().unwrap_or("")
        );

        // 去重：不存在相同（名称 + 路径）的多条记录
        let mut keys = HashSet::new();
        for process in &processes {
            assert!(!process.name.is_empty());
            assert!(!process.name.chars().any(char::is_control));
            if let Some(path) = &process.path {
                assert!(!path.chars().any(char::is_control));
            }
            let key = (
                process.name.to_ascii_lowercase(),
                process
                    .path
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default(),
            );
            assert!(keys.insert(key), "进程列表不应有重复项");
        }

        // 排序：按小写名称非降序
        let names: Vec<String> = processes
            .iter()
            .map(|process| process.name.to_ascii_lowercase())
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_returns_empty_list() {
        assert!(enumerate_local_processes().unwrap().is_empty());
    }
}
