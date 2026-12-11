//! DXGI Desktop Duplication 采集模块。
//!
//! 只使用操作系统公开的桌面复制 API（IDXGIOutputDuplication），
//! 在本进程内读取桌面画面，不涉及任何进程注入、钩子或驱动。
//!
//! 每次截图都现场创建设备并在结束后立即释放，不做常驻预分配。

use windows::{
    core::Interface,
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL},
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        UI::WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE},
    },
};

use super::{CaptureError, CapturedImage, MonitorInfo};
use crate::i18n;

/// 单块屏幕采集失败的原因
enum StepError {
    /// 受保护内容（DRM）无法截取，不重试
    Protected,
    /// 可能是瞬时问题（刚切换分辨率、桌面刚恢复等），允许重试一次
    Transient(String),
}

/// 构造一个“可重试一次”的采集错误
fn transient(msg: impl Into<String>) -> StepError {
    StepError::Transient(msg.into())
}

/// 让 `?` 能直接作用于 Windows API 的返回值
impl From<windows::core::Error> for StepError {
    fn from(e: windows::core::Error) -> Self {
        map_hresult(e.code())
    }
}

/// 采集一块屏幕，失败时最多重试一次（间隔不小于 200ms）。
pub fn capture_monitor_into(monitor: &MonitorInfo, dst: &mut CapturedImage) -> Result<(), CaptureError> {
    match try_capture(monitor, dst) {
        Err(StepError::Transient(msg)) => {
            std::thread::sleep(std::time::Duration::from_millis(200));
            match try_capture(monitor, dst) {
                Err(StepError::Transient(msg2)) => {
                    let reason = if i18n::is_en() {
                        format!("{msg}; still failing after one retry: {msg2}")
                    } else {
                        format!("{msg}；重试一次后仍失败：{msg2}")
                    };
                    Err(CaptureError::Failed(reason))
                }
                Err(StepError::Protected) => Err(CaptureError::Protected),
                Ok(()) => Ok(()),
            }
        }
        Err(StepError::Protected) => Err(CaptureError::Protected),
        Ok(()) => Ok(()),
    }
}

/// 处理当前线程里排队的窗口消息。
/// 桌面复制接口内部依赖窗口消息，线程不处理消息时可能导致取帧等待超时。
fn pump_messages() {
    let mut msg = MSG::default();
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        // 队列里只有系统内部消息，取出即可，无需分发
    }
}

/// 执行一次完整的采集流程
fn try_capture(monitor: &MonitorInfo, dst: &mut CapturedImage) -> Result<(), StepError> {
    pump_messages();

    // 1. 找到这块屏幕对应的显示输出（每块屏幕可能接在不同的显卡上）
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    let output = find_output(&factory, monitor).ok_or_else(|| transient(i18n::tr("未找到屏幕对应的显示输出", "No display output found for this screen")))?;
    let adapter: IDXGIAdapter = unsafe { output.GetParent() }?;

    // 2. 在该显卡上创建 D3D11 设备
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut feature_level: D3D_FEATURE_LEVEL = D3D_FEATURE_LEVEL(0);
    unsafe {
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut feature_level),
            Some(&mut context),
        )
    }?;
    let (Some(device), Some(context)) = (device, context) else {
        return Err(transient(i18n::tr("图形设备创建不完整", "Graphics device was not fully created")));
    };

    // 3. 开始桌面复制
    let output1: IDXGIOutput1 = output.cast()?;
    let duplication: IDXGIOutputDuplication = unsafe { output1.DuplicateOutput(&device) }?;

    // 4. 取得一帧带画面的帧：用短超时循环 + 消息泵等待，最长等待 500ms
    let Some((frame_info, resource)) = acquire_frame(&duplication)? else {
        return Err(transient(i18n::tr(
            "等待桌面画面超时（桌面可能处于锁屏、息屏或远程会话）",
            "Timed out waiting for the desktop frame (the desktop may be locked, asleep, or in a remote session)",
        )));
    };

    // 5. 受保护内容（DRM）无法截取：直接判为失败，不做任何绕过尝试
    if frame_info.ProtectedContentMaskedOut.as_bool() {
        unsafe { duplication.ReleaseFrame() }.ok();
        return Err(StepError::Protected);
    }

    // 6. 把画面复制到 CPU 可读的中转纹理上
    let texture: ID3D11Texture2D = resource.cast()?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { texture.GetDesc(&mut desc) };
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;
    let mut staging: Option<ID3D11Texture2D> = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging)) }?;
    let Some(staging) = staging else { return Err(transient(i18n::tr("无法创建中转纹理", "Could not create the staging texture"))) };

    unsafe {
        context.CopyResource(&staging, &texture);
        // 画面已拷贝到中转纹理，这一帧可以释放了
        duplication.ReleaseFrame()?;
    }

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }?;

    // 7. 逐行拷贝到目标图像（按屏幕在虚拟桌面中的物理坐标定位，天然支持负坐标与混合 DPI）
    let row_bytes = desc.Width as usize * pixel_size(desc.Format);
    let total = mapped.RowPitch as usize * desc.Height as usize;
    let src = unsafe { std::slice::from_raw_parts(mapped.pData as *const u8, total) };
    let result = dst.blit(src, mapped.RowPitch as usize, row_bytes, desc.Width, desc.Height, desc.Format, &monitor.rc);
    unsafe { context.Unmap(&staging, 0) };

    pump_messages();
    result.map_err(transient)
}

