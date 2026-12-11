//! 日志模块：以 JSON Lines 格式（一行一条）记录每次截图事件。
//!
//! 设计要点：
//! - 追加写入，单条日志只有几百字节，不占用常驻内存；
//! - 超过 1000 条或 30 天自动清理（启动时清理一次，之后每当写入越过上限再清理）；
//! - 只有打开设置页时才把日志读进内存用于展示。

use serde::{Deserialize, Serialize};
use std::{fs, io::{self, BufRead, BufReader, Write}, path::{Path, PathBuf}};
use crate::winx::{civil_to_unix, format_full, local_time, unix_seconds};

/// 最多保留的日志条数
pub const MAX_ENTRIES: usize = 1000;
/// 最多保留的天数
pub const MAX_AGE_DAYS: i64 = 30;

/// 一条截图事件日志
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    /// 时间，格式 yyyy-MM-dd HH:mm:ss.SSS
    pub time: String,
    /// 结果：success / failure
    pub result: String,
    /// 失败原因（仅失败时存在）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// 目标屏幕
    pub target: String,
    /// 保存路径（截图已保存时存在，包括回退到默认目录的情况）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// 整个截图过程耗时（毫秒）
    #[serde(rename = "durationMs", skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

impl LogEntry {
    pub fn success(target: &str, path: &str, duration_ms: u64) -> Self {
        Self {
            time: format_full(&local_time()),
            result: "success".to_string(),
            reason: None,
            target: target.to_string(),
            path: Some(path.to_string()),
            duration_ms: Some(duration_ms),
        }
    }

    /// target 可为空字符串（例如与屏幕无关的热键冲突事件）
    pub fn failure(reason: &str, target: &str, duration_ms: Option<u64>) -> Self {
        Self {
            time: format_full(&local_time()),
            result: "failure".to_string(),
            reason: Some(reason.to_string()),
            target: target.to_string(),
            path: None,
            duration_ms,
        }
    }
    /// 是否仍在日志保留期内（条数上限在 retain 里统一处理）
    pub fn is_fresh(&self) -> bool {
        let now = unix_seconds(&local_time());
        match parse_time(&self.time) {
            // 解析不了的旧条目视为过期，顺手清掉
            Some(secs) => now - secs <= MAX_AGE_DAYS * 86400,
            None => false,
        }
    }
}

/// 日志文件的管理者。`count` 记录当前条数，避免每次写入都重新读文件。
pub struct Logger {
    path: PathBuf,
    count: usize,
}

impl Logger {
    /// 打开日志文件并做一次启动清理
    pub fn open(dir: &Path) -> Logger {
        let _ = fs::create_dir_all(dir);
        let mut logger = Logger { path: dir.join("screenshot.log.jsonl"), count: 0 };
        let _ = logger.retain(LogEntry::is_fresh);
        logger
    }

    /// 读取全部日志（已过期的不返回）
    pub fn list(&self) -> Vec<LogEntry> {
        read_all(&self.path).into_iter().filter(LogEntry::is_fresh).collect()
    }

    /// 追加一条日志；超过上限时立即清理
    pub fn append(&mut self, entry: &LogEntry) {
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            if let Ok(line) = serde_json::to_string(entry) {
                if writeln!(f, "{line}").is_ok() {
                    self.count += 1;
                }
            }
        }
        if self.count > MAX_ENTRIES {
            let _ = self.retain(LogEntry::is_fresh);
        }
    }

    /// 清空全部日志
    pub fn clear(&mut self) -> io::Result<()> {
        fs::write(&self.path, b"")?;
        self.count = 0;
        Ok(())
    }

    /// 重新整理日志文件：丢弃不满足条件的条目，只保留最近的 MAX_ENTRIES 条
    fn retain(&mut self, keep: impl Fn(&LogEntry) -> bool) -> io::Result<()> {
        let mut entries: Vec<LogEntry> = read_all(&self.path).into_iter().filter(|e| keep(e)).collect();
        if entries.len() > MAX_ENTRIES {
            entries.drain(..entries.len() - MAX_ENTRIES);
        }
        let tmp = self.path.with_extension("jsonl.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            for e in &entries {
                if let Ok(line) = serde_json::to_string(e) {
                    writeln!(f, "{line}")?;
                }
            }
            f.sync_all()?;
        }
        fs::rename(&tmp, &self.path)?;
        self.count = entries.len();
        Ok(())
    }
}

/// 逐行读取日志文件，无法解析的行直接跳过
fn read_all(path: &Path) -> Vec<LogEntry> {
    let mut out = Vec::new();
    let Ok(f) = fs::File::open(path) else { return out };
    for line in BufReader::new(f).lines().map_while(Result::ok) {
        if let Ok(e) = serde_json::from_str::<LogEntry>(&line) {
            out.push(e);
        }
    }
    out
}

/// 把 “yyyy-MM-dd HH:mm:ss.SSS” 解析成距 1970-01-01 的秒数
fn parse_time(text: &str) -> Option<i64> {
    if text.len() < 19 { return None; }
    let num = |a: usize, z: usize| text.get(a..z).and_then(|s| s.parse::<u16>().ok());
    Some(civil_to_unix(num(0, 4)?, num(5, 7)?, num(8, 10)?, num(11, 13)?, num(14, 16)?, num(17, 19)?))
}
