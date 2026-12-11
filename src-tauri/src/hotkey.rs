//! 全局热键模块。
//!
//! 在独立线程上创建一个不可见的顶层窗口，用系统 API RegisterHotKey 注册热键。
//! 选择“顶层但不可见”而不是“仅消息窗口”，是为了能收到系统广播的
//! 休眠唤醒等通知，以便在唤醒后确认热键仍然有效。
//!
//! 所有失败都只通过回调上报（播放提示音 / 写日志 / 托盘标记），绝不弹窗。

use std::{collections::VecDeque, sync::{Arc, Mutex, mpsc}, time::Duration};
use windows::{
    core::{HRESULT, w},
    Win32::{
        Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey},
            WindowsAndMessaging::*,
        },
    },
};

use crate::{i18n, settings::Hotkey};

/// 热键窗口使用的热键编号
const HOTKEY_ID: i32 = 0xB001;
/// 自定义消息：通知线程读取并执行新的热键指令
const WM_APPLY: u32 = WM_APP + 1;

/// 热键注册失败的原因。
///
/// 只保存原因本身、不保存文字：显示时再按当前语言生成，
/// 这样切换语言后托盘与设置页的提示会立即跟着变。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HotkeyError {
    /// 已被其他程序占用
    Occupied,
    /// 被系统保留或不可用
    Reserved,
    /// 冲突检测本身失败
    ProbeFailed,
}

impl HotkeyError {
    /// 显示给用户的说明
    pub fn text(self) -> String {
        match self {
            HotkeyError::Occupied => {
                i18n::tr("热键被占用", "Hotkey is already in use by another program").to_string()
            }
            HotkeyError::Reserved => {
                i18n::tr("热键被系统保留或不可用", "Hotkey is reserved by Windows or unavailable").to_string()
            }
            HotkeyError::ProbeFailed => i18n::tr("检测失败", "Check failed").to_string(),
        }
    }
}

/// 发给热键线程的指令
pub enum Command {
    /// 更换热键
    Set(Hotkey),
    /// 暂时注销热键（设置页录制新热键期间使用，否则按下现有热键会直接触发截图）
    Suspend,
    /// 恢复热键
    Resume,
}

/// 热键线程的控制句柄
#[derive(Clone)]
pub struct HotkeyHandle {
    shared: Arc<Shared>,
}

impl HotkeyHandle {
    /// 向热键线程发送指令
    pub fn send(&self, cmd: Command) {
        if let Ok(mut q) = self.shared.queue.lock() {
            q.push_back(cmd);
        }
        if let Ok(hwnd) = self.shared.hwnd.lock() {
            if *hwnd != 0 {
                unsafe { let _ = PostMessageW(Some(HWND(*hwnd as *mut _)), WM_APPLY, WPARAM(0), LPARAM(0)); }
            }
        }
    }
}

/// 线程与窗口过程共享的状态
struct Shared {
    /// 待执行的指令
    queue: Mutex<VecDeque<Command>>,
    /// 当前热键
    current: Mutex<Hotkey>,
    /// 热键是否处于暂停状态
    suspended: Mutex<bool>,
    /// 热键窗口句柄（创建完成后才为非 0）。窗口句柄是指针类型，不能在线程间传递，
    /// 因此这里以整数形式保存
    hwnd: Mutex<isize>,
    /// 热键被按下时的回调
    on_fire: Box<dyn Fn() + Send + Sync>,
    /// 注册结果的回调：Ok 表示热键可用；Err 携带失败原因
    on_result: Box<dyn Fn(Result<(), HotkeyError>) + Send + Sync>,
}

/// 启动热键线程。`initial` 为启动时要注册的热键。
pub fn spawn(
    initial: Hotkey,
    on_fire: impl Fn() + Send + Sync + 'static,
    on_result: impl Fn(Result<(), HotkeyError>) + Send + Sync + 'static,
) -> HotkeyHandle {
    let shared = Arc::new(Shared {
        queue: Mutex::new(VecDeque::new()),
        current: Mutex::new(initial),
        suspended: Mutex::new(false),
        hwnd: Mutex::new(0),
        on_fire: Box::new(on_fire),
        on_result: Box::new(on_result),
    });
    let handle = HotkeyHandle { shared: Arc::clone(&shared) };
    let thread_shared = Arc::clone(&shared);
    // 窗口过程通过 GWLP_USERDATA 找回状态；这里把 Arc 转成裸指针，窗口销毁时再还原。
    // 裸指针不能在线程间传递，因此先转成整数再交给线程
    let raw = Arc::into_raw(thread_shared) as *mut core::ffi::c_void;
    let raw = raw as usize;
    std::thread::Builder::new()
        .name("hotkey".to_string())
        .spawn(move || run_thread(raw))
        .expect("failed to spawn hotkey thread");
    // 等待窗口创建完成，保证返回后指令不会丢失
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while shared.hwnd.lock().map(|h| *h == 0).unwrap_or(false) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    handle
}

