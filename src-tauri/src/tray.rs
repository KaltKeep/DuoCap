//! 系统托盘：常驻图标、右键菜单，以及按需打开设置窗口。
//!
//! 设置窗口不常驻：只有用户需要时才创建，关闭即销毁并释放其资源。

use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry, WebviewUrl, WebviewWindowBuilder,
};

use crate::{core::Core, i18n, settings::Settings, system};

/// 托盘图标标识
const TRAY_ID: &str = "main";
/// 设置窗口标识
const SETTINGS_LABEL: &str = "settings";

/// 取得托盘图标（尚未创建时返回 None）
pub fn current(app: &AppHandle) -> Option<TrayIcon> {
    app.tray_by_id(TRAY_ID)
}

/// 创建托盘图标与菜单
pub fn build(app: &AppHandle, normal: tauri::image::Image<'static>) -> tauri::Result<TrayIcon> {
    let menu = build_menu(app)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(normal)
        .tooltip("DuoCap")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open_settings" => open_settings(app),
            "open_folder" => open_screenshots_folder(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 左键单击：打开设置
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open_settings(tray.app_handle());
            }
        })
        .build(app)
}

/// 按当前语言创建托盘菜单
fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let open = MenuItem::with_id(app, "open_settings", i18n::tr("打开设置", "Open settings"), true, None::<&str>)?;
    let folder = MenuItem::with_id(app, "open_folder", i18n::tr("打开截图文件夹", "Open screenshot folder"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", i18n::tr("退出", "Quit"), true, None::<&str>)?;
    Menu::with_items(app, &[&open, &folder, &PredefinedMenuItem::separator(app)?, &quit])
}

/// 切换语言后重建托盘菜单（菜单项创建后无法改文字）
pub fn refresh_menu(app: &AppHandle) -> tauri::Result<()> {
    let Some(tray) = current(app) else { return Ok(()) };
    tray.set_menu(Some(build_menu(app)?))
}

/// 设置窗口标题（随语言变化）
pub fn window_title() -> &'static str {
    i18n::tr("DuoCap · 设置", "DuoCap · Settings")
}

/// 切换语言后更新已打开的设置窗口标题
pub fn refresh_window_title(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.set_title(window_title());
    }
}

/// 打开设置窗口；已打开则只把窗口带到前台
pub fn open_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App("index.html".into()))
        .title(window_title())
        .inner_size(900.0, 680.0)
        .min_inner_size(780.0, 560.0)
        .center()
        .build();
    if let Err(e) = built {
        // 窗口创建失败不能弹窗，只能写入日志
        if let Some(core) = app.try_state::<Arc<Core>>() {
            let reason = i18n::with_detail("设置窗口打开失败", "Failed to open the settings window", e);
            let entry = crate::logging::LogEntry::failure(&reason, "", None);
            core.logger.lock().unwrap_or_else(|e| e.into_inner()).append(&entry);
        }
    }
}

/// 打开当前生效的截图文件夹（目录已失效时打开默认目录）
pub fn open_screenshots_folder(app: &AppHandle) {
    let Some(core) = app.try_state::<Arc<Core>>() else { return };
    let settings: Settings = core.settings_snapshot();
    let dir = match &settings.save_dir {
        Some(dir) if std::path::Path::new(dir).is_dir() => std::path::PathBuf::from(dir),
        _ => system::default_screenshots_dir(),
    };
    let _ = system::open_folder(&dir);
}
