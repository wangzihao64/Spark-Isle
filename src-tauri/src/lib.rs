mod agents;
mod commands;
mod hover;
mod state;
mod usage;
mod watch;
mod window;

use tauri::Manager;

pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let shared = state::Shared::load(app.handle())?;
            app.manage(shared);
            hover::spawn(app.handle().clone());
            watch::spawn(app.handle().clone());
            usage::ensure_webview(app.handle())?;
            usage::spawn(app.handle().clone());
            window::setup_tray(app)?;
            #[cfg(target_os = "macos")]
            if let Some(w) = app.get_webview_window("main") {
                window::raise_above_menu_bar(&w);
            }
            // 空闲常驻的启动上屏由前端 frontend_ready 触发（等布局就绪再显示）
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::get_usage,
            commands::report_state,
            commands::resize_window,
            commands::frontend_ready,
            commands::focus_window,
            commands::ask,
            commands::open_agent_app,
            commands::set_setting,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app, _event| {});
}
