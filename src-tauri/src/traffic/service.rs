//! 流量统计服务（P4-005）。
//!
//! 数据来源与边界：
//! - 实时上行 / 下行速率与本次核心累计（`upTotal` / `downTotal`）来自运行中 Mihomo
//!   Controller `GET /traffic` 的每秒 chunked JSON 推送（实测 v1.19.35），只读取
//!   `up` / `down` / `upTotal` / `downTotal` 四个数值字段；
//! - 每个 tick 的增量同时累加到分钟桶（`period_type = 'minute'`）与本地自然日桶
//!   （`period_type = 'day'`），写入本地 SQLite `traffic_stats`（单事务两条 UPSERT）；
//!   不保存连接、域名、进程或凭据明细；
//! - 分钟桶保留最近 24 小时（后台连接核心时清理更早的分钟行），日桶长期保留；
//! - 核心未运行 / Controller 不可达 / 流中断时返回 `running=false` 或 `ready=false`
//!   与可读原因，速率清零、本次核心累计清零，但今日累计与历史仍从数据库读取；
//! - 后台采样任务每 500 ms 检查核心状态，在运行中自动连接 `/traffic` 并在断开后重连；
//!   3 秒未收到 tick 视为超时。

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::Deserialize;
use tauri::Manager;

use crate::core::error::AppResult;
use crate::core::time::now_ms;
use crate::database::Database;
use crate::mihomo::controller::ControllerClient;
use crate::mihomo::process::MihomoProcessManager;
use crate::models::traffic::{TrafficBucket, TrafficState};

/// 分钟桶长度（毫秒）。
pub const MINUTE_MS: u64 = 60_000;
/// 自然日长度（毫秒）。
pub const DAY_MS: u64 = 86_400_000;
/// 返回给界面的最近分钟桶数量（含当前分钟）。
pub const TRAFFIC_HISTORY_MINUTES: usize = 30;
/// 分钟明细保留时长（后台清理更早的分钟桶；日桶不受影响）。
pub const MINUTE_RETENTION_MS: u64 = 24 * 60 * 60 * 1000;
/// `/traffic` 空闲超时：超过该时长未收到 tick 视为流异常并重连。
pub const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(3);
/// 单行 tick 最大长度（正常约 60 字节；超出丢弃，避免异常流撑大缓冲）。
const MAX_TICK_LINE_BYTES: usize = 1024;
/// 未换行缓冲上限（超出清空）。
const MAX_TRAFFIC_BUFFER_BYTES: usize = 8192;
/// 核心未运行 / 等待重连时的轮询间隔。
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(500);
/// 流断开后的重连间隔。
const RECONNECT_INTERVAL: Duration = Duration::from_millis(400);

/// 一次 `/traffic` 推送（仅白名单数值字段）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrafficTick {
    /// 上一秒上行字节数（字节/秒）
    pub up: u64,
    /// 上一秒下行字节数（字节/秒）
    pub down: u64,
    /// 本次核心累计上行字节数
    pub up_total: u64,
    /// 本次核心累计下行字节数
    pub down_total: u64,
}

#[derive(Debug, Deserialize)]
struct RawTrafficTick {
    up: u64,
    down: u64,
    #[serde(rename = "upTotal")]
    up_total: u64,
    #[serde(rename = "downTotal")]
    down_total: u64,
}

/// 解析一行 `/traffic` JSON；只读取四个数值字段，忽略其余字段。
///
/// 超长、非 JSON、缺字段、负数 / 非整数均返回 `None`（该行被丢弃，不影响后续行）。
pub fn parse_traffic_tick(line: &str) -> Option<TrafficTick> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_TICK_LINE_BYTES {
        return None;
    }
    let raw: RawTrafficTick = serde_json::from_str(trimmed).ok()?;
    Some(TrafficTick {
        up: raw.up,
        down: raw.down,
        up_total: raw.up_total,
        down_total: raw.down_total,
    })
}

