//! 应用核心：串起“热键按下 → 截图 → 保存 → 反馈”的完整流程。
//!
//! 反馈严格遵守“全程无弹窗”的约定：
//! - 成功：成功音 + 托盘图标短暂闪光 + 日志；
//! - 失败：失败音 + 日志；
//! - 热键被占用：失败音 + 日志 + 托盘红点。

use std::{
    path::{Path, PathBuf},
    sync::{mpsc::Sender, Mutex, OnceLock},
    time::Instant,
};
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::SYSTEMTIME;

use crate::{
    autostart::{self, StartupState},
    capture::{self, encode::{extension, save_image, SaveError}, MonitorInfo},
    hotkey::{HotkeyError, HotkeyHandle},
    i18n,
    icons::TrayIcons,
    logging::{LogEntry, Logger},
    settings::{CaptureRange, Settings},
    sound,
    system, tray,
    winx::{format_date, format_time, local_time},
};

pub struct Core {
    pub app: AppHandle,
    pub settings: Mutex<Settings>,
    pub logger: Mutex<Logger>,
    /// 热键线程句柄（线程启动后才有值）
    pub hotkey: OnceLock<HotkeyHandle>,
    /// 最近一次热键注册失败的原因；为 None 表示热键正常
    pub hotkey_error: Mutex<Option<HotkeyError>>,
    /// 截图请求队列：热键线程往里投递，截图线程从中取出
    pub capture_tx: OnceLock<Sender<()>>,
    pub icons: TrayIcons,
}

impl Core {
    /// 读取当前设置（读取后立即释放锁，后续流程使用副本）
    pub fn settings_snapshot(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 热键注册结果的回调（启动、修改热键、休眠唤醒时都会触发）
    pub fn on_hotkey_result(&self, result: Result<(), HotkeyError>) {
        let newly_reported = {
            let mut err = self.hotkey_error.lock().unwrap_or_else(|e| e.into_inner());
            match &result {
                Ok(()) => {
                    let was_bad = err.is_some();
                    *err = None;
                    was_bad
                }
                Err(reason) => {
                    // 同一个原因已经反馈过，不再重复播放声音和写日志
                    if err.as_ref() == Some(reason) {
                        false
                    } else {
                        *err = Some(*reason);
                        true
                    }
                }
            }
        };
        if newly_reported {
            if let Err(reason) = &result {
                let s = self.settings_snapshot();
                self.logger.lock().unwrap_or_else(|e| e.into_inner()).append(&LogEntry::failure(&reason.text(), "", None));
                sound::play(&s.failure_sound, s.failure_volume);
            }
        }
        self.refresh_tray();
    }

    /// 写一条日志，并按需播放失败音
    fn log(&self, make: impl FnOnce(&Settings) -> LogEntry, sound_id: String, volume: u8, play: bool) {
        let entry = make(&self.settings_snapshot());
        self.logger.lock().unwrap_or_else(|e| e.into_inner()).append(&entry);
        if play {
            sound::play(&sound_id, volume);
        }
    }

    /// 执行一次截图。运行在独立的截图线程上，不会阻塞界面。
    pub fn run_capture(&self) {
        let started = Instant::now();
        let settings = self.settings_snapshot();

        // 1. 确定目标屏幕（每次重新枚举，显示器热插拔后立即生效）
        let (monitors, target) = capture::select_monitors(settings.capture_range);

        // 2. 采集画面
        let image = match capture::capture(&monitors) {
            Ok(image) => image,
            Err(e) => {
                self.fail(e.reason(), &target, started);
                return;
            }
        };

        // 3. 确定保存目录与文件名：自定义目录不可用时回退到默认目录
        let (dir, dir_gone) = resolve_save_dir(&settings.save_dir);
        let now = local_time();
        let name = build_filename(&settings, &now, &screen_label(settings.capture_range, &monitors));

        // 4. 编码保存。目录存在但不可写（只读 / 无权限）时，再回退到默认目录试一次
        let saved = save_with_fallback(&image, &settings, &dir, dir_gone.is_none(), &name);
        // 保存流程结束后立即释放截图位图，不缓存历史画面
        drop(image);

        match saved {
            Saved::Saved { path, fallback_reason } => match fallback_reason.or(dir_gone) {
                None => {
                    let duration = elapsed_ms(started);
                    self.log(|_| LogEntry::success(&target, &path, duration), settings.success_sound.clone(), settings.success_volume, true);
                    self.flash_tray(&settings);
                }
                // 截图已保存，但不在用户设定的位置：记录失败原因并播放失败音提醒
                Some(reason) => {
                    let reason = if i18n::is_en() {
                        format!("{reason}. Saved to the default folder instead")
                    } else {
                        format!("{reason}，已回退到默认目录")
                    };
                    let duration = elapsed_ms(started);
                    self.log(|_| saved_elsewhere(&reason, &target, &path, duration), settings.failure_sound.clone(), settings.failure_volume, true);
                }
            },
            Saved::Failed(e) => self.fail(e.reason(), &target, started),
        }
        self.refresh_tray();
    }

    /// 截图失败：写日志 + 播放失败音。不弹任何窗口。
    fn fail(&self, reason: String, target: &str, started: Instant) {
        let duration = elapsed_ms(started);
        self.log(|_| LogEntry::failure(&reason, target, Some(duration)), "".to_string(), 0, false);
        let s = self.settings_snapshot();
        sound::play(&s.failure_sound, s.failure_volume);
    }

    /// 截图成功时让托盘图标短暂闪光（“减少动画”开启时跳过）
    fn flash_tray(&self, settings: &Settings) {
        if settings.reduce_motion {
            return;
        }
        let Some(tray) = tray::current(&self.app) else { return };
        let _ = tray.set_icon(Some(self.icons.flash.clone()));
        let app = self.app.clone();
        // 另存一份句柄供主线程里的回调使用（app 本身正被 run_on_main_thread 借用）
        let callback_app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(220));
            let _ = app.run_on_main_thread(move || {
                // 闪光结束后由 refresh_tray 按真实状态恢复图标
                if let Some(core) = callback_app.try_state::<std::sync::Arc<Core>>() {
                    core.refresh_tray();
                }
            });
        });
    }

    /// 根据当前状态更新托盘图标：热键异常或自启被禁用时显示红点
    pub fn refresh_tray(&self) {
        let hotkey_bad = self.hotkey_error.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        let autostart_bad = self.settings_snapshot().auto_start && autostart::state() != StartupState::Enabled;
        let (icon, tip) = match (hotkey_bad, autostart_bad) {
            (true, _) => (self.icons.alert.clone(), i18n::tr("DuoCap：热键不可用，请打开设置查看", "DuoCap: hotkey unavailable, open settings")),
            (false, true) => (self.icons.alert.clone(), i18n::tr("DuoCap：启动项已被禁用", "DuoCap: startup entry disabled")),
            (false, false) => (self.icons.normal.clone(), i18n::tr("DuoCap：运行正常", "DuoCap: running normally")),
        };
        if let Some(tray) = tray::current(&self.app) {
            let _ = tray.set_icon(Some(icon));
            let _ = tray.set_tooltip(Some(tip));
        }
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis() as u64
}

