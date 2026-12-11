//! 截图模块入口：屏幕枚举、目标屏幕选择、画面合成。
//!
//! 坐标一律使用“虚拟桌面物理像素坐标”：
//! 主屏左上角为原点，位于主屏左侧或上方的副屏坐标为负数。
//! 本进程按 Per-Monitor V2 声明了 DPI 感知，因此这些坐标与截取到的画面像素一一对应，
//! 不会因为各屏缩放比例不同而错位。

pub mod dda;
pub mod encode;

use windows::{
    core::BOOL,
    Win32::{
        Foundation::{LPARAM, POINT, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::WindowsAndMessaging::{
            GetCursorPos, GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        },
    },
};

use crate::{i18n, settings::CaptureRange};

/// 截图失败，附带可直接写入日志的原因说明
#[derive(Debug)]
pub enum CaptureError {
    /// 受保护内容（DRM）无法截取
    Protected,
    /// 其他采集失败
    Failed(String),
}

impl CaptureError {
    /// 写入日志用的原因文字
    pub fn reason(&self) -> String {
        match self {
            CaptureError::Protected => i18n::tr("受保护内容(DRM)无法截取", "Protected content (DRM) cannot be captured").to_string(),
            CaptureError::Failed(msg) => i18n::with_detail("捕获画面失败", "Screen capture failed", msg),
        }
    }
}

/// 一块显示器的信息
#[derive(Clone, Debug)]
pub struct MonitorInfo {
    /// 显示器句柄
    pub handle: HMONITOR,
    /// 在虚拟桌面中的位置与大小（物理像素）
    pub rc: RECT,
    /// 是否主屏
    pub primary: bool,
}

impl MonitorInfo {
    /// 日志里显示的名称，例如“屏幕 2（2560×1440 @ -2560,0）”
    pub fn describe(&self, index: usize) -> String {
        let (w, h) = (self.rc.right - self.rc.left, self.rc.bottom - self.rc.top);
        if i18n::is_en() {
            format!("Display {} ({}×{} @ {},{})", index + 1, w, h, self.rc.left, self.rc.top)
        } else {
            format!("屏幕 {}（{}×{} @ {},{}）", index + 1, w, h, self.rc.left, self.rc.top)
        }
    }
}

/// 枚举当前所有显示器。每次截图前重新枚举，因此热插拔后立即生效。
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    struct Ctx {
        list: Vec<MonitorInfo>,
    }
    unsafe extern "system" fn callback(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        let mut info = MONITORINFO::default();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(handle, &mut info).as_bool() {
            ctx.list.push(MonitorInfo {
                handle,
                rc: info.rcMonitor,
                primary: (info.dwFlags & MONITORINFOF_PRIMARY) != 0,
            });
        }
        BOOL(1)
    }
    let mut ctx = Ctx { list: Vec::new() };
    let ptr = &mut ctx as *mut Ctx;
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(callback), LPARAM(ptr as isize)) };
    ctx.list
}

/// 根据设置选出本次要截取的屏幕，返回 (屏幕列表, 日志用描述)
pub fn select_monitors(range: CaptureRange) -> (Vec<MonitorInfo>, String) {
    let all = enumerate_monitors();
    if all.is_empty() {
        return (all, i18n::tr("未检测到显示器", "No display detected").to_string());
    }
    let cursor_target = if range == CaptureRange::Cursor { cursor_monitor() } else { None };
    let picked: Vec<MonitorInfo> = all
        .iter()
        .filter(|m| match range {
            CaptureRange::All => true,
            // 鼠标位置无法确定时退回到主屏，保证截图不会落空
            CaptureRange::Cursor => cursor_target.map_or(m.primary, |h| h == m.handle),
            CaptureRange::Primary => m.primary,
        })
        .cloned()
        .collect();
    // 屏幕编号沿用系统枚举顺序，与“显示设置”里的屏幕编号一致
    let desc = if range == CaptureRange::All {
        let bounds = union_rect(&picked);
        if i18n::is_en() {
            format!("All screens ({} displays, {}×{})", picked.len(), bounds.right - bounds.left, bounds.bottom - bounds.top)
        } else {
            format!("全部屏幕（{} 块，{}×{}）", picked.len(), bounds.right - bounds.left, bounds.bottom - bounds.top)
        }
    } else {
        picked
            .iter()
            .filter_map(|m| all.iter().position(|a| a.handle == m.handle).map(|i| m.describe(i)))
            .collect::<Vec<_>>()
            .join(i18n::tr("、", ", "))
    };
    (picked, desc)
}

/// 鼠标当前所在的显示器句柄
fn cursor_monitor() -> Option<HMONITOR> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok()?;
    Some(unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) })
}

/// 多块屏幕覆盖的最小矩形区域
fn union_rect(monitors: &[MonitorInfo]) -> RECT {
    let mut r = monitors[0].rc;
    for m in &monitors[1..] {
        r.left = r.left.min(m.rc.left);
        r.top = r.top.min(m.rc.top);
        r.right = r.right.max(m.rc.right);
        r.bottom = r.bottom.max(m.rc.bottom);
    }
    r
}

/// 采集到的一幅完整图像（BGRA 8 位，逐行紧密排列）
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    /// 图像左上角在虚拟桌面中的坐标
    pub origin_x: i32,
    pub origin_y: i32,
    /// BGRA 像素数据，长度 = width × height × 4
    pub pixels: Vec<u8>,
}

