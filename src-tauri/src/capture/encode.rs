//! 图片编码与保存模块。
//!
//! - PNG / JPG：使用系统自带的 WIC 编码器（无需额外依赖，按需加载）；
//! - WebP：系统只自带解码器，因此使用 libwebp 编码；
//! - 所有编码缓冲区只在函数调用期间存在，保存完成后立即释放。
//!
//! 保存失败时会把系统错误码归类成需求中列出的具体原因。

use std::{io, path::Path};
use windows::{
    core::{HRESULT, PCWSTR, PWSTR},
    Win32::{
        Graphics::Imaging::*,
        Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STGC_DEFAULT, STGM_CREATE, STGM_SHARE_DENY_WRITE, STGM_WRITE, StructuredStorage::{IPropertyBag2, PROPBAG2}},
            Variant::VARIANT,
        },
        UI::Shell::SHCreateStreamOnFileEx,
    },
};

use super::CapturedImage;
use crate::{i18n, settings::ImageFormat};
use crate::winx::wide;

/// 保存失败的分类
#[derive(Debug)]
pub enum SaveError {
    /// 磁盘空间不足
    DiskFull,
    /// 目标文件正被其他程序占用
    InUse,
    /// 保存路径无效（目录不存在、U 盘已拔出等）
    InvalidPath,
    /// 目标位置只读或没有写入权限
    AccessDenied,
    /// 编码器错误
    Codec(String),
}

impl SaveError {
    /// 写入日志用的原因文字
    pub fn reason(&self) -> String {
        match self {
            SaveError::DiskFull => i18n::tr("磁盘空间不足", "Not enough disk space").to_string(),
            SaveError::InUse => i18n::tr("文件写入被占用", "The file is locked by another program").to_string(),
            SaveError::InvalidPath => i18n::tr("保存路径无效", "The save path is invalid").to_string(),
            SaveError::AccessDenied => {
                i18n::tr("保存路径无效（目标只读或无写入权限）", "The save path is invalid (read-only or no write permission)").to_string()
            }
            SaveError::Codec(msg) => i18n::with_detail("图片编码失败", "Image encoding failed", msg),
        }
    }

    /// 这种错误是否应当“回退到默认目录再试一次”
    pub fn should_fallback(&self) -> bool {
        matches!(self, SaveError::InvalidPath | SaveError::AccessDenied)
    }
}

/// 把 Windows 错误码归类
fn from_win32(code: u32) -> SaveError {
    match code {
        // ERROR_DISK_FULL / ERROR_HANDLE_DISK_FULL
        112 | 39 => SaveError::DiskFull,
        // ERROR_SHARING_VIOLATION / ERROR_LOCK_VIOLATION / ERROR_USER_MAPPED_FILE
        32 | 33 | 1224 => SaveError::InUse,
        // ERROR_ACCESS_DENIED
        5 => SaveError::AccessDenied,
        // 各类“路径/文件名/设备不可用”
        2 | 3 | 15 | 21 | 53 | 67 | 87 | 123 | 161 | 206 | 1231 | 1232 => SaveError::InvalidPath,
        _ => {
            let msg = if i18n::is_en() {
                format!("write failed (Win32 error {code})")
            } else {
                format!("写入失败（系统错误 {}）", code)
            };
            SaveError::Codec(msg)
        }
    }
}

/// 把标准库的 IO 错误归类
fn from_io(e: &io::Error) -> SaveError {
    match e.raw_os_error() {
        Some(code) => from_win32(code as u32),
        None => match e.kind() {
            io::ErrorKind::StorageFull => SaveError::DiskFull,
            io::ErrorKind::PermissionDenied => SaveError::AccessDenied,
            _ => SaveError::Codec(i18n::with_detail("写入失败", "Write failed", e)),
        },
    }
}

/// 文件扩展名（不含点）
pub fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpg => "jpg",
        ImageFormat::Webp => "webp",
    }
}

/// 把图像编码并保存到指定路径。调用线程必须已经初始化 COM（仅 PNG / JPG 需要系统编码器）。
pub fn save_image(image: &CapturedImage, format: ImageFormat, quality: u8, path: &Path) -> Result<(), SaveError> {
    let result = match format {
        ImageFormat::Png | ImageFormat::Jpg => save_with_wic(image, format, quality, path),
        ImageFormat::Webp => save_with_webp(image, quality, path),
    };
    if result.is_err() {
        // 清理可能残留的不完整文件，避免留下损坏图片
        let _ = std::fs::remove_file(path);
    }
    result
}