/// 保存结果
enum Saved {
    /// 已保存；`fallback_reason` 不为空表示保存到了回退目录
    Saved { path: String, fallback_reason: Option<String> },
    Failed(SaveError),
}

/// 保存截图；目标目录不可写时回退到默认目录再试一次
fn save_with_fallback(image: &capture::CapturedImage, settings: &Settings, dir: &Path, may_fallback: bool, name: &str) -> Saved {
    let ext = extension(settings.format);
    let path = unique_path(dir, name, ext);
    match save_image(image, settings.format, settings.jpg_quality, &path) {
        Ok(()) => Saved::Saved { path: path.display().to_string(), fallback_reason: None },
        Err(e) if e.should_fallback() && may_fallback => {
            let retry = unique_path(&system::default_screenshots_dir(), name, ext);
            match save_image(image, settings.format, settings.jpg_quality, &retry) {
                Ok(()) => Saved::Saved { path: retry.display().to_string(), fallback_reason: Some(e.reason()) },
                Err(e2) => Saved::Failed(e2),
            }
        }
        Err(e) => Saved::Failed(e),
    }
}

/// 截图已保存但位置与设置不符的日志条目
fn saved_elsewhere(reason: &str, target: &str, path: &str, duration_ms: u64) -> LogEntry {
    let mut e = LogEntry::failure(reason, target, Some(duration_ms));
    e.path = Some(path.to_string());
    e
}

/// 屏幕编号：单屏模式为该屏在系统枚举顺序中的序号，全屏模式为“1-N”
fn screen_label(range: CaptureRange, monitors: &[MonitorInfo]) -> String {
    let all = capture::enumerate_monitors();
    if range == CaptureRange::All {
        return format!("1-{}", all.len().max(1));
    }
    monitors
        .first()
        .and_then(|m| all.iter().position(|a| a.handle == m.handle))
        .map(|i| (i + 1).to_string())
        .unwrap_or_else(|| "1".to_string())
}

/// 生成文件名（不含扩展名）
pub fn build_filename(settings: &Settings, now: &SYSTEMTIME, screen: &str) -> String {
    let name = settings
        .naming_template
        .replace("{prefix}", &settings.file_prefix)
        .replace("{date}", &format_date(now))
        .replace("{time}", &format_time(now))
        .replace("{ms}", &format!("{:03}", now.wMilliseconds))
        .replace("{screen}", screen);
    crate::winx::sanitize_filename(&name)
}

/// 同名文件已存在时追加自增序号，绝不覆盖已有文件
fn unique_path(dir: &Path, name: &str, ext: &str) -> PathBuf {
    (0u32..)
        .map(|i| if i == 0 { format!("{name}.{ext}") } else { format!("{name}_{i}.{ext}") })
        .map(|file| dir.join(file))
        .find(|path| !path.exists())
        .unwrap_or_else(|| dir.join(format!("{name}_overflow.{ext}")))
}

/// 确定保存目录。返回 (目录, 回退原因)；自定义目录可用时原样返回，否则回退到默认目录。
fn resolve_save_dir(configured: &Option<String>) -> (PathBuf, Option<String>) {
    match configured {
        None => (system::default_screenshots_dir(), None),
        Some(dir) if Path::new(dir).is_dir() => (PathBuf::from(dir), None),
        Some(dir) => {
            let reason = if i18n::is_en() {
                format!("Save location is unavailable ({dir} does not exist or is not accessible)")
            } else {
                format!("保存路径无效（{} 不存在或不可用）", dir)
            };
            (system::default_screenshots_dir(), Some(reason))
        }
    }
}
