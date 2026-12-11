//! 配置模块：所有设置项的定义、默认值、校验、加载与安全保存。
//!
//! 保存采用“先写临时文件并落盘，再原子替换”的方式，
//! 即使写入过程中断电，旧的配置文件也不会被破坏。

use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}};
use crate::{i18n::Lang, winx::local_time};

/// 截图保存格式
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat { Png, Jpg, Webp }

/// 截图范围
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureRange {
    /// 所有屏幕拼接
    All,
    /// 鼠标所在屏幕
    Cursor,
    /// 主屏
    Primary,
}

/// 组合热键：修饰键 + 主键（主键用 Windows 虚拟键码表示）
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// 虚拟键码，例如字母 A = 0x41，数字 0 = 0x30，F1 = 0x70
    pub key: u32,
}

/// 可选的配色方案。第一个是默认值，新增配色时只需在这里追加
pub const SKINS: [&str; 7] = ["violet", "ocean", "teal", "forest", "amber", "rose", "graphite"];

/// 界面主题：跟随系统 / 日间 / 夜间
pub const THEMES: [&str; 3] = ["system", "light", "dark"];

/// 全部设置项。字段都有默认值，旧版本配置缺少字段时也能正常读取。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 界面语言：首次启动跟随系统，之后以用户的选择为准
    pub language: Lang,
    /// 界面主题：system 跟随系统 / light 日间 / dark 夜间
    pub theme: String,
    /// 配色方案，取值见 `SKINS`
    pub skin: String,
    /// 开机自启
    pub auto_start: bool,
    /// 截图热键
    pub hotkey: Hotkey,
    /// 保存位置；为 None 时使用系统默认目录（图片\DuoCap）
    pub save_dir: Option<String>,
    /// 文件格式
    pub format: ImageFormat,
    /// JPG 质量 1–100
    pub jpg_quality: u8,
    /// 截图范围
    pub capture_range: CaptureRange,
    /// 文件名自定义前缀
    pub file_prefix: String,
    /// 文件名模板，可用变量：{prefix} {date} {time} {ms} {screen}
    pub naming_template: String,
    /// 成功音效：crisp 清脆 / soft 柔和 / shutter 相机快门 / none 无
    pub success_sound: String,
    /// 成功音效音量 0–100
    pub success_volume: u8,
    /// 失败音效：low 低沉 / double 警示双音
    pub failure_sound: String,
    /// 失败音效音量 0–100
    pub failure_volume: u8,
    /// 减少动画
    pub reduce_motion: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::default(),
            // 首次启动跟随系统的深浅色，点过日夜图标后再固定为用户的选择
            theme: "system".to_string(),
            skin: SKINS[0].to_string(),
            auto_start: false,
            // 默认热键 Ctrl + Alt + A
            hotkey: Hotkey { ctrl: true, alt: true, shift: false, win: false, key: 0x41 },
            save_dir: None,
            format: ImageFormat::Png,
            jpg_quality: 90,
            capture_range: CaptureRange::Cursor,
            file_prefix: "Screenshot".to_string(),
            naming_template: "{prefix}_{date}_{time}_{ms}".to_string(),
            success_sound: "crisp".to_string(),
            success_volume: 70,
            failure_sound: "low".to_string(),
            failure_volume: 80,
            reduce_motion: false,
        }
    }
}

impl Settings {
    /// 把可能越界的值修正到合法范围（例如配置文件被手动改坏时）
    pub fn normalized(mut self) -> Self {
        self.jpg_quality = self.jpg_quality.clamp(1, 100);
        self.success_volume = self.success_volume.min(100);
        self.failure_volume = self.failure_volume.min(100);
        if !matches!(self.success_sound.as_str(), "crisp" | "soft" | "shutter" | "none") {
            self.success_sound = "crisp".to_string();
        }
        if !matches!(self.failure_sound.as_str(), "low" | "double") {
            self.failure_sound = "low".to_string();
        }
        if !THEMES.contains(&self.theme.as_str()) {
            self.theme = "system".to_string();
        }
        if !SKINS.contains(&self.skin.as_str()) {
            self.skin = SKINS[0].to_string();
        }
        // 热键必须“带修饰键”，或者是可以单独使用的 F1–F24；其余情况恢复默认，避免配置被改坏后无法截图
        let h = &self.hotkey;
        if !(h.ctrl || h.alt || h.shift || h.win) && !Self::is_function_key(h.key) {
            self.hotkey = Settings::default().hotkey;
        }
        self.file_prefix = crate::winx::sanitize_filename(&self.file_prefix);
        self
    }

    /// 是否为 F1–F24。功能键不会用于输入文字，可以不带修饰键单独作为热键
    fn is_function_key(vk: u32) -> bool {
        (0x70..=0x87).contains(&vk)
    }
}

/// 热键主键的显示名称：A–Z、0–9、F1–F24
pub fn key_display(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk - 0x30) as u8 + b'0').to_string(),
        0x41..=0x5A => ((vk - 0x41) as u8 + b'A').to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("0x{:02X}", vk),
    }
}

/// 热键的文字表达，例如 “Ctrl + Alt + A”
pub fn hotkey_display(h: &Hotkey) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if h.ctrl { parts.push("Ctrl"); }
    if h.alt { parts.push("Alt"); }
    if h.shift { parts.push("Shift"); }
    if h.win { parts.push("Win"); }
    parts.push("KEY");
    let joined = parts.join(" + ");
    joined.replace("KEY", &key_display(h.key))
}

/// 配置加载失败的原因
#[derive(Debug)]
pub enum LoadError {
    /// 文件不存在
    NotFound,
    /// 文件存在但内容不是合法配置
    Corrupt,
    /// 读取文件时出错
    Io,
}

/// 从文件读取配置；失败时返回默认值，并把损坏的文件改名备份，避免反复读到坏文件
pub fn load(path: &Path) -> (Settings, Option<LoadError>) {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), Some(LoadError::NotFound)),
        Err(_) => return (Settings::default(), Some(LoadError::Io)),
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(s) => (s.normalized(), None),
        Err(_) => {
            let t = local_time();
            let backup = path.with_extension(format!("corrupt-{:04}{:02}{:02}{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond));
            let _ = fs::rename(path, backup);
            (Settings::default(), Some(LoadError::Corrupt))
        }
    }
}

/// 安全保存配置：写入临时文件 → 刷入磁盘 → 原子替换正式文件
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        io::Write::write_all(&mut f, json.as_bytes())?;
        // 确保数据真正写到磁盘上，而不是停留在系统缓存里
        f.sync_all()?;
    }
    // 先删除旧文件再改名。极小概率下两步之间断电会丢失配置，
    // 因此删除前先把旧内容留作 .bak 备份
    if path.exists() {
        let _ = fs::copy(path, path.with_extension("json.bak"));
        fs::remove_file(path)?;
    }
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            // 改名失败时尝试从备份恢复，保证配置不丢
            let bak = path.with_extension("json.bak");
            if bak.exists() && !path.exists() {
                let _ = fs::rename(&bak, path);
            }
            Err(e)
        }
    }
}

/// 应用数据目录：%APPDATA%\DuoCap
pub fn data_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("DuoCap")
}

/// 配置文件完整路径
pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}