/// 进程内流量采样实时状态（由后台采样任务更新，查询命令只读）。
#[derive(Default)]
struct TrafficRuntime {
    running: bool,
    ready: bool,
    upload_rate_bytes_per_sec: u64,
    download_rate_bytes_per_sec: u64,
    session_upload_bytes: u64,
    session_download_bytes: u64,
    last_sample_at_ms: Option<u64>,
    message: Option<String>,
}

/// 流量统计共享状态（Tauri `manage` 单例）。
pub struct TrafficManager {
    inner: Mutex<TrafficRuntime>,
}

impl Default for TrafficManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TrafficManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(TrafficRuntime::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, TrafficRuntime> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// 整分钟起点（Unix 毫秒）。
pub fn minute_start_ms(now_ms: u64) -> u64 {
    now_ms - now_ms % MINUTE_MS
}

/// 本地自然日起点（Unix 毫秒）。
///
/// Windows 经 `GetLocalTime` 取本地日期时间并换算与 UTC 的偏移；非 Windows 或系统时间
/// 异常时回退 UTC 日。仅用于流量统计的「今日」分桶，不参与任何安全判断。
pub fn local_day_start_ms(now_ms: u64) -> u64 {
    #[cfg(windows)]
    {
        if let Some(start) = windows_local_day_start_ms(now_ms) {
            return start;
        }
    }
    utc_day_start_ms(now_ms)
}

fn utc_day_start_ms(now_ms: u64) -> u64 {
    now_ms - now_ms % DAY_MS
}

#[cfg(windows)]
fn windows_local_day_start_ms(now_ms: u64) -> Option<u64> {
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // 同一时刻读取本地时间与 UTC 时间以计算当前时区偏移（不依赖传入时间戳与真实时钟的差值）
    let utc_now_ms = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis();
    let utc_now_ms = i64::try_from(utc_now_ms).ok()?;
    unsafe { GetLocalTime(&mut local) };
    if local.wYear < 1970 || !(1..=12).contains(&local.wMonth) || local.wDay == 0 {
        return None;
    }
    let now_i64 = i64::try_from(now_ms).ok()?;
    let days = days_from_civil(
        i64::from(local.wYear),
        u32::from(local.wMonth),
        u32::from(local.wDay),
    );
    let local_wall_ms = days
        .checked_mul(DAY_MS as i64)?
        .checked_add(
            i64::from(local.wHour) * 3_600_000
                + i64::from(local.wMinute) * 60_000
                + i64::from(local.wSecond) * 1000
                + i64::from(local.wMilliseconds),
        )?;
    // 两次系统调用之间存在毫秒级抖动：现代时区偏移均为整分钟，四舍五入到分钟消除抖动
    let raw_offset = local_wall_ms.checked_sub(utc_now_ms)?;
    let offset_ms = round_to_minute(raw_offset);
    let local_ms = now_i64.checked_add(offset_ms)?;
    let local_day_ms = local_ms - local_ms.rem_euclid(DAY_MS as i64);
    let start = local_day_ms.checked_sub(offset_ms)?;
    Some(start.max(0) as u64)
}

/// 把毫秒偏移四舍五入到整分钟（正负偏移对称处理）。
fn round_to_minute(ms: i64) -> i64 {
    if ms >= 0 {
        ((ms + 30_000) / 60_000) * 60_000
    } else {
        -((-ms + 30_000) / 60_000) * 60_000
    }
}

/// 公历日期到 1970-01-01 的天数（Howard Hinnant `days_from_civil`）。
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400;
    let month_prime = if month > 2 {
        i64::from(month) - 3
    } else {
        i64::from(month) + 9
    };
    let day_of_year = (153 * month_prime + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// 标记「`/traffic` 流已连接」：核心运行中、实时采样就绪、清空错误。
pub fn mark_stream_connected(manager: &TrafficManager) {
    let mut rt = manager.lock();
    rt.running = true;
    rt.ready = true;
    rt.upload_rate_bytes_per_sec = 0;
    rt.download_rate_bytes_per_sec = 0;
    rt.message = None;
}

/// 标记「核心运行中但实时流不可用」（连接失败 / 超时 / 断开）；保留今日累计与历史。
pub fn mark_stream_down(manager: &TrafficManager, message: &str) {
    let mut rt = manager.lock();
    rt.ready = false;
    rt.upload_rate_bytes_per_sec = 0;
    rt.download_rate_bytes_per_sec = 0;
    rt.message = Some(message.to_string());
}

/// 标记「核心未运行」：速率与本次核心累计清零，今日累计 / 历史由数据库继续提供。
pub fn mark_not_running(manager: &TrafficManager) {
    let mut rt = manager.lock();
    rt.running = false;
    rt.ready = false;
    rt.upload_rate_bytes_per_sec = 0;
    rt.download_rate_bytes_per_sec = 0;
    rt.session_upload_bytes = 0;
    rt.session_download_bytes = 0;
    rt.message = Some("Mihomo 核心未运行".to_string());
}

/// 清空内存采样状态（`reset_app_data("all")` 清空流量汇总后调用）。
pub fn reset_runtime(manager: &TrafficManager) {
    *manager.lock() = TrafficRuntime::default();
}

/// 应用一次核心 tick：写入分钟 + 自然日聚合桶并更新实时状态。
///
/// 数据库写入失败时仍更新实时速率与本次核心累计，并在 `message` 标注可读错误；
/// 下一次成功写入后错误自动清除。
pub fn apply_tick(
    manager: &TrafficManager,
    db: &Database,
    tick: TrafficTick,
    now_ms: u64,
) -> Result<(), String> {
    let minute_start = minute_start_ms(now_ms);
    let day_start = local_day_start_ms(now_ms);
    let db_result = crate::database::traffic::add_traffic(
        db,
        minute_start,
        day_start,
        tick.up,
        tick.down,
    )
    .map_err(|err| err.to_string());

    let mut rt = manager.lock();
    rt.running = true;
    rt.ready = true;
    rt.upload_rate_bytes_per_sec = tick.up;
    rt.download_rate_bytes_per_sec = tick.down;
    rt.session_upload_bytes = tick.up_total;
    rt.session_download_bytes = tick.down_total;
    rt.last_sample_at_ms = Some(now_ms);
    rt.message = db_result
        .as_ref()
        .err()
        .map(|err| format!("流量汇总写入数据库失败：{err}"));
    db_result
}

/// 组装流量统计状态：实时状态 + 今日累计（日桶）+ 最近 30 个分钟桶（缺省补 0）。
pub fn get_state(manager: &TrafficManager, db: &Database, now_ms: u64) -> AppResult<TrafficState> {
    let snapshot = {
        let rt = manager.lock();
        (
            rt.running,
            rt.ready,
            rt.upload_rate_bytes_per_sec,
            rt.download_rate_bytes_per_sec,
            rt.session_upload_bytes,
            rt.session_download_bytes,
            rt.last_sample_at_ms,
            rt.message.clone(),
        )
    };
    let (
        running,
        ready,
        upload_rate_bytes_per_sec,
        download_rate_bytes_per_sec,
        session_upload_bytes,
        session_download_bytes,
        last_sample_at_ms,
        message,
    ) = snapshot;

    let day_start = local_day_start_ms(now_ms);
    let (today_upload_bytes, today_download_bytes) =
        crate::database::traffic::day_totals(db, day_start)?;

    let current_minute = minute_start_ms(now_ms);
    let range_start = current_minute.saturating_sub(MINUTE_MS * (TRAFFIC_HISTORY_MINUTES as u64 - 1));
    let rows = crate::database::traffic::minute_rows_since(db, range_start)?;
    let mut by_start: HashMap<u64, (u64, u64)> = rows
        .into_iter()
        .map(|row| (row.period_start_ms, (row.upload_bytes, row.download_bytes)))
        .collect();
    let mut recent_minutes = Vec::with_capacity(TRAFFIC_HISTORY_MINUTES);
    for index in 0..TRAFFIC_HISTORY_MINUTES {
        let period_start_ms = range_start + index as u64 * MINUTE_MS;
        let (upload_bytes, download_bytes) = by_start.remove(&period_start_ms).unwrap_or((0, 0));
        recent_minutes.push(TrafficBucket {
            period_start_ms,
            upload_bytes,
            download_bytes,
        });
    }

    Ok(TrafficState {
        running,
        ready,
        upload_rate_bytes_per_sec,
        download_rate_bytes_per_sec,
        session_upload_bytes,
        session_download_bytes,
        today_upload_bytes,
        today_download_bytes,
        recent_minutes,
        last_sample_at_ms,
        updated_at_ms: now_ms,
        message,
    })
}

/// 启动后台流量采样任务（`setup` 中调用；随应用退出结束）。
pub fn spawn_sampler(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        sampler_loop(app).await;
    });
}

