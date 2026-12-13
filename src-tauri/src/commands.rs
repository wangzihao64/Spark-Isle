use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::agents::{qoder::Qoder, AgentAdapter, AgentEvent};
use crate::state::Shared;
use crate::usage::UsageStats;
use crate::window;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapInfo {
    pub agent: String,
    pub agent_available: bool,
    pub perf: bool,
    pub scale: f64,
    pub notch: window::NotchInfo,
}

#[tauri::command]
pub fn get_bootstrap(app: AppHandle) -> BootstrapInfo {
    let shared = app.state::<Shared>();
    let rt = shared.0.lock().unwrap();
    BootstrapInfo {
        agent: "Qoder".into(),
        agent_available: Qoder::available(),
        perf: rt.settings.perf || low_power(),
        scale: rt.settings.scale,
        notch: window::notch_at_cursor(&app),
    }
}

/// 用量快照（usage 线程尚未产出时返回 0，前端随后由事件增量更新）
#[tauri::command]
pub fn get_usage(app: AppHandle) -> UsageStats {
    app.state::<Shared>().0.lock().unwrap().usage.clone()
}

/// 前端上报岛状态：内容态出现时弹岛并保持，直到光标碰触
#[tauri::command]
pub fn report_state(app: AppHandle, state: String) {
    let shared = app.state::<Shared>();
    let mut rt = shared.0.lock().unwrap();
    rt.ui_state = state.clone();
    let has_content = state == "working" || state == "reply" || state == "permission";
    if has_content && !rt.visible {
        rt.hold_show = true;
        drop(rt);
        if let Some(w) = app.get_webview_window("main") {
            let _ = window::show(&app, &w);
        }
        shared.0.lock().unwrap().visible = true;
    }
}

/// 前端按内容测量窗口（含阴影边距），并重新居中
#[tauri::command]
pub fn resize_window(app: AppHandle, window: WebviewWindow, width: f64, height: f64, island_width: f64) {
    let _ = window.set_size(tauri::LogicalSize::new(width.max(60.0), height.max(40.0)));
    app.state::<Shared>().0.lock().unwrap().island_w = island_width.max(0.0);
    let _ = window::place(&app, &window);
}

/// 前端引导完成：此后才允许悬停/托盘弹出，保证首帧即用正确尺寸与刘海布局
#[tauri::command]
pub fn frontend_ready(app: AppHandle) {
    let state = app.state::<Shared>();
    let idle_show = {
        let mut rt = state.0.lock().unwrap();
        rt.ready = true;
        rt.settings.idle_show
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = window::place(&app, &w);
    }
    if idle_show {
        crate::hover::apply_idle_show(&app, true);
    }
}

#[tauri::command]
pub fn focus_window(window: WebviewWindow) {
    let _ = window.set_focus();
}

/// 提问：流式事件经 Channel 送回前端
#[tauri::command]
pub fn ask(app: AppHandle, prompt: String, on_event: Channel<AgentEvent>) {
    let settings = app.state::<Shared>().0.lock().unwrap().settings.clone();
    {
        let shared = app.state::<Shared>();
        let mut rt = shared.0.lock().unwrap();
        rt.ask_active = true;
        rt.ask_seq = rt.ask_seq.wrapping_add(1);
    }
    std::thread::spawn(move || {
        Qoder::new(settings).run(&prompt, &on_event);
        app.state::<Shared>().0.lock().unwrap().ask_active = false;
    });
}

#[tauri::command]
pub fn open_agent_app() {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-a").arg("Qoder").spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd").args(["/C", "start", "Qoder"]).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg("qoder://").spawn();
    }
}

#[tauri::command]
pub fn set_setting(app: AppHandle, key: String, value: serde_json::Value) {
    let shared = app.state::<Shared>();
    let mut apply_idle = None;
    {
        let mut rt = shared.0.lock().unwrap();
        match key.as_str() {
            "scale" => {
                if let Some(v) = value.as_f64() {
                    rt.settings.scale = v.clamp(0.8, 1.3);
                }
            }
            "perf" => {
                if let Some(v) = value.as_bool() {
                    rt.settings.perf = v;
                }
            }
            "hover_show" => {
                if let Some(v) = value.as_bool() {
                    rt.settings.hover_show = v;
                }
            }
            "idle_show" => {
                if let Some(v) = value.as_bool() {
                    rt.settings.idle_show = v;
                    apply_idle = Some(v);
                }
            }
            _ => {}
        }
    }
    shared.save(&app);
    if let Some(v) = apply_idle {
        crate::hover::apply_idle_show(&app, v);
    }
}

#[cfg(target_os = "macos")]
fn low_power() -> bool {
    use objc2_foundation::NSProcessInfo;
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

#[cfg(not(target_os = "macos"))]
fn low_power() -> bool {
    false
}
