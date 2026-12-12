use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::Shared;

const POLL_MS: u64 = 2000;
/// 统计窗口：近 30 天内修改过的会话文件（月口径需要）
const WINDOW_SECS: u64 = 30 * 24 * 3600;

/// 真实用量：Qoder 按 credits 计费（转录 message.usage.credits 为每条
/// assistant 消息的真实扣费；token 字段官方恒为 0，不可用）。
#[derive(Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageStats {
    /// 今日（本地日）credits
    pub today: f64,
    /// 近 7 个本地日 credits
    pub week: f64,
    /// 近 30 个本地日 credits
    pub month: f64,
    /// 近 30 天 assistant 轮数（按 message.id 去重）
    pub turns: u64,
}

struct FileStats {
    offset: u64,
    /// 本地日（epoch 天数）→ credits
    dates: HashMap<i64, f64>,
    ids: HashSet<String>,
}

impl FileStats {
    fn new() -> Self {
        Self {
            offset: 0,
            dates: HashMap::new(),
            ids: HashSet::new(),
        }
    }
}

/// 扫描线程：增量读取转录新行，按本地日聚合计费。
/// 多 agent 扩展点：为后续 Codex 等新增扫描源，归一化为同一份 UsageStats。
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut files: HashMap<PathBuf, FileStats> = HashMap::new();
        let tz = tz_offset();
        let mut last: Option<UsageStats> = None;
        loop {
            let stats = scan(&mut files, tz);
            if last != Some(stats) {
                last = Some(stats);
                app.state::<Shared>().0.lock().unwrap().usage = stats;
                let _ = app.emit("usage-stats", stats);
            }
            std::thread::sleep(Duration::from_millis(POLL_MS));
        }
    });
}

fn scan(files: &mut HashMap<PathBuf, FileStats>, tz: i64) -> UsageStats {
    let Some(root) = projects_root() else { return UsageStats::default() };
    let now_secs = now_epoch_secs();
    let cutoff = now_secs.saturating_sub(WINDOW_SECS as i64);
    let mut keep: HashSet<PathBuf> = HashSet::new();
    let Ok(dirs) = fs::read_dir(root) else { return UsageStats::default() };
    for dir in dirs.flatten() {
        let Ok(entries) = fs::read_dir(dir.path()) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let Ok(mtime) = meta.modified() else { continue };
            let recent = mtime
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64 >= cutoff)
                .unwrap_or(false);
            if !recent {
                continue;
            }
            keep.insert(path.clone());
            let st = files.entry(path.clone()).or_insert_with(FileStats::new);
            let len = meta.len();
            if len < st.offset {
                *st = FileStats::new(); // 文件被截断重写（会话重建）：重算
            }
            if len > st.offset {
                if let Some((lines, next)) = read_new_lines(&path, st.offset) {
                    st.offset = next;
                    for line in lines {
                        add_line(st, &line, tz);
                    }
                }
            }
        }
    }
    files.retain(|p, _| keep.contains(p));

    let today = (now_secs + tz).div_euclid(86400);
    let mut stats = UsageStats::default();
    for st in files.values() {
        for (day, credits) in &st.dates {
            let age = today - day;
            if age < 0 {
                continue; // 未来时间戳（时钟偏差）不计入窗口
            }
            if age < 30 {
                stats.month += credits;
            }
            if age < 7 {
                stats.week += credits;
            }
            if age == 0 {
                stats.today += credits;
            }
        }
        stats.turns += st.ids.len() as u64;
    }
    stats
}

fn add_line(st: &mut FileStats, line: &str, tz: i64) {
    // 快速跳过不含计费字段的行（user 行、旧格式行等）
    if !line.contains("\"credits\"") {
        return;
    }
    let Ok(v) = serde_json::from_str::<Value>(line) else { return };
    if v.get("type").and_then(|t| t.as_str()) != Some("assistant") {
        return;
    }
    let Some(msg) = v.get("message") else { return };
    if let Some(id) = msg.get("id").and_then(|i| i.as_str()) {
        st.ids.insert(id.to_string());
    }
    let credits = msg
        .get("usage")
        .and_then(|u| u.get("credits"))
        .and_then(|c| c.as_f64())
        .unwrap_or(0.0);
    if credits <= 0.0 {
        return;
    }
    let Some(day) = v
        .get("timestamp")
        .and_then(|t| t.as_str())
        .and_then(|t| local_day(t, tz))
    else {
        return;
    };
    *st.dates.entry(day).or_insert(0.0) += credits;
}

/// ISO8601 UTC（"2026-12-12T10:18:48.165Z"）→ 本地日（epoch 天数）
fn local_day(ts: &str, tz: i64) -> Option<i64> {
    let y: i64 = ts.get(0..4)?.parse().ok()?;
    let m: i64 = ts.get(5..7)?.parse().ok()?;
    let d: i64 = ts.get(8..10)?.parse().ok()?;
    let h: i64 = ts.get(11..13)?.parse().ok()?;
    let mi: i64 = ts.get(14..16)?.parse().ok()?;
    let s: i64 = ts.get(17..19)?.parse().ok()?;
    let secs = days_from_civil(y, m, d) * 86400 + h * 3600 + mi * 60 + s;
    Some((secs + tz).div_euclid(86400))
}

/// 公历日期 → epoch 天数（Howard Hinnant 算法）
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 本地时区偏移（秒）；统计按本地日聚合
fn tz_offset() -> i64 {
    #[cfg(unix)]
    unsafe {
        let now = now_epoch_secs() as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm) == std::ptr::null_mut() {
            return 0;
        }
        tm.tm_gmtoff
    }
    #[cfg(not(unix))]
    {
        0
    }
}

fn projects_root() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".qoder/projects"))
}

/// 读取 [offset, 最后一个换行符] 之间的完整行；末尾半行留给下次轮询
fn read_new_lines(path: &Path, offset: u64) -> Option<(Vec<String>, u64)> {
    let mut f = fs::File::open(path).ok()?;
    if f.seek(SeekFrom::Start(offset)).ok()? != offset {
        let _ = f.seek(SeekFrom::Start(0));
    }
    let mut buf = String::new();
    f.read_to_string(&mut buf).ok()?;
    let consumed = buf.rfind('\n').map(|i| i + 1).unwrap_or(0);
    if consumed == 0 {
        return None;
    }
    let lines: Vec<String> = buf[..consumed].lines().map(str::to_string).collect();
    Some((lines, offset + consumed as u64))
}
