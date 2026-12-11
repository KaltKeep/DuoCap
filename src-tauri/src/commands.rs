//! 设置页与 Rust 之间的通信接口（IPC）。
//!
//! 所有命令都是 async 的：Tauri 会把它们放到后台执行，不占用界面线程。
//! 任何失败都通过返回值交给设置页，以页内文字的形式显示，绝不弹窗。

use std::sync::Arc;
use tauri::State;

use crate::{
    autostart::{self, StartupState},
    core::Core,
    hotkey::{self, Command},
    i18n,
    logging::LogEntry,
    settings::{self, ImageFormat, Hotkey, Settings, hotkey_display},
    sound, system, tray,
};

/// 设置页需要的全部状态
#[derive(serde::Serialize)]
pub struct AppState {
    pub settings: Settings,
    /// 热键当前不可用的原因
    pub hotkey_error: Option<String>,
    /// 系统中启动项的实际状态
    pub autostart_state: &'static str,
    /// 系统当前是否为深色模式（主题设为“跟随系统”时使用）
    pub system_dark: bool,
    /// 默认截图目录
    pub default_dir: String,
    pub version: String,
}

fn state_name(s: StartupState) -> &'static str {
    match s {
        StartupState::NotRegistered => "not_registered",
        StartupState::DisabledByUser => "disabled_by_user",
        StartupState::Enabled => "enabled",
    }
}

/// 启动项状态在诊断信息里的文字
fn state_text(s: StartupState) -> &'static str {
    match s {
        StartupState::NotRegistered => i18n::tr("未注册", "not registered"),
        StartupState::DisabledByUser => i18n::tr("已被用户禁用", "disabled by the user"),
        StartupState::Enabled => i18n::tr("已启用", "enabled"),
    }
}

