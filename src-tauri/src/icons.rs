//! 托盘图标：以同一张基础图标派生出三种状态，避免内嵌多份图片资源。
//!
//! - normal：常态
//! - alert：右下角带红色圆点（热键被占用，或开机自启被用户禁用）
//! - flash：整体提亮，用于截图成功时的短暂动效

use tauri::image::Image;

pub struct TrayIcons {
    pub normal: Image<'static>,
    pub alert: Image<'static>,
    pub flash: Image<'static>,
}

// 告警圆点的颜色。托盘图标由系统在 WebView 之外绘制，无法引用设置页的 --ac- 配色变量。
const ALERT_RGB: [u8; 3] = [0xE5, 0x48, 0x4D];
const RING_RGB: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// 托盘图标边长（像素）
const TRAY_ICON_SIZE: u32 = 32;

pub fn build() -> tauri::Result<TrayIcons> {
    // 直接读取已嵌入程序文件的图标资源（构建时由 Tauri 写入），无需再解码 PNG 文件
    let normal = Image::from_app_icon_resource(TRAY_ICON_SIZE)?;
    let (w, h) = (normal.width(), normal.height());
    let base = normal.rgba().to_vec();
    Ok(TrayIcons {
        alert: Image::new_owned(with_badge(&base, w, h), w, h),
        flash: Image::new_owned(brightened(&base), w, h),
        normal,
    })
}

/// 在右下角叠加“白色描边 + 红色圆点”的告警标记，边缘按距离做抗锯齿
fn with_badge(base: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (cx, cy) = (w as f32 * 0.74, h as f32 * 0.74);
    let (r, ring) = (w as f32 * 0.20, w as f32 * 0.07);
    // 距离小于半径时覆盖率为 1，越过半径后 1px 内线性过渡到 0
    let cover = |radius: f32, d: f32| (radius + 0.5 - d).clamp(0.0, 1.0);
    let mut out = base.to_vec();
    for y in 0..h {
        for x in 0..w {
            let d = (((x as f32 + 0.5) - cx).powi(2) + ((y as f32 + 0.5) - cy).powi(2)).sqrt();
            let dot = cover(r, d);
            let outline = cover(r + ring, d) - dot;
            if dot <= 0.0 && outline <= 0.0 {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            if outline > 0.0 {
                blend(&mut out[i..i + 3], RING_RGB, outline);
            }
            if dot > 0.0 {
                blend(&mut out[i..i + 3], ALERT_RGB, dot);
            }
            out[i + 3] = 255;
        }
    }
    out
}

/// 按覆盖率把一种颜色混合到像素上
fn blend(dst: &mut [u8], src: [u8; 3], a: f32) {
    for k in 0..3 {
        dst[k] = (dst[k] as f32 * (1.0 - a) + src[k] as f32 * a) as u8;
    }
}

/// 整体向白色靠拢，形成一次“闪光”
fn brightened(base: &[u8]) -> Vec<u8> {
    base.iter()
        .enumerate()
        .map(|(i, c)| if i % 4 == 3 { *c } else { c + ((255 - c) as f32 * 0.6) as u8 })
        .collect()
}
