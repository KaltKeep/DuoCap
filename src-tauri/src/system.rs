//! 与系统交互的小功能：默认截图目录、打开文件夹、文件夹选择器、复制文本到剪贴板。
//! 全部使用操作系统公开接口。

use std::{io, path::{Path, PathBuf}};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{GlobalFree, HANDLE, HWND},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        },
        UI::Shell::{FileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, IFileOpenDialog, SIGDN_FILESYSPATH},
    },
};

use crate::winx::wide;
use crate::i18n;

/// 系统默认的截图目录：图片\DuoCap。目录不存在时会自动创建。
pub fn default_screenshots_dir() -> PathBuf {
    let base = known_folder(&windows::Win32::UI::Shell::FOLDERID_Pictures)
        .map(|p| p.join("DuoCap"))
        .unwrap_or_else(|| PathBuf::from("DuoCap"));
    let _ = std::fs::create_dir_all(&base);
    base
}

/// 读取系统的“已知文件夹”路径
fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::SHGetKnownFolderPath;
    let ptr = unsafe { SHGetKnownFolderPath(id, Default::default(), None) }.ok()?;
    let text = take_pwstr(ptr);
    unsafe { CoTaskMemFree(Some(ptr.0 as *const _)) };
    Some(PathBuf::from(text))
}

/// 把系统分配的宽字符串复制成 Rust 字符串（不改变原内存）
fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let units = unsafe { ptr.as_wide() };
    let len = units.iter().position(|c| *c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..len])
}

/// 用系统默认方式打开文件夹
pub fn open_folder(path: &Path) -> io::Result<()> {
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let folder = wide(&path.display().to_string());
    let verb = wide("open");
    // 返回值 <= 32 表示失败（例如路径已被删除）
    let code = unsafe { ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(folder.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if code.0 as isize <= 32 {
        Err(io::Error::new(io::ErrorKind::NotFound, i18n::tr("系统拒绝打开该文件夹", "The system refused to open this folder")))
    } else {
        Ok(())
    }
}

/// 弹出系统的“选择文件夹”对话框（由用户主动点击触发），返回所选路径。
/// 必须在 STA 线程上调用，因此调用方应把它放到独立线程中执行。
pub fn pick_folder(parent: Option<HWND>) -> Option<PathBuf> {
    // 即使失败也要配对调用 CoUninitialize
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
    let result = pick_folder_inner(parent);
    if initialized {
        unsafe { CoUninitialize() };
    }
    result
}

fn pick_folder_inner(parent: Option<HWND>) -> Option<PathBuf> {
    let dialog: IFileOpenDialog = unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }.ok()?;
    unsafe {
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dialog.Show(parent).ok()?;
        let item = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = PathBuf::from(take_pwstr(name));
        CoTaskMemFree(Some(name.0 as *const _));
        Some(path)
    }
}

/// 把文本复制到剪贴板
pub fn copy_text(text: &str) -> bool {
    use windows::Win32::System::{DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData}, Ole::CF_UNICODETEXT};
    // 包含结尾的 0
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let Ok(memory) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) }) else { return false };
    let copied = unsafe {
        let dst = GlobalLock(memory) as *mut u16;
        if dst.is_null() {
            false
        } else {
            std::ptr::copy_nonoverlapping(units.as_ptr(), dst, units.len());
            let _ = GlobalUnlock(memory);
            true
        }
    };
    if !copied {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return false;
    }

    let stored = unsafe {
        if !OpenClipboard(None).is_ok() {
            false
        } else {
            // 设置成功后，剪贴板接管这块内存，不再由我们释放
            let ok = EmptyClipboard().is_ok() && SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).is_ok();
            let _ = CloseClipboard();
            ok
        }
    };
    if !stored {
        let _ = unsafe { GlobalFree(Some(memory)) };
    }
    stored
}