/// 汇总设置页需要的全部状态（多个命令共用，避免重复拼装）
fn app_state(core: &Arc<Core>) -> AppState {
    AppState {
        settings: core.settings_snapshot(),
        hotkey_error: core.hotkey_error.lock().unwrap_or_else(|e| e.into_inner()).map(|e| e.text()),
        autostart_state: state_name(autostart::state()),
        system_dark: system::prefers_dark(),
        default_dir: system::default_screenshots_dir().display().to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// 读取设置与运行状态
#[tauri::command]
pub async fn get_state(core: State<'_, Arc<Core>>) -> Result<AppState, String> {
    core.refresh_tray();
    Ok(app_state(&core))
}

/// 保存设置并立即生效。返回最新的运行状态，供设置页显示页内提示。
#[tauri::command]
pub async fn update_settings(core: State<'_, Arc<Core>>, settings: Settings) -> Result<AppState, String> {
    let settings = settings.normalized();
    let previous = core.settings_snapshot();

    // 1. 落盘。失败时不中断，最后再把错误告知设置页
    let save_error = settings::save(&settings::config_path(), &settings).err().map(|e| e.to_string());

    // 2. 应用到内存。即使下面的启动项写入失败，配置与运行状态也保持一致
    *core.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();

    // 3. 开机自启：设置变化时写注册表；已开启时顺带刷新为当前的程序路径。
    //    写入成功后系统里是否真正生效，由返回状态中的 autostart_state 反映到设置页提示
    let mut autostart_error = None;
    if settings.auto_start != previous.auto_start || settings.auto_start {
        if let Err(e) = autostart::set(settings.auto_start) {
            autostart_error = Some(i18n::with_detail("写入启动项失败", "Failed to update the startup entry", e));
        }
    }

    // 4. 语言变化：托盘菜单、窗口标题与后续提示都改用新语言
    if settings.language != previous.language {
        i18n::set(settings.language);
        let _ = tray::refresh_menu(&core.app);
        tray::refresh_window_title(&core.app);
    }

    // 5. 热键变化：重新注册
    if settings.hotkey != previous.hotkey {
        if let Some(h) = core.hotkey.get() {
            h.send(Command::Set(settings.hotkey));
        }
    }
    core.refresh_tray();

    // 配置没能写入磁盘时，本次设置已经生效，但重启后会丢失，必须明确告知用户
    if let Some(e) = save_error {
        return Err(i18n::with_detail(
            "设置已生效，但写入配置文件失败（重启后会丢失）",
            "Settings applied, but saving the config file failed (they will be lost after a restart)",
            e,
        ));
    }
    if let Some(e) = autostart_error {
        return Err(e);
    }
    Ok(app_state(&core))
}

/// 生成一个文件名示例，供设置页实时预览
#[tauri::command]
pub async fn preview_filename(core: State<'_, Arc<Core>>, draft: String, prefix: String) -> Result<String, String> {
    let mut s = core.settings_snapshot();
    s.naming_template = draft;
    s.file_prefix = crate::winx::sanitize_filename(&prefix);
    // 预览固定按“屏幕 1”生成，实际截图时会替换为真实的屏幕编号
    let name = crate::core::build_filename(&s, &crate::winx::local_time(), "1");
    Ok(format!("{name}.{}", ext(s.format)))
}

fn ext(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "png",
        ImageFormat::Jpg => "jpg",
        ImageFormat::Webp => "webp",
    }
}

/// 热键冲突检测结果：`ok` 供设置页决定提示颜色，`text` 直接显示
#[derive(serde::Serialize)]
pub struct DetectResult {
    pub ok: bool,
    pub text: String,
}

/// 检测某个热键是否被占用。结果以文字返回，由设置页内显示。
#[tauri::command]
pub async fn detect_conflict(core: State<'_, Arc<Core>>, hotkey: Hotkey) -> Result<DetectResult, String> {
    let key = hotkey_display(&hotkey);
    // 与当前正在使用的热键相同：本程序自己注册着它，对其他程序来说才是“占用”
    let active = core.settings_snapshot().hotkey == hotkey && core.hotkey_error.lock().unwrap_or_else(|e| e.into_inner()).is_none();
    if active {
        let text = if i18n::is_en() {
            format!("{key} is currently in use by DuoCap and not taken by another program")
        } else {
            format!("{key} 当前正在使用，未被其他程序占用")
        };
        return Ok(DetectResult { ok: true, text });
    }
    match hotkey::probe(hotkey) {
        Ok(()) => {
            let text = if i18n::is_en() {
                format!("{key} is available and not taken by another program")
            } else {
                format!("{key} 可以使用，未被其他程序占用")
            };
            Ok(DetectResult { ok: true, text })
        }
        Err(e) => {
            let text = if i18n::is_en() {
                format!("{key} — {}. Please choose another combination.", e.text())
            } else {
                format!("{key}：{}。请换一个组合键。", e.text())
            };
            Ok(DetectResult { ok: false, text })
        }
    }
}

/// 设置页开始录制热键时调用：暂时注销当前热键，否则按下它会直接触发截图
#[tauri::command]
pub async fn suspend_hotkey(core: State<'_, Arc<Core>>) -> Result<(), String> {
    if let Some(h) = core.hotkey.get() {
        h.send(Command::Suspend);
    }
    Ok(())
}

/// 录制结束（或取消）后恢复热键
#[tauri::command]
pub async fn resume_hotkey(core: State<'_, Arc<Core>>) -> Result<(), String> {
    if let Some(h) = core.hotkey.get() {
        h.send(Command::Resume);
    }
    Ok(())
}

/// 弹出系统的文件夹选择对话框
#[tauri::command]
pub async fn pick_folder(window: tauri::WebviewWindow) -> Option<String> {
    // 窗口句柄不是可跨线程类型，先转成整数再带入后台线程
    let parent = window.hwnd().ok().map(|h| h.0 as isize);
    tauri::async_runtime::spawn_blocking(move || {
        system::pick_folder(parent.map(|raw| windows::Win32::Foundation::HWND(raw as *mut _)))
    })
    .await
    .ok()
    .flatten()
    .map(|p| p.display().to_string())
}

/// 打开截图文件夹（save：当前设置的目录；default：系统默认目录）
#[tauri::command]
pub async fn open_folder(core: State<'_, Arc<Core>>, target: String) -> Result<(), String> {
    let dir = match target.as_str() {
        "default" => system::default_screenshots_dir(),
        _ => match &core.settings_snapshot().save_dir {
            Some(dir) if std::path::Path::new(dir).is_dir() => std::path::PathBuf::from(dir),
            _ => system::default_screenshots_dir(),
        },
    };
    system::open_folder(&dir).map_err(|e| e.to_string())
}

/// 用系统默认浏览器打开网址（设置页的 GitHub 链接等）
#[tauri::command]
pub async fn open_url(url: String) -> Result<(), String> {
    system::open_url(&url).map_err(|e| e.to_string())
}

/// 试听音效（使用传入的音色与音量，不影响已保存的设置）
#[tauri::command]
pub async fn preview_sound(id: String, volume: u8) -> Result<(), String> {
    sound::play(&id, volume.min(100));
    Ok(())
}

/// 读取日志列表
#[tauri::command]
pub async fn get_logs(core: State<'_, Arc<Core>>) -> Result<Vec<LogEntry>, String> {
    Ok(core.logger.lock().unwrap_or_else(|e| e.into_inner()).list())
}

/// 清空日志
#[tauri::command]
pub async fn clear_logs(core: State<'_, Arc<Core>>) -> Result<(), String> {
    core.logger.lock().unwrap_or_else(|e| e.into_inner()).clear().map_err(|e| e.to_string())
}

/// 生成诊断信息并复制到剪贴板，同时返回文本供设置页显示
#[tauri::command]
pub async fn copy_diagnostics(core: State<'_, Arc<Core>>) -> Result<String, String> {
    let text = diagnostics(core.inner());
    if system::copy_text(&text) {
        Ok(text)
    } else {
        Err(i18n::tr("复制失败：剪贴板正被其他程序占用", "Copy failed: the clipboard is in use by another program").to_string())
    }
}

/// 组装诊断信息文本
fn diagnostics(core: &Arc<Core>) -> String {
    let monitors = crate::capture::enumerate_monitors();
    let (vx, vy, vw, vh) = crate::capture::virtual_screen_size();
    let hotkey = hotkey_display(&core.settings_snapshot().hotkey);
    let hotkey_state = match core.hotkey_error.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(err) => {
            if i18n::is_en() {
                format!("unavailable ({})", err.text())
            } else {
                format!("不可用（{}）", err.text())
            }
        }
        None => {
            if i18n::is_en() {
                format!("OK ({hotkey})")
            } else {
                format!("正常（{hotkey}）")
            }
        }
    };
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let mut lines: Vec<String> = vec![
        format!("DuoCap v{}", env!("CARGO_PKG_VERSION")),
        i18n::with_detail("操作系统", "OS", crate::winx::os_description()),
        i18n::with_detail("程序路径", "Executable", exe),
        i18n::with_detail("配置文件", "Config file", settings::config_path().display()),
        i18n::with_detail("热键", "Hotkey", hotkey_state),
        i18n::with_detail("开机自启", "Launch at login", state_text(autostart::state())),
        i18n::with_detail("虚拟桌面", "Virtual desktop", format!("{}×{} @ {},{}", vw, vh, vx, vy)),
    ];
    for (i, m) in monitors.iter().enumerate() {
        if i18n::is_en() {
            lines.push(format!("Monitor {}: {}, primary={}", i + 1, m.describe(i), m.primary));
        } else {
            lines.push(format!("显示器 {}：{}，主屏={}", i + 1, m.describe(i), m.primary));
        }
    }
    lines.push(i18n::tr("最近日志：", "Recent log:").to_string());
    let logs = core.logger.lock().unwrap_or_else(|e| e.into_inner()).list();
    for e in logs.iter().rev().take(20).rev() {
        lines.push(format!("  [{}] {} {} {}", e.time, e.result, e.target, e.reason.as_deref().unwrap_or(e.path.as_deref().unwrap_or(""))));
    }
    lines.join("\n")
}
