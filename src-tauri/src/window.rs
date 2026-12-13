use serde::Serialize;
use tauri::{App, AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

/// 刘海（物理像素；内置屏刘海居中，窗口对屏幕居中即对刘海居中）
#[derive(Clone, Copy, Debug)]
pub struct Notch {
    pub w: i32,
    pub h: i32,
}

/// 发给前端的刘海信息（逻辑 px，即 CSS 像素）
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NotchInfo {
    pub active: bool,
    pub width: f64,
    pub height: f64,
}

/// 屏幕几何（物理像素，原点为主屏左上，可为负）
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
    /// 顶部避让（物理 px）：菜单栏高度与刘海 inset 取最大
    pub top_offset: f64,
    /// 刘海（有则岛嵌入菜单栏行，无则正常避让）
    pub notch: Option<Notch>,
}

impl Screen {
    pub fn contains(&self, px: f64, py: f64) -> bool {
        px >= self.x as f64
            && px <= (self.x + self.w) as f64
            && py >= self.y as f64
            && py <= (self.y + self.h) as f64
    }
    /// 悬停热区：屏幕顶部起、避让线下再加 72pt，水平收窄到岛宽（屏幕居中）
    pub fn in_hot_zone(&self, px: f64, py: f64, island_w: f64) -> bool {
        let cx = self.x as f64 + self.w as f64 / 2.0;
        let half = island_w * self.scale / 2.0;
        py >= self.y as f64 && py <= self.y as f64 + self.top_offset + 72.0 * self.scale
            && (px - cx).abs() <= half
            && self.contains(px, py)
    }
}

pub fn screens(app: &AppHandle) -> Vec<Screen> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let p = m.position();
            let s = m.size();
            let scale = m.scale_factor();
            let (top_offset, notch) = insets(app, p.x, p.y, s.width as i32, s.height as i32, scale);
            Screen {
                x: p.x,
                y: p.y,
                w: s.width as i32,
                h: s.height as i32,
                scale,
                top_offset,
                notch,
            }
        })
        .collect()
}

/// 将窗口定位到光标所在屏（无则主屏）顶部居中；刘海屏嵌入菜单栏行、垂直居中于刘海。
/// 返回刘海信息是否发生变化（变化时前端需要重新布局，调用方应等布局完成再显示）
pub fn place(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<bool> {
    let screens = screens(app);
    let pos = app
        .cursor_position()
        .unwrap_or(PhysicalPosition::new(0.0, 0.0));
    let Some(screen) = screens
        .iter()
        .find(|s| s.contains(pos.x, pos.y))
        .or_else(|| screens.first())
    else {
        return Ok(false);
    };
    let size = window.outer_size()?;
    let px = screen.x as f64 + (screen.w as f64 - size.width as f64) / 2.0;
    let py = match screen.notch {
        Some(n) => screen.y as f64 + ((n.h as f64 - size.height as f64) / 2.0).max(0.0),
        None => screen.y as f64 + screen.top_offset + 2.0 * screen.scale,
    };
    window.set_position(PhysicalPosition::new(px.round() as i32, py.round() as i32))?;
    let info = match screen.notch {
        Some(n) => NotchInfo {
            active: true,
            width: n.w as f64 / screen.scale,
            height: n.h as f64 / screen.scale,
        },
        None => NotchInfo {
            active: false,
            width: 0.0,
            height: 0.0,
        },
    };
    let changed = {
        let state = app.state::<crate::state::Shared>();
        let mut rt = state.0.lock().unwrap();
        let changed = rt.last_notch != Some(info);
        if changed {
            rt.last_notch = Some(info);
        }
        changed
    };
    if changed {
        let _ = app.emit("screen-notch", info);
    }
    Ok(changed)
}

/// 光标所在屏的刘海信息（供启动引导提前布局，避免首帧闪烁）
pub fn notch_at_cursor(app: &AppHandle) -> NotchInfo {
    let screens = screens(app);
    let pos = app
        .cursor_position()
        .unwrap_or(PhysicalPosition::new(0.0, 0.0));
    let screen = screens
        .iter()
        .find(|s| s.contains(pos.x, pos.y))
        .or_else(|| screens.first());
    match screen.map(|s| (s.notch, s.scale)) {
        Some((Some(n), scale)) => NotchInfo {
            active: true,
            width: n.w as f64 / scale,
            height: n.h as f64 / scale,
        },
        _ => NotchInfo {
            active: false,
            width: 0.0,
            height: 0.0,
        },
    }
}

/// 刘海屏上把窗口层级抬到菜单栏之上，否则嵌入行会被菜单栏盖住；
/// 同时加入所有 Space，否则切到副屏其他 Space 时岛不可见
#[cfg(target_os = "macos")]
pub fn raise_above_menu_bar(window: &WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior, NSStatusWindowLevel};
    if let Ok(ns) = window.ns_window() {
        let win = unsafe { &*(ns as *const NSWindow) };
        win.setLevel(NSStatusWindowLevel);
        win.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
    }
}

/// NSScreen 查询必须在主线程：非主线程则派发到主线程执行
#[cfg(target_os = "macos")]
fn insets(app: &AppHandle, x: i32, y: i32, w: i32, h: i32, scale: f64) -> (f64, Option<Notch>) {
    use objc2_foundation::MainThreadMarker;
    if MainThreadMarker::new().is_some() {
        return screen_insets(x, y, w, h, scale);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let _ = tx.send(screen_insets(x, y, w, h, scale));
    });
    rx.recv().unwrap_or((0.0, None))
}

#[cfg(not(target_os = "macos"))]
fn insets(_app: &AppHandle, _x: i32, _y: i32, _w: i32, _h: i32, _scale: f64) -> (f64, Option<Notch>) {
    (0.0, None)
}

