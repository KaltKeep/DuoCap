//! 通用的小工具：宽字符串转换、本地时间格式化、文件时间换算。
//! 这些函数被配置、日志、截图等多个模块共用，集中放置避免重复实现。

use windows::{core::PCWSTR, Win32::Foundation::SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// 把 UTF-8 字符串转换成 Windows API 需要的“以 0 结尾的宽字符串”
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 读取系统本地时间
pub fn local_time() -> SYSTEMTIME {
    // SAFETY: GetLocalTime 只向调用方提供的结构体写入数据，没有任何前置条件
    unsafe { GetLocalTime() }
}

/// 格式化为 yyyy-MM-dd HH:mm:ss.SSS
pub fn format_full(t: &SYSTEMTIME) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// 格式化为 yyyyMMdd
pub fn format_date(t: &SYSTEMTIME) -> String {
    format!("{:04}{:02}{:02}", t.wYear, t.wMonth, t.wDay)
}

/// 格式化为 HHmmss
pub fn format_time(t: &SYSTEMTIME) -> String {
    format!("{:02}{:02}{:02}", t.wHour, t.wMinute, t.wSecond)
}

/// 当前时间距 1970-01-01 的秒数
pub fn unix_seconds(t: &SYSTEMTIME) -> i64 {
    civil_to_unix(t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// 把公历日期时间换算成距 1970-01-01 的秒数（儒略日算法，适用范围广且无时区歧义）
pub fn civil_to_unix(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> i64 {
    // 把 3 月当作一年的第一个月，使闰日落在年末，简化计算
    let (y, m) = if month <= 2 { (year as i64 - 1, month as i64 + 12) } else { (year as i64, month as i64) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m - 3) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    days * 86400 + hour as i64 * 3600 + minute as i64 * 60 + second as i64
}

/// 操作系统版本描述，用于诊断信息（读取系统注册表中的版本记录）
pub fn os_description() -> String {
    use windows::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_LOCAL_MACHINE, RegGetValueW, REG_ROUTINE_FLAGS, RRF_RT_REG_SZ},
    };
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let read = |name: &str| -> Option<String> {
        let (key, value) = (wide(KEY), wide(name));
        let mut buf = [0u16; 128];
        let mut size = (buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(key.as_ptr()),
                PCWSTR(value.as_ptr()),
                REG_ROUTINE_FLAGS(RRF_RT_REG_SZ.0),
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        // 返回的字节数包含结尾的 0
        let len = (size as usize / 2).saturating_sub(1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    };
    let name = read("ProductName").unwrap_or_else(|| "Windows".to_string());
    format!("{} (Build {})", name.trim(), read("CurrentBuildNumber").unwrap_or_default())
}

/// 去掉文件名里不允许出现的字符，并限制长度，避免用户输入导致保存失败
pub fn sanitize_filename(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .filter(|c| !c.is_control())
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "Screenshot".to_string()
    } else {
        cleaned.chars().take(80).collect()
    }
}
