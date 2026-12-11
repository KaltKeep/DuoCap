//! 开机自启模块：通过当前用户的注册表 Run 键实现，不需要管理员权限。
//!
//! 用户在任务管理器的“启动”页里禁用启动项时，系统不会删除 Run 键，
//! 而是写入 StartupApproved\Run 下的一条记录。这里同时读取两处，
//! 以便在启动项被禁用时给托盘图标加上红点提示。

use std::io;
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::{
    core::PCWSTR,
    Win32::System::Registry::{
        HKEY_CURRENT_USER, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, REG_ROUTINE_FLAGS, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    },
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Run 键里的启动项名称
pub const APP_RUN_NAME: &str = "DuoCap";

/// 系统视角下启动项的状态
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupState {
    /// Run 键里没有记录
    NotRegistered,
    /// 已注册，但被用户在任务管理器中禁用
    DisabledByUser,
    /// 已注册且允许启动
    Enabled,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn check(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status.0 as i32))
    }
}

/// 在注册表中写入或删除启动项
pub fn set(enabled: bool) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(APP_RUN_NAME));
    let status = if enabled {
        let exe = std::env::current_exe()?;
        // 路径加引号，避免路径中含有空格时被拆开
        let command = format!("\"{}\"", exe.display());
        let data = wide(&command);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR(name.as_ptr()),
                REG_SZ.0,
                Some(data.as_ptr() as *const _),
                (data.len() * 2) as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr())) }
    };
    // 删除时本来就没有记录，也视为成功
    if !enabled && status == WIN32_ERROR(2) {
        return Ok(());
    }
    check(status)
}

/// 读取启动项在系统中的实际状态
pub fn state() -> StartupState {
    let (key, name) = (wide(RUN_KEY), wide(APP_RUN_NAME));
    // 只查询长度即可判断 Run 键里是否存在记录
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), REG_ROUTINE_FLAGS(RRF_RT_REG_SZ.0), None, None, Some(&mut size))
    };
    if status != ERROR_SUCCESS {
        return StartupState::NotRegistered;
    }
    // Run 键存在，再看用户是否在任务管理器里禁用了它（记录的首字节为 3 表示禁用）
    let approved = wide(APPROVED_KEY);
    let mut data = [0u8; 12];
    let mut size = data.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(approved.as_ptr()),
            PCWSTR(name.as_ptr()),
            REG_ROUTINE_FLAGS(RRF_RT_REG_BINARY.0),
            None,
            Some(data.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if status == ERROR_SUCCESS && size >= 1 && data[0] == 3 {
        StartupState::DisabledByUser
    } else {
        StartupState::Enabled
    }
}
