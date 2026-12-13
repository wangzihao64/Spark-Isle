use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use crate::state::Shared;
use crate::window;

const POLL_MS: u64 = 120;
const GRACE_MS: u64 = 1500;
const SCREEN_CACHE_MS: u64 = 2000;

/// 光标轮询线程：热区弹出 / 离开收起。
/// 依赖宿主侧原生光标坐标（macOS 隐藏窗口重现于静止光标下不补发悬停事件，
/// 前端 mouseenter 方案会失效，必须在 Rust 侧轮询）。
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut screens_cache = window::screens(&app);
        let mut cache_at = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(POLL_MS));
            if cache_at.elapsed() > Duration::from_millis(SCREEN_CACHE_MS) {
                screens_cache = window::screens(&app);
                cache_at = Instant::now();
            }
            let Ok(pos) = app.cursor_position() else { continue };
            let Some(window) = app.get_webview_window("main") else { continue };
            let state = app.state::<Shared>();
            let (visible, ui_state, hold, suppress, hover_on, idle_show, in_grace, ready, island_w) = {
                let rt = state.0.lock().unwrap();
                (
                    rt.visible,
                    rt.ui_state.clone(),
                    rt.hold_show,
                    rt.suppress_hover,
                    rt.settings.hover_show,
                    rt.settings.idle_show,
                    rt.grace_until.map(|t| Instant::now() < t).unwrap_or(false),
                    rt.ready,
                    rt.island_w,
                )
            };
            let in_hot = hover_on && screens_cache.iter().any(|s| s.in_hot_zone(pos.x, pos.y, island_w));

            // 光标离开所有热区 → 解除手动隐藏的抑制
            if !in_hot && suppress {
                state.0.lock().unwrap().suppress_hover = false;
            }

            if visible {
                let inside = window
                    .outer_position()
                    .ok()
                    .zip(window.outer_size().ok())
                    .map(|(p, s)| {
                        pos.x >= p.x as f64
                            && pos.x <= (p.x + s.width as i32) as f64
                            && pos.y >= p.y as f64
                            && pos.y <= (p.y + s.height as i32) as f64
                    })
                    .unwrap_or(false);
                if inside {
                    // 光标碰触即解除内容保持
                    state.0.lock().unwrap().hold_show = false;
                    continue;
                }
                let interactive = ui_state != "idle";
                // 空闲常驻开启时不隐藏；光标仍在热区（尚未登上岛）时保持显示，避免 hide→show 抖动
                if !interactive && !hold && !suppress && !idle_show && !in_grace && !in_hot {
                    let _ = window::hide(&app, &window);
                    state.0.lock().unwrap().visible = false;
                }
            } else if in_hot && !suppress && ready {
                // 刘海信息刚变化时本轮不上屏：先让前端按新布局测量窗口，
                // 下一轮再显示，避免首帧出现在错误位置后再跳一下
                if !window::place(&app, &window).unwrap_or(false) {
                    let _ = window::show_now(&app, &window);
                    state.0.lock().unwrap().visible = true;
                }
            }
        }
    });
}

pub fn show_with_grace(app: &AppHandle) {
    let state = app.state::<Shared>();
    if !state.0.lock().unwrap().ready {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window::show(app, &window);
    }
    let mut rt = state.0.lock().unwrap();
    rt.visible = true;
    rt.suppress_hover = false;
    rt.grace_until = Some(Instant::now() + Duration::from_millis(GRACE_MS));
}

pub fn hide_suppress(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window::hide(app, &window);
    }
    let state = app.state::<Shared>();
    let mut rt = state.0.lock().unwrap();
    rt.visible = false;
    rt.suppress_hover = true;
}

/// 空闲常驻开关生效：开启立即显示；关闭时若正空闲显示则立即隐藏
pub fn apply_idle_show(app: &AppHandle, on: bool) {
    let state = app.state::<Shared>();
    let should_hide = {
        let mut rt = state.0.lock().unwrap();
        if on {
            false
        } else if rt.ui_state == "idle" && rt.visible {
            rt.visible = false;
            true
        } else {
            false
        }
    };
    if on {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window::show(app, &window);
        }
        state.0.lock().unwrap().visible = true;
    } else if should_hide {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window::hide(app, &window);
        }
    }
}
