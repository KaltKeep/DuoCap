//! DuoCap：极简离线桌面截图工具（系统托盘常驻，全程无弹窗）。
//!
//! 启动流程：
//! 1. 声明 Per-Monitor V2 DPI 感知，保证多屏混合缩放下截图与界面都不错位；
//! 2. 防止重复启动；
//! 3. 读取配置、打开日志；
//! 4. 创建托盘、热键线程、截图线程。
//! 设置窗口只在需要时创建，关闭即销毁。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod capture;
mod commands;
mod core;
mod hotkey;
mod i18n;
mod icons;
mod logging;
mod settings;
mod sound;
mod system;
mod tray;
mod winx;

use std::sync::{mpsc, Arc};
use tauri::Manager;
use windows::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::{
        Com::{CoInitializeEx, COINIT_MULTITHREADED},
        Threading::CreateMutexW,
    },
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
};

fn main() {
    // 声明按显示器感知 DPI：所有坐标都以物理像素为准，这是多屏混合缩放不错位的前提
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // 已经在运行就不再启动第二个实例（否则第二个实例的热键必然冲突并播放失败音）
    unsafe {
        let _ = CreateMutexW(None, true, windows::core::w!("Local\\DuoCap_SingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }

    let (settings, _load_error) = settings::load(&settings::config_path());
    // 先确定界面语言，之后的托盘、日志与提示都按它生成文字
    i18n::set(settings.language);
    let logger = logging::Logger::open(&settings::data_dir());

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::update_settings,
            commands::preview_filename,
            commands::detect_conflict,
            commands::suspend_hotkey,
            commands::resume_hotkey,
            commands::pick_folder,
            commands::open_folder,
            commands::open_url,
            commands::preview_sound,
            commands::get_logs,
            commands::clear_logs,
            commands::copy_diagnostics,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let icons = icons::build()?;

            let (tx, rx) = mpsc::channel::<()>();
            let core = Arc::new(core::Core {
                app: handle.clone(),
                settings: std::sync::Mutex::new(settings),
                logger: std::sync::Mutex::new(logger),
                hotkey: std::sync::OnceLock::new(),
                hotkey_error: std::sync::Mutex::new(None),
                capture_tx: std::sync::OnceLock::new(),
                icons,
            });
            core.capture_tx.set(tx).map_err(|_| "截图队列初始化失败")?;
            app.manage(Arc::clone(&core));

            // 截图线程：串行处理每一次截图请求，所有图形资源用完即弃
            {
                let core = Arc::clone(&core);
                std::thread::Builder::new()
                    .name("capture".to_string())
                    .spawn(move || {
                        // 截图流程要用到系统图片编码器，这条线程需要先初始化 COM
                        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                        while rx.recv().is_ok() {
                            core.run_capture();
                        }
                    })
                    .map_err(|e| e.to_string())?;
            }

            // 托盘
            tray::build(&handle, core.icons.normal.clone())?;

            // 开机自启已开启时，把注册表里的路径刷新为当前程序位置（程序可能被移动过）
            if core.settings_snapshot().auto_start {
                let _ = autostart::set(true);
            }

            // 热键线程
            let initial = core.settings_snapshot().hotkey;
            let fire_core = Arc::clone(&core);
            let hotkey = hotkey::spawn(
                initial,
                move || {
                    if let Some(tx) = fire_core.capture_tx.get() {
                        let _ = tx.send(());
                    }
                },
                {
                    let core = Arc::clone(&core);
                    move |result| core.on_hotkey_result(result)
                },
            );
            core.hotkey.set(hotkey).map_err(|_| "热键线程初始化失败")?;

            core.refresh_tray();
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_, event| {
            // 关闭最后一个窗口时系统默认会直接结束程序。这里拦下来，
            // 让程序继续驻留在托盘；只有托盘菜单里的“退出”才会真正结束程序
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
