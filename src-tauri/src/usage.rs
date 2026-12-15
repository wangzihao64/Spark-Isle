use std::time::Duration;
use serde::Serialize;
use serde_json::Value;
use tauri::webview::WebviewWindowBuilder;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WindowEvent};

use crate::state::Shared;

/// 已登录时刷新间隔：用量是仪表数据，2 分钟足够
const POLL_MS: u64 = 120_000;
/// 未登录时快速重试：登录完成即自动收起登录窗口
const LOGIN_POLL_MS: u64 = 5_000;
const API: &str = "https://qoder.com";
const LOGIN_URL: &str = "https://qoder.com/account/usage";
const WINDOW_LABEL: &str = "usage";

/// 官方用量（与 qoder.com/account/usage 同源，近 24h 内实时）
#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageStats {
    pub today: f64,
    pub week: f64,
    pub month: f64,
    /// 本月剩余 credits（组织共享额度或套餐额度；不可得时为 None）
    pub remaining: Option<f64>,
    pub logged_in: bool,
}

/// 创建（幂等）隐藏的 Qoder 登录 webview：承载官方登录态 cookie，
/// 用户登录一次后长期有效；窗口关闭改为隐藏，cookie 持久在应用 webview 数据目录。
pub fn ensure_webview(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(WINDOW_LABEL).is_some() {
        return Ok(());
    }
    let url = Url::parse(LOGIN_URL).expect("valid login url");
    let win = WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::External(url))
        .title("Qoder 账号登录")
        .inner_size(880.0, 920.0)
        .center()
        .visible(false)
        .build()?;
    let w = win.clone();
    win.on_window_event(move |e| {
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            let _ = w.hide();
        }
    });
    Ok(())
}

/// 显示登录窗口（托盘菜单 / 首次未登录引导）
pub fn show_login(app: &AppHandle) {
    let _ = ensure_webview(app);
    let Some(w) = app.get_webview_window(WINDOW_LABEL) else { return };
    // hidden 创建时 macOS 可能未应用 inner_size，显示前强制恢复到可用的登录尺寸
    let _ = w.set_size(tauri::LogicalSize::new(880.0, 920.0));
    if let Ok(Some(m)) = w.current_monitor().or_else(|_| w.primary_monitor()) {
        let s = m.size().to_logical::<f64>(m.scale_factor());
        let x = ((s.width - 880.0) / 2.0).max(0.0);
        let y = ((s.height - 920.0) / 2.0).max(0.0);
        let _ = w.set_position(tauri::LogicalPosition::new(x, y));
    }
    let _ = w.show();
    let _ = w.set_focus();
}

/// 轮询线程：读 webview 的登录 cookie 调官方用量接口。
/// 多 agent 扩展点：其他 agent（如 Codex）将来新增各自的用量源，合并进 UsageStats。
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last: Option<UsageStats> = None;
        let mut login_prompted = false;
        loop {
            let stats = match fetch(&app) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("[usage] fetch failed: {e}");
                    UsageStats::default() // 无 cookie / 未登录 / 网络失败
                }
            };
            if stats.logged_in && app.get_webview_window(WINDOW_LABEL).is_some_and(|w| w.is_visible().unwrap_or(false)) {
                if let Some(w) = app.get_webview_window(WINDOW_LABEL) {
                    let _ = w.hide();
                }
            }
            if !stats.logged_in && !login_prompted {
                login_prompted = true;
                show_login(&app);
            }
            if last.as_ref() != Some(&stats) {
                last = Some(stats.clone());
                app.state::<Shared>().0.lock().unwrap().usage = stats.clone();
                let _ = app.emit("usage-stats", stats.clone());
            }
            std::thread::sleep(Duration::from_millis(if stats.logged_in {
                POLL_MS
            } else {
                LOGIN_POLL_MS
            }));
        }
    });
}