enum StreamOutcome {
    Closed,
    Failed(String),
}

async fn sampler_loop(app: tauri::AppHandle) {
    loop {
        let client = {
            let manager = app.state::<MihomoProcessManager>();
            if !manager.status().running {
                let traffic = app.state::<TrafficManager>();
                mark_not_running(&traffic);
                None
            } else {
                match crate::mihomo::proxies::resolve_client(&manager) {
                    Ok(client) => Some(client),
                    Err(message) => {
                        let traffic = app.state::<TrafficManager>();
                        mark_stream_down(&traffic, &message);
                        None
                    }
                }
            }
        };

        let Some(client) = client else {
            tokio::time::sleep(IDLE_POLL_INTERVAL).await;
            continue;
        };

        // 每次连接前清理超过保留期的分钟桶（日桶长期保留）
        {
            let db = app.state::<Database>();
            let cutoff = now_ms().saturating_sub(MINUTE_RETENTION_MS);
            let _ = crate::database::traffic::prune_minute_rows(&db, cutoff);
        }

        let outcome = stream_ticks(&app, &client).await;
        {
            let traffic = app.state::<TrafficManager>();
            match outcome {
                StreamOutcome::Closed => {
                    mark_stream_down(&traffic, "流量采样连接已断开，正在重连…")
                }
                StreamOutcome::Failed(message) => mark_stream_down(&traffic, &message),
            }
        }
        tokio::time::sleep(RECONNECT_INTERVAL).await;
    }
}

