//! 语言设置：界面文案在中文与英文之间切换。
//!
//! 语言保存在配置里，首次启动跟随系统显示语言。
//! Rust 端需要让用户看到的文字用 `tr("中文", "English")` 就地选择；
//! 日志在写入时按当时的语言生成，已写入的历史记录不会随切换而改变。

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// 界面语言
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Zh,
    En,
}

impl Default for Lang {
    fn default() -> Self {
        Self::detect()
    }
}

impl Lang {
    /// 读取 Windows 的显示语言：中文环境用中文，其余用英文
    pub fn detect() -> Self {
        // 低 10 位是主语言 ID，0x04 表示中文（简体与繁体都算中文环境）
        let langid = unsafe { GetUserDefaultUILanguage() };
        if langid & 0x03FF == 0x04 {
            Lang::Zh
        } else {
            Lang::En
        }
    }

    fn code(self) -> u8 {
        match self {
            Lang::Zh => 0,
            Lang::En => 1,
        }
    }
}

/// 当前语言。首次读取时跟随系统，之后由配置决定
static CURRENT: AtomicU8 = AtomicU8::new(UNSET);
const UNSET: u8 = 0xFF;

/// 切换语言（配置加载与修改后调用）
pub fn set(lang: Lang) {
    CURRENT.store(lang.code(), Ordering::Relaxed);
}

/// 当前语言
pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        0 => Lang::Zh,
        1 => Lang::En,
        _ => {
            let lang = Lang::detect();
            set(lang);
            lang
        }
    }
}

/// 是否为英文界面
pub fn is_en() -> bool {
    current() == Lang::En
}

/// 按当前语言从两份文案中选择
pub fn tr(zh: &'static str, en: &'static str) -> &'static str {
    if is_en() {
        en
    } else {
        zh
    }
}

/// 拼接“说明 + 详细原因”：中文用全角冒号，英文用半角冒号
pub fn with_detail(zh: &'static str, en: &'static str, detail: impl std::fmt::Display) -> String {
    if is_en() {
        format!("{en}: {detail}")
    } else {
        format!("{zh}：{detail}")
    }
}
