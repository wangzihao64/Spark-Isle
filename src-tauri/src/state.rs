use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::menu::Menu;
use tauri::{AppHandle, Manager, Wry};

use crate::usage::UsageStats;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hover_show: bool,
    /// 空闲态也常驻显示（否则光标离开热区即隐藏）
    pub idle_show: bool,
    pub perf: bool,
    pub scale: f64,
    pub permission_mode: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hover_show: true,
            idle_show: false,
            perf: false,
            scale: 1.0,
            permission_mode: "default".into(),
        }
    }
}

pub struct Runtime {
    pub settings: Settings,
    /// 前端引导完成（已完成刘海布局并上报首帧窗口尺寸）
    pub ready: bool,
    /// 前端上报的岛状态（idle/working/ask/reply/permission/expanded）
    pub ui_state: String,
    /// 已发送给前端的刘海信息（相同则不再重复发事件，避免与 resize 形成反馈环）
    pub last_notch: Option<crate::window::NotchInfo>,
    /// 岛可见宽度（逻辑 px，前端上报）：悬停热区据此收窄到岛的水平范围
    pub island_w: f64,
    /// 内容保持显示直到光标碰触岛（agent 通知置位）
    pub hold_show: bool,
    /// 手动隐藏后抑制悬停弹出，直到光标离开热区
    pub suppress_hover: bool,
    /// 托盘手动显示后的宽限窗口（期间不因离开而隐藏）
    pub grace_until: Option<Instant>,
    pub visible: bool,
    /// 托盘菜单句柄（用于同步勾选状态）
    pub tray_menu: Option<Menu<Wry>>,
    /// 岛内 ask 进行中（镜像线程据此跳过 CLI 自己写入的回复）
    pub ask_active: bool,
    /// 岛内 ask 发起计数：即使 ask 短于一次轮询也能被镜像线程感知
    pub ask_seq: u64,
    /// 真实用量统计（usage 线程维护，启动引导与前端增量更新共用）
    pub usage: UsageStats,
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
            ready: false,
            ui_state: "idle".into(),
            last_notch: None,
            island_w: 0.0,
            hold_show: false,
            suppress_hover: false,
            grace_until: None,
            visible: false,
            tray_menu: None,
            ask_active: false,
            ask_seq: 0,
            usage: UsageStats::default(),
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