/// 使用 WIC 编码 PNG / JPG
fn save_with_wic(image: &CapturedImage, format: ImageFormat, quality: u8, path: &Path) -> Result<(), SaveError> {
    let file: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    // 直接写入文件的流：数据边编码边落盘，不在内存里再攒一份完整图片
    let stream = unsafe {
        SHCreateStreamOnFileEx(
            PCWSTR(file.as_ptr()),
            STGM_CREATE.0 | STGM_WRITE.0 | STGM_SHARE_DENY_WRITE.0,
            FILE_ATTRIBUTE_NORMAL.0,
            true,
            None,
        )
    }
    .map_err(|e| from_win32(win32_code(e.code())))?;

    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(|_| SaveError::Codec(i18n::tr("无法加载系统图片编码器", "Could not load the system image encoder").to_string()))?;
    let container = match format {
        ImageFormat::Png => GUID_ContainerFormatPng,
        _ => GUID_ContainerFormatJpeg,
    };
    let encoder = unsafe { factory.CreateEncoder(&container, std::ptr::null()) }.map_err(codec_error)?;
    unsafe { encoder.Initialize(&stream, WICBitmapEncoderNoCache) }.map_err(codec_error)?;

    let mut frame: Option<IWICBitmapFrameEncode> = None;
    let mut options: Option<IPropertyBag2> = None;
    unsafe { encoder.CreateNewFrame(&mut frame, &mut options) }.map_err(codec_error)?;
    let (Some(frame), Some(options)) = (frame, options) else {
        return Err(SaveError::Codec(i18n::tr("编码器未能创建图像帧", "The encoder could not create an image frame").to_string()));
    };
    if format == ImageFormat::Jpg {
        // JPG 质量取值 0.0–1.0，必须在帧初始化之前设置。
        // 属性包按 PROPBAG2 结构接收属性：先登记属性名，再给出对应的值
        let name = wide("ImageQuality");
        let bag = PROPBAG2 { pstrName: PWSTR(name.as_ptr() as *mut u16), ..Default::default() };
        let value = VARIANT::from(quality as f32 / 100.0);
        unsafe { options.Write(1, &bag, &value) }.map_err(codec_error)?;
    }
    unsafe { frame.Initialize(&options) }.map_err(codec_error)?;

    let stride = image.width as usize * 4;
    let bitmap =
        unsafe { factory.CreateBitmapFromMemory(image.width, image.height, &GUID_WICPixelFormat32bppBGRA, stride as u32, &image.pixels) }.map_err(codec_error)?;
    // WriteSource 会按目标格式自动完成像素格式转换
    unsafe {
        frame.WriteSource(&bitmap, std::ptr::null()).map_err(codec_error)?;
        frame.Commit().map_err(codec_error)?;
        encoder.Commit().map_err(codec_error)?;
        // 确保编码器输出的数据全部交给文件流，再随流关闭落盘
        stream.Commit(STGC_DEFAULT).map_err(codec_error)?;
    }
    // 流在离开作用域时关闭，文件随之写完并关闭
    drop(stream);
    Ok(())
}

/// 使用 libwebp 编码 WebP。`quality` 为 1–100，数值越高画质越好、文件越大。
fn save_with_webp(image: &CapturedImage, quality: u8, path: &Path) -> Result<(), SaveError> {
    // 画面在内存中是 BGRA 顺序，libwebp 需要 RGBA，因此先交换红蓝两个通道
    let mut rgba = Vec::with_capacity(image.pixels.len());
    for px in image.pixels.chunks_exact(4) {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    let encoded = webp::Encoder::from_rgba(&rgba, image.width, image.height).encode(quality as f32);
    // WebPMemory 本身就是编码后的字节序列
    std::fs::write(path, &*encoded).map_err(|e| from_io(&e))
}

/// 取出 HRESULT 中携带的 Win32 错误码（仅对“由系统错误码生成的 HRESULT”有意义）
fn win32_code(hr: HRESULT) -> u32 {
    (hr.0 as u32) & 0xFFFF
}

/// WIC 调用失败时带上错误码，方便排查
fn codec_error(e: windows::core::Error) -> SaveError {
    let code = win32_code(e.code());
    // FACILITY_WIN32(7) 表示这个 HRESULT 只是对系统错误码的包装
    if ((e.code().0 as u32 >> 16) & 0x1FFF) == 7 && code != 0 {
        from_win32(code)
    } else {
        SaveError::Codec(format!("0x{:08X}", e.code().0 as u32))
    }
}