impl CapturedImage {
    /// 为一组屏幕创建合成画布；未被任何屏幕覆盖的区域保持黑色
    pub fn for_region(rc: RECT) -> Result<Self, CaptureError> {
        let width = rc.right - rc.left;
        let height = rc.bottom - rc.top;
        if width <= 0 || height <= 0 || width > 65535 || height > 65535 {
            return Err(CaptureError::Failed(i18n::tr("屏幕区域尺寸无效", "Invalid screen area size").to_string()));
        }
        let len = width as usize * height as usize * 4;
        // 大块内存由系统直接分配（而不是走进程堆），释放后立刻归还给系统
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(|_| CaptureError::Failed(i18n::tr("内存不足，无法分配截图缓冲区", "Not enough memory for the capture buffer").to_string()))?;
        pixels.resize(len, 0);
        Ok(Self { width: width as u32, height: height as u32, origin_x: rc.left, origin_y: rc.top, pixels })
    }

    /// 把一块屏幕的画面写入画布的对应位置。
    ///
    /// `src` 为采集到的原始数据，`format` 为其像素格式。画布坐标按屏幕在虚拟桌面中的位置计算，
    /// 所以负坐标副屏与不同缩放比例的屏幕都能放到正确位置。
    fn blit(
        &mut self,
        src: &[u8],
        src_stride: usize,
        src_row_bytes: usize,
        src_w: u32,
        src_h: u32,
        format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
        rc: &RECT,
    ) -> Result<(), String> {
        use windows::Win32::Graphics::Dxgi::Common::*;
        let off_x = rc.left - self.origin_x;
        let off_y = rc.top - self.origin_y;
        if off_x < 0 || off_y < 0 || off_x as u64 + src_w as u64 > self.width as u64 || off_y as u64 + src_h as u64 > self.height as u64 {
            return Err(i18n::tr("屏幕位置与画面尺寸不一致", "Screen position does not match the captured size").to_string());
        }
        let dst_stride = self.width as usize * 4;
        let expected = src_stride.saturating_mul(src_h as usize);
        if src.len() < expected || src_row_bytes > src_stride {
            return Err(i18n::tr("画面数据不完整", "Captured image data is incomplete").to_string());
        }
        for y in 0..src_h as usize {
            let from = &src[y * src_stride..y * src_stride + src_row_bytes];
            let to = &mut self.pixels[(off_y as usize + y) * dst_stride + off_x as usize * 4..][..src_w as usize * 4];
            match format {
                // 常规桌面：BGRA 8 位，直接整行拷贝
                DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => to.copy_from_slice(from),
                // HDR 桌面：10 位色深，按位拆出 R/G/B
                DXGI_FORMAT_R10G10B10A2_UNORM => {
                    for (d, s) in to.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
                        let v = u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                        let r = (v & 0x3FF) * 255 / 1023;
                        let g = ((v >> 10) & 0x3FF) * 255 / 1023;
                        let b = ((v >> 20) & 0x3FF) * 255 / 1023;
                        d[0] = b as u8; d[1] = g as u8; d[2] = r as u8; d[3] = 255;
                    }
                }
                // HDR 桌面：16 位半精度浮点，内存中通道顺序为 B、G、R、A
                DXGI_FORMAT_R16G16B16A16_FLOAT => {
                    for (d, s) in to.chunks_exact_mut(4).zip(from.chunks_exact(8)) {
                        let f = |i: usize| f16_to_f32(u16::from_le_bytes([s[i * 2], s[i * 2 + 1]]));
                        d[0] = linear_to_srgb(f(0));
                        d[1] = linear_to_srgb(f(1));
                        d[2] = linear_to_srgb(f(2));
                        d[3] = 255;
                    }
                }
                _ => return Err(i18n::tr("无法识别的桌面像素格式", "Unrecognized desktop pixel format").to_string()),
            }
        }
        Ok(())
    }
}

/// IEEE 半精度浮点转单精度
fn f16_to_f32(v: u16) -> f32 {
    let sign = ((v & 0x8000) as u32) << 16;
    let exp = ((v >> 10) & 0x1F) as u32;
    let frac = (v & 0x3FF) as u32;
    let bits = match exp {
        0 => {
            if frac == 0 { sign } else {
                // 非规格化数：换算成规格化表示
                let e = frac.leading_zeros() - 21;
                sign | ((127 - 15 - e) << 23) | (frac << (14 - e))
            }
        }
        0x1F => sign | 0x7F80_0000 | (frac << 13),
        _ => sign | ((exp + 112) << 23) | (frac << 13),
    };
    f32::from_bits(bits)
}

/// 线性光转 sRGB（0–255）。高于 1.0 的高光直接截到最亮，保证 HDR 桌面也能得到可看的图片。
fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let v = if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5) as u8
}

/// 执行一次完整截图：选定屏幕 → 逐屏采集 → 合成
pub fn capture(monitors: &[MonitorInfo]) -> Result<CapturedImage, CaptureError> {
    if monitors.is_empty() {
        return Err(CaptureError::Failed(i18n::tr("未找到目标显示器", "Target display not found").to_string()));
    }
    let mut image = CapturedImage::for_region(union_rect(monitors))?;
    for m in monitors {
        dda::capture_monitor_into(m, &mut image)?;
    }
    Ok(image)
}

/// 虚拟桌面的总尺寸（物理像素），仅用于诊断信息
pub fn virtual_screen_size() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}