#[cfg(target_os = "macos")]
fn screen_insets(x: i32, y: i32, _w: i32, h: i32, scale: f64) -> (f64, Option<Notch>) {
    use objc2_app_kit::NSScreen;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else {
        return (0.0, None);
    };
    let all = NSScreen::screens(mtm).to_vec();
    // tao 物理坐标为 CG 空间（主屏左上原点、y 向下），NSScreen 为主屏左下原点、y 向上
    let main_h_pt = all
        .iter()
        .find(|s| s.frame().origin.x == 0.0 && s.frame().origin.y == 0.0)
        .map(|s| s.frame().size.height)
        .unwrap_or(1080.0);
    for screen in all {
        let f = screen.frame();
        let vf = screen.visibleFrame();
        let (sx, sy) = (x as f64 / scale, y as f64 / scale);
        // y 翻转后即窗口顶边在 NSScreen 空间的坐标
        let ns_y = main_h_pt - sy - h as f64 / scale;
        if sx >= f.origin.x
            && sx < f.origin.x + f.size.width
            && ns_y >= f.origin.y
            && ns_y < f.origin.y + f.size.height
        {
            // 顶边内缩（菜单栏行）＝上下边差；visibleFrame 底边差是 Dock，不可用
            let menubar = ((f.origin.y + f.size.height) - (vf.origin.y + vf.size.height)).max(0.0);
            let inset = screen.safeAreaInsets().top;
            let notch = if inset > 0.0 {
                // 菜单栏左右可用区夹出的刘海横跨范围（pt，全局坐标）
                let left = screen.auxiliaryTopLeftArea();
                let right = screen.auxiliaryTopRightArea();
                let l_max = left.origin.x + left.size.width;
                let r_min = right.origin.x;
                let nw = if l_max < r_min {
                    r_min - l_max
                } else {
                    // 兜底：宽约为刘海高
                    inset * 2.0
                };
                Some(Notch {
                    w: (nw * scale).round() as i32,
                    h: (inset * scale).round() as i32,
                })
            } else {
                None
            };
            return (menubar * scale, notch);
        }
    }
    (0.0, None)
}

#[cfg(not(target_os = "macos"))]
fn menu_offset(_x: i32, _y: i32, _w: i32, _h: i32, _scale: f64) -> f64 {
    0.0
}

pub fn show(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let _ = place(app, window)?;
    show_now(app, window)
}

/// 仅显示（定位由调用方先完成），用于悬停路径：让前端按最新布局测量好窗口后再上屏
pub fn show_now(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    let _ = app.emit("island-shown", ());
    Ok(())
}

/// 隐藏并通知前端移除入场动画类，保证下次弹出动画重新播放
pub fn hide(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    let _ = app.emit("island-hidden", ());
    window.hide()
}

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;

    let show_i = MenuItemBuilder::with_id("show", "显示灵动岛").build(app)?;
    let hide_i = MenuItemBuilder::with_id("hide", "隐藏灵动岛").build(app)?;
    let login_i = MenuItemBuilder::with_id("login", "登录 Qoder 账号…").build(app)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let initial = app.state::<crate::state::Shared>().0.lock().unwrap().settings.clone();
    let hover_i = CheckMenuItemBuilder::with_id("hover", "悬停自动显示")
        .checked(initial.hover_show)
        .build(app)?;
    let idle_i = CheckMenuItemBuilder::with_id("idle_show", "空闲时保持显示")
        .checked(initial.idle_show)
        .build(app)?;
    let perf_i = CheckMenuItemBuilder::with_id("perf", "性能模式")
        .checked(initial.perf)
        .build(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_i = MenuItemBuilder::with_id("quit", "退出 SparkIsle").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[&show_i, &hide_i, &login_i, &sep, &hover_i, &idle_i, &perf_i, &sep2, &quit_i])
        .build()?;
    {
        let shared = app.state::<crate::state::Shared>();
        shared.0.lock().unwrap().tray_menu = Some(menu.clone());
    }

    let _tray = TrayIconBuilder::with_id("main-tray")
        .icon(app.default_window_icon().expect("app icon").clone())
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => crate::hover::show_with_grace(app),
            "hide" => crate::hover::hide_suppress(app),
            "login" => crate::usage::show_login(app),
            "hover" => {
                let shared = app.state::<crate::state::Shared>();
                let checked = {
                    let mut rt = shared.0.lock().unwrap();
                    rt.settings.hover_show = !rt.settings.hover_show;
                    rt.settings.hover_show
                };
                shared.save(app);
                set_tray_check(app, "hover", checked);
            }
            "idle_show" => {
                let shared = app.state::<crate::state::Shared>();
                let checked = {
                    let mut rt = shared.0.lock().unwrap();
                    rt.settings.idle_show = !rt.settings.idle_show;
                    rt.settings.idle_show
                };
                shared.save(app);
                crate::hover::apply_idle_show(app, checked);
                set_tray_check(app, "idle_show", checked);
            }
            "perf" => {
                let shared = app.state::<crate::state::Shared>();
                let checked = {
                    let mut rt = shared.0.lock().unwrap();
                    rt.settings.perf = !rt.settings.perf;
                    rt.settings.perf
                };
                shared.save(app);
                let _ = app.emit("perf-changed", checked);
                set_tray_check(app, "perf", checked);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn set_tray_check(app: &AppHandle, id: &str, checked: bool) {
    use tauri::menu::MenuItemKind;
    let shared = app.state::<crate::state::Shared>();
    let guard = shared.0.lock().unwrap();
    if let Some(menu) = guard.tray_menu.as_ref() {
        if let Some(MenuItemKind::Check(mi)) = menu.get(id) {
            let _ = mi.set_checked(checked);
        }
    }
}