/// 连接 `/traffic` 并逐行处理 tick，直到流结束 / 出错 / 空闲超时。
async fn stream_ticks(app: &tauri::AppHandle, client: &ControllerClient) -> StreamOutcome {
    let mut response = match client.open_traffic_stream().await {
        Ok(response) => response,
        Err(err) => return StreamOutcome::Failed(format!("流量采样连接失败：{err}")),
    };
    {
        let traffic = app.state::<TrafficManager>();
        mark_stream_connected(&traffic);
    }

    let mut buffer = String::new();
    loop {
        let chunk = match tokio::time::timeout(STREAM_IDLE_TIMEOUT, response.chunk()).await {
            Err(_) => {
                return StreamOutcome::Failed(format!(
                    "流量采样超时（核心 {} 秒未推送流量数据）",
                    STREAM_IDLE_TIMEOUT.as_secs()
                ))
            }
            Ok(Err(err)) => {
                return StreamOutcome::Failed(format!(
                    "流量采样读取失败：{}",
                    err.without_url()
                ))
            }
            Ok(Ok(None)) => return StreamOutcome::Closed,
            Ok(Ok(Some(bytes))) => bytes,
        };

        buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(position) = buffer.find('\n') {
            let line: String = buffer.drain(..=position).collect();
            let Some(tick) = parse_traffic_tick(&line) else {
                continue;
            };
            let traffic = app.state::<TrafficManager>();
            let db = app.state::<Database>();
            let _ = apply_tick(&traffic, &db, tick, now_ms());
        }
        if buffer.len() > MAX_TRAFFIC_BUFFER_BYTES {
            buffer.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::traffic::{day_totals, minute_rows_since};
    use crate::database::traffic::TrafficRow;

    fn open_db(tag: &str) -> (Database, std::path::PathBuf) {
        let dir = crate::database::unique_temp_dir(tag);
        let db = Database::open(&dir).expect("open db");
        (db, dir)
    }

    fn tick(up: u64, down: u64, up_total: u64, down_total: u64) -> TrafficTick {
        TrafficTick {
            up,
            down,
            up_total,
            down_total,
        }
    }

    #[test]
    fn parses_whitelisted_tick_fields_and_rejects_bad_lines() {
        let parsed = parse_traffic_tick(
            r#"{"up":12,"down":340,"upTotal":1000,"downTotal":20000}"#,
        )
        .expect("valid tick");
        assert_eq!(parsed, tick(12, 340, 1000, 20000));

        let with_extra = parse_traffic_tick(
            r#"{"up":0,"down":0,"upTotal":5,"downTotal":6,"unknown":"ignored","nested":{"a":1}}"#,
        )
        .expect("extra fields ignored");
        assert_eq!(with_extra, tick(0, 0, 5, 6));

        // 行首尾空白由解析函数处理
        assert_eq!(
            parse_traffic_tick("  {\"up\":1,\"down\":2,\"upTotal\":3,\"downTotal\":4}\r  "),
            Some(tick(1, 2, 3, 4))
        );
        // 零值合法
        assert_eq!(
            parse_traffic_tick(r#"{"up":0,"down":0,"upTotal":0,"downTotal":0}"#),
            Some(tick(0, 0, 0, 0))
        );

        for bad in [
            "",
            "   ",
            "not json",
            "[]",
            "{}",
            r#"{"up":1,"down":2,"upTotal":3}"#,
            r#"{"up":-1,"down":2,"upTotal":3,"downTotal":4}"#,
            r#"{"up":"1","down":2,"upTotal":3,"downTotal":4}"#,
            r#"{"up":1.5,"down":2,"upTotal":3,"downTotal":4}"#,
            r#"{"up":1,"down":2,"upTotal":3,"downTotal":4} trailing"#,
        ] {
            assert!(parse_traffic_tick(bad).is_none(), "should reject: {bad:?}");
        }

        let too_long = format!(
            "{{\"up\":1,\"down\":2,\"upTotal\":3,\"downTotal\":4,\"pad\":\"{}\"}}",
            "x".repeat(MAX_TICK_LINE_BYTES)
        );
        assert!(parse_traffic_tick(&too_long).is_none(), "超长行丢弃");
    }

    #[test]
    fn minute_and_local_day_buckets_are_aligned() {
        let now = now_ms();
        assert_eq!(minute_start_ms(now) % MINUTE_MS, 0);
        assert!(minute_start_ms(now) <= now);
        assert!(now - minute_start_ms(now) < MINUTE_MS);

        let day = local_day_start_ms(now);
        assert!(day <= now, "本地日起点不应晚于当前时间");
        assert!(now - day < DAY_MS, "本地日起点应落在当前自然日内");
        assert_eq!(day % 1000, 0, "现代时区偏移为整分钟，日起点毫秒部分为 0");
        assert_eq!(local_day_start_ms(day + 1000), day, "同一天内任意时刻起点一致");
        assert_eq!(
            local_day_start_ms(day + DAY_MS - 1000),
            day,
            "当天最后一秒仍属同一天"
        );
        // UTC 日兜底实现保持单调与对齐
        assert_eq!(utc_day_start_ms(0), 0);
        assert_eq!(utc_day_start_ms(DAY_MS + 123), DAY_MS);
    }

    #[test]
    fn apply_tick_updates_live_state_today_totals_and_recent_minutes() {
        let (db, dir) = open_db("traffic-service");
        let manager = TrafficManager::new();
        let now = now_ms();
        let day = local_day_start_ms(now);
        let base = day + 12 * 3_600_000 + 5 * 60_000 + 10_000;
        let minute = minute_start_ms(base);

        mark_stream_connected(&manager);
        let connected = get_state(&manager, &db, base).expect("connected state");
        assert!(connected.running && connected.ready);
        assert_eq!(connected.upload_rate_bytes_per_sec, 0);
        assert_eq!(connected.download_rate_bytes_per_sec, 0);
        assert_eq!(connected.today_upload_bytes, 0);
        assert_eq!(connected.today_download_bytes, 0);
        assert_eq!(connected.recent_minutes.len(), TRAFFIC_HISTORY_MINUTES);
        assert_eq!(connected.recent_minutes.last().unwrap().period_start_ms, minute);
        assert!(connected.recent_minutes.iter().all(|b| b.upload_bytes == 0));
        assert!(connected.message.is_none());
        assert_eq!(connected.last_sample_at_ms, None);

        apply_tick(&manager, &db, tick(100, 900, 100, 900), base).expect("tick 1");
        apply_tick(&manager, &db, tick(40, 600, 140, 1500), base + 1000).expect("tick 2");

        let state = get_state(&manager, &db, base + 1200).expect("state");
        assert!(state.running && state.ready);
        assert_eq!(state.upload_rate_bytes_per_sec, 40);
        assert_eq!(state.download_rate_bytes_per_sec, 600);
        assert_eq!(state.session_upload_bytes, 140);
        assert_eq!(state.session_download_bytes, 1500);
        assert_eq!(state.today_upload_bytes, 140);
        assert_eq!(state.today_download_bytes, 1500);
        assert_eq!(state.last_sample_at_ms, Some(base + 1000));
        assert!(state.message.is_none());
        let last = state.recent_minutes.last().expect("current minute bucket");
        assert_eq!(last.period_start_ms, minute);
        assert_eq!(last.upload_bytes, 140);
        assert_eq!(last.download_bytes, 1500);
        assert!(state.recent_minutes[..TRAFFIC_HISTORY_MINUTES - 1]
            .iter()
            .all(|b| b.upload_bytes == 0 && b.download_bytes == 0));

        // 跨入下一分钟：旧分钟桶保留，新分钟桶独立累计，日桶继续累加
        let next = base + MINUTE_MS;
        apply_tick(&manager, &db, tick(10, 20, 150, 1520), next).expect("tick next minute");
        let state = get_state(&manager, &db, next + 500).expect("state next");
        assert_eq!(state.today_upload_bytes, 150);
        assert_eq!(state.today_download_bytes, 1520);
        assert_eq!(state.recent_minutes.len(), TRAFFIC_HISTORY_MINUTES);
        assert_eq!(
            state.recent_minutes[TRAFFIC_HISTORY_MINUTES - 2].period_start_ms,
            minute
        );
        assert_eq!(
            state.recent_minutes[TRAFFIC_HISTORY_MINUTES - 2].download_bytes,
            1500
        );
        assert_eq!(
            state.recent_minutes[TRAFFIC_HISTORY_MINUTES - 1].period_start_ms,
            minute + MINUTE_MS
        );
        assert_eq!(
            state.recent_minutes[TRAFFIC_HISTORY_MINUTES - 1].download_bytes,
            20
        );

        // 数据库内容与状态一致：两条分钟行 + 一条日行
        assert_eq!(day_totals(&db, day).expect("day"), (150, 1520));
        let rows = minute_rows_since(&db, minute).expect("minutes");
        assert_eq!(
            rows,
            vec![
                TrafficRow {
                    period_start_ms: minute,
                    upload_bytes: 140,
                    download_bytes: 1500,
                },
                TrafficRow {
                    period_start_ms: minute + MINUTE_MS,
                    upload_bytes: 10,
                    download_bytes: 20,
                },
            ]
        );

        // 核心停止：速率与会话累计清零，今日累计与历史保留，给出可读提示
        mark_not_running(&manager);
        let stopped = get_state(&manager, &db, next + 1000).expect("stopped state");
        assert!(!stopped.running);
        assert!(!stopped.ready);
        assert_eq!(stopped.upload_rate_bytes_per_sec, 0);
        assert_eq!(stopped.download_rate_bytes_per_sec, 0);
        assert_eq!(stopped.session_upload_bytes, 0);
        assert_eq!(stopped.session_download_bytes, 0);
        assert_eq!(stopped.today_upload_bytes, 150);
        assert_eq!(stopped.today_download_bytes, 1520);
        assert!(stopped.message.as_deref().unwrap_or("").contains("未运行"));
        assert_eq!(stopped.last_sample_at_ms, Some(next));

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stream_down_and_reset_clear_live_metrics_only() {
        let (db, dir) = open_db("traffic-stream-down");
        let manager = TrafficManager::new();
        let now = now_ms();
        let day = local_day_start_ms(now);
        let base = day + 10_000;

        apply_tick(&manager, &db, tick(5, 7, 5, 7), base).expect("tick");
        mark_stream_down(&manager, "流量采样超时（核心 3 秒未推送流量数据）");
        let state = get_state(&manager, &db, base + 400).expect("state down");
        assert!(state.running, "核心仍运行");
        assert!(!state.ready);
        assert_eq!(state.upload_rate_bytes_per_sec, 0);
        assert_eq!(state.download_rate_bytes_per_sec, 0);
        assert_eq!(state.session_download_bytes, 7, "会话累计保留最近一次核心数据");
        assert_eq!(state.today_download_bytes, 7, "今日累计来自数据库");
        assert_eq!(
            state.message.as_deref(),
            Some("流量采样超时（核心 3 秒未推送流量数据）")
        );

        // 流恢复后错误清除
        mark_stream_connected(&manager);
        let reconnected = get_state(&manager, &db, base + 800).expect("reconnected");
        assert!(reconnected.ready);
        assert!(reconnected.message.is_none());

        // 重置内存态（all 重置后）：今日累计仍由数据库决定，状态回到默认未运行
        reset_runtime(&manager);
        let cleared = get_state(&manager, &db, base + 900).expect("reset state");
        assert!(!cleared.running);
        assert!(!cleared.ready);
        assert_eq!(cleared.session_download_bytes, 0);
        assert_eq!(cleared.last_sample_at_ms, None);
        assert!(cleared.message.is_none());
        assert_eq!(cleared.today_download_bytes, 7, "数据库未清空时仍显示已持久化值");

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_tick_db_failure_keeps_live_rates_and_reports_message() {
        let (db, dir) = open_db("traffic-db-fail");
        let manager = TrafficManager::new();
        let now = now_ms();
        let base = local_day_start_ms(now) + 30_000;

        // 删除表模拟写入失败（不修改产品逻辑）
        {
            let conn = db.lock();
            conn.execute("DROP TABLE traffic_stats", []).expect("drop table");
        }
        let err = apply_tick(&manager, &db, tick(9, 11, 9, 11), base)
            .expect_err("写库失败应返回错误");
        assert!(!err.is_empty());
        {
            let rt = manager.lock();
            assert_eq!(rt.upload_rate_bytes_per_sec, 9, "写库失败仍更新实时速率");
            assert_eq!(rt.download_rate_bytes_per_sec, 11);
            assert_eq!(rt.session_download_bytes, 11, "本次核心累计仍来自核心 tick");
            assert!(rt.ready, "流本身仍然就绪");
            assert!(
                rt.message
                    .as_deref()
                    .unwrap_or("")
                    .contains("流量汇总写入数据库失败"),
                "message: {:?}",
                rt.message
            );
        }

        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