fn fetch(app: &AppHandle) -> Result<UsageStats, String> {
    let win = app.get_webview_window(WINDOW_LABEL).ok_or("no webview")?;
    let url = Url::parse(&format!("{API}/")).map_err(|e| e.to_string())?;
    let cookies = win.cookies_for_url(url).map_err(|e| e.to_string())?;
    if cookies.is_empty() {
        return Err("no cookie".into());
    }
    let cookie = cookies
        .iter()
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ");

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let tz = tz_offset();
    let now_day = (now_epoch_secs() + tz).div_euclid(86400);
    let start_day = now_day - 29;
    let start_ms = (start_day * 86400 - tz) * 1000;
    let end_ms = ((now_day + 1) * 86400 - tz) * 1000 - 1;
    // 近 30 天每日趋势：周/月聚合（与官网用量页同源；当日条目有聚合延迟）
    let trend: Value = get_json(
        &client,
        &cookie,
        &format!(
            "{API}/api/v1/me/cost-center/credits/daily-trend?startTime={start_ms}&endTime={end_ms}&groupBy=all"
        ),
    )?;
    let today_str = date_string(now_day);
    let week_start = date_string(now_day - 6);
    let mut week = 0.0f64;
    for item in trend.get("trend").and_then(|t| t.as_array()).into_iter().flatten() {
        let date = item.get("date").and_then(|d| d.as_str()).unwrap_or("");
        let credits = item.get("credits").and_then(|c| c.as_f64()).unwrap_or(0.0);
        if date >= week_start.as_str() && date <= today_str.as_str() {
            week += credits;
        }
    }
    let month = trend.get("total").and_then(|t| t.as_f64()).unwrap_or(0.0);

    // 今日：明细接口实时（趋势接口对当日有聚合延迟）
    let today_ms = (now_day * 86400 - tz) * 1000;
    let detail: Value = get_json(
        &client,
        &cookie,
        &format!(
            "{API}/api/v1/me/usages/big_model_credits/histories?page=1&page_size=1000&start_time={today_ms}&end_time={end_ms}&order_by=begin_at&order=-1"
        ),
    )?;
    let today = detail
        .get("summary")
        .and_then(|s| s.get("credits"))
        .and_then(|c| c.as_f64())
        .unwrap_or(0.0);

    // 本月剩余：组织成员取共享额度（shared_quota），个人套餐取 total_quota。
    // 组织接口对个人账号会 4xx，失败时回退 v2 套餐额度；两者都无有效上限则为 None。
    let remaining = get_json(
        &client,
        &cookie,
        &format!("{API}/api/v1/me/organization-shared-usages/big_model_credits"),
    )
    .ok()
    .and_then(|v| summary_remaining(&v, "shared_quota"))
    .or_else(|| {
        get_json(&client, &cookie, &format!("{API}/api/v2/me/usages/big_model_credits"))
            .ok()
            .and_then(|v| summary_remaining(&v, "total_quota"))
    });

    Ok(UsageStats {
        today,
        week,
        month,
        remaining,
        logged_in: true,
    })
}

/// 从 {"<section>": {"quota_summary": {limit_value, remaining_value}}} 取剩余额度；
/// limit_value 为 0（无额度）或 -1（不限）时不展示
fn summary_remaining(v: &Value, section: &str) -> Option<f64> {
    let q = v.get(section)?.get("quota_summary")?;
    let limit = q.get("limit_value").and_then(Value::as_f64).unwrap_or(0.0);
    let remaining = q.get("remaining_value").and_then(Value::as_f64)?;
    (limit > 0.0).then(|| remaining.max(0.0))
}

fn get_json(
    client: &reqwest::blocking::Client,
    cookie: &str,
    url: &str,
) -> Result<Value, String> {
    let resp = client
        .get(url)
        .header("cookie", cookie)
        .send()
        .map_err(|e| e.to_string())?;
    if resp.status() == reqwest::StatusCode::UNAUTHORIZED
        || resp.status() == reqwest::StatusCode::FORBIDDEN
    {
        return Err("not logged in".into());
    }
    resp.error_for_status()
        .map_err(|e| e.to_string())?
        .text()
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
}

fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 本地时区偏移（秒），用量按本地日聚合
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

/// epoch 天数 → 本地日期字符串 "YYYY-MM-DD"（civil_from_days 算法）
fn date_string(day: i64) -> String {
    let z = day + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}
