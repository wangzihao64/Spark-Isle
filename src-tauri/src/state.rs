use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::menu::Menu;
use tauri::{AppHandle, Manager, Wry};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hover_show: bool,
    pub perf: bool,
    pub scale: f64,
    pub permission_mode: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hover_show: true,
            perf: false,
            scale: 1.0,
            permission_mode: "default".into(),
        }
    }
}

pub struct Runtime {
    pub settings: Settings,
    /// 前端上报的岛状态（idle/working/ask/reply/permission/expanded）
    pub ui_state: String,
    /// 内容保持显示直到光标碰触岛（agent 通知置位）
    pub hold_show: bool,
    /// 手动隐藏后抑制悬停弹出，直到光标离开热区
    pub suppress_hover: bool,
    /// 托盘手动显示后的宽限窗口（期间不因离开而隐藏）
    pub grace_until: Option<Instant>,
    pub visible: bool,
    /// 托盘菜单句柄（用于同步勾选状态）
    pub tray_menu: Option<Menu<Wry>>,
}

pub struct Shared(pub Mutex<Runtime>);

impl Shared {
    pub fn load(app: &AppHandle) -> tauri::Result<Self> {
        let settings = settings_path(app)
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Ok(Self(Mutex::new(Runtime {
            settings,
            ui_state: "idle".into(),
            hold_show: false,
            suppress_hover: false,
            grace_until: None,
            visible: false,
            tray_menu: None,
        })))
    }

    pub fn save(&self, app: &AppHandle) {
        if let Ok(path) = settings_path(app) {
            if let Ok(s) = serde_json::to_string_pretty(&self.0.lock().unwrap().settings) {
                let _ = fs::write(path, s);
            }
        }
    }
}

pub fn settings_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join("settings.json"))
}