/// 等待并取得一帧。返回 Ok(None) 表示在等待时限内没有取得画面；
/// 返回 Ok(Some(..)) 时调用方拷贝完画面后必须调用 ReleaseFrame。
fn acquire_frame(duplication: &IDXGIOutputDuplication) -> windows::core::Result<Option<(DXGI_OUTDUPL_FRAME_INFO, IDXGIResource)>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    loop {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource: Option<IDXGIResource> = None;
        match unsafe { duplication.AcquireNextFrame(50, &mut info, &mut resource) } {
            Ok(()) => {
                // 刚建立桌面复制时，系统会先给出一帧“空帧”：LastPresentTime 与
                // AccumulatedFrames 均为 0，只带鼠标信息，画面部分是空的。
                // 这种帧必须释放掉并继续等待，直到拿到真正包含桌面画面的帧。
                // 带画面的帧不在这里释放，由调用方拷贝完画面后再调用 ReleaseFrame
                if (info.LastPresentTime != 0 || info.AccumulatedFrames != 0) && resource.is_some() {
                    return Ok(Some((info, resource.unwrap())));
                }
                unsafe { duplication.ReleaseFrame() }.ok();
            }
            // 超时不是错误：继续等到截止时间
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                pump_messages();
                if std::time::Instant::now() >= deadline {
                    return Ok(None);
                }
            }
            Err(e) => return Err(e),
        }
    }
}

/// 把 HRESULT 归类到采集错误
fn map_hresult(code: windows::core::HRESULT) -> StepError {
    if code == DXGI_ERROR_UNSUPPORTED || code == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE {
        StepError::Transient(
            i18n::tr(
                "当前桌面不支持画面复制（可能是远程会话或安全桌面）",
                "This desktop does not support duplication (possibly a remote session or secure desktop)",
            )
            .to_string(),
        )
    } else if code == windows::Win32::Foundation::E_ACCESSDENIED {
        StepError::Protected
    } else {
        transient(i18n::tr("桌面复制失败", "Desktop duplication failed"))
    }
}

/// 在所有显卡的所有输出中，找到与目标屏幕句柄对应的那个
fn find_output(factory: &IDXGIFactory1, monitor: &MonitorInfo) -> Option<IDXGIOutput> {
    for i in 0..16 {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        for j in 0..16 {
            match unsafe { adapter.EnumOutputs(j) } {
                Ok(output) => {
                    if let Ok(od) = unsafe { output.GetDesc() } {
                        if od.Monitor == monitor.handle {
                            return Some(output);
                        }
                    }
                }
                Err(_) => break,
            }
        }
    }
    None
}

/// 每个像素占用的字节数；仅支持桌面复制会返回的几种格式
fn pixel_size(format: DXGI_FORMAT) -> usize {
    match format {
        DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
        _ => 4,
    }
}