/// 热键线程主体
fn run_thread(raw: usize) {
    let raw = raw as *mut core::ffi::c_void;
    let shared = unsafe { Arc::from_raw(raw as *const Shared) };
    let hinstance = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let class = w!("DuoCapHotkeyWindow");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wndproc),
        hInstance: HINSTANCE(hinstance.0),
        lpszClassName: class,
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("DuoCap"),
            // 不可见的普通顶层窗口：能收到系统广播，但不会显示在任何地方
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(hinstance.0)),
            Some(raw),
        )
    };
    let Ok(hwnd) = hwnd else { return };
    if let Ok(mut h) = shared.hwnd.lock() {
        *h = hwnd.0 as isize;
    }
    // 把状态指针挂到窗口上，窗口过程据此取回
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize) };

    // 注册启动时的热键；失败同样走回调（失败音 + 日志 + 托盘红点），不会静默失效
    let current = *shared.current.lock().unwrap_or_else(|e| e.into_inner());
    register(&shared, hwnd, current);

    // 标准消息循环
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, Some(hwnd), 0, 0) }.as_bool() {
        let _ = unsafe { TranslateMessage(&msg) };
        unsafe { DispatchMessageW(&msg) };
    }
    // 线程结束。窗口已不存在；由 into_raw 交出的那份引用随进程存活，无需在此释放
}

/// 窗口过程
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut core::ffi::c_void;
    if raw.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let shared = unsafe { &*(raw as *const Shared) };
    match msg {
        WM_HOTKEY => {
            (shared.on_fire)();
            LRESULT(0)
        }
        WM_APPLY => {
            // 一次取出全部待执行指令，依次处理
            let pending: Vec<Command> = shared.queue.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
            for cmd in pending {
                match cmd {
                    Command::Set(h) => {
                        *shared.current.lock().unwrap_or_else(|e| e.into_inner()) = h;
                        *shared.suspended.lock().unwrap_or_else(|e| e.into_inner()) = false;
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                        register(shared, hwnd, h);
                    }
                    Command::Suspend => {
                        *shared.suspended.lock().unwrap_or_else(|e| e.into_inner()) = true;
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                    }
                    Command::Resume => {
                        *shared.suspended.lock().unwrap_or_else(|e| e.into_inner()) = false;
                        let h = *shared.current.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                        register(shared, hwnd, h);
                    }
                }
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            // 休眠唤醒后重新注册一次：成功说明热键可用；失败则按冲突流程反馈
            if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize {
                if !*shared.suspended.lock().unwrap_or_else(|e| e.into_inner()) {
                    let h = *shared.current.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                    register(shared, hwnd, h);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}


/// 注册当前热键；结果（成功或失败原因）通过回调上报
fn register(shared: &Shared, hwnd: HWND, hotkey: Hotkey) {
    (shared.on_result)(try_register(Some(hwnd), HOTKEY_ID, hotkey, true));
}

/// 把热键的修饰键转换成系统标志；`no_repeat` 为 true 时附带“按住不重复触发”
fn modifiers(hotkey: &Hotkey, no_repeat: bool) -> HOT_KEY_MODIFIERS {
    let mut m = 0;
    if hotkey.alt { m |= MOD_ALT.0 }
    if hotkey.ctrl { m |= MOD_CONTROL.0 }
    if hotkey.shift { m |= MOD_SHIFT.0 }
    if hotkey.win { m |= MOD_WIN.0 }
    if no_repeat { m |= MOD_NOREPEAT.0 }
    HOT_KEY_MODIFIERS(m)
}

/// 调用 RegisterHotKey，并把系统返回的错误转换成原因
fn try_register(hwnd: Option<HWND>, id: i32, hotkey: Hotkey, no_repeat: bool) -> Result<(), HotkeyError> {
    match unsafe { RegisterHotKey(hwnd, id, modifiers(&hotkey, no_repeat), hotkey.key) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == HRESULT::from_win32(ERROR_HOTKEY_ALREADY_REGISTERED.0) => Err(HotkeyError::Occupied),
        // 其余情况（例如系统保留的组合键）同样不允许静默失效
        Err(_) => Err(HotkeyError::Reserved),
    }
}

/// 尝试注册一个热键，用于设置页的“检测冲突”按钮。检测结果直接返回给调用方，不弹窗。
///
/// 返回 Ok 表示可用（检测完成后立即注销，不会真正占用）；Err 为冲突原因。
pub fn probe(hotkey: Hotkey) -> Result<(), HotkeyError> {
    // 在独立线程上瞬时注册再注销，避免影响本程序正在使用的热键
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let outcome = try_register(None, 0, hotkey, false);
        if outcome.is_ok() {
            let _ = unsafe { UnregisterHotKey(None, 0) };
        }
        let _ = tx.send(outcome);
    });
    rx.recv().unwrap_or(Err(HotkeyError::ProbeFailed))
}
