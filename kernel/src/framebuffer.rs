//! フレームバッファへの描画（最小版。2-01 で拡張する）。

use boot_info::{FrameBufferInfo, PixelFormat};
use spin::Once;

static FB: Once<FrameBufferInfo> = Once::new();

pub fn init(info: FrameBufferInfo) {
    FB.call_once(|| info);
}

#[derive(Clone, Copy)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    fn to_pixel(self, format: PixelFormat) -> u32 {
        let (r, g, b) = (self.r as u32, self.g as u32, self.b as u32);
        match format {
            PixelFormat::Bgr => (r << 16) | (g << 8) | b,
            PixelFormat::Rgb => (b << 16) | (g << 8) | r,
        }
    }
}

/// 矩形を塗る。画面外ははみ出した分を切り捨てる。init 前なら何もしない。
pub fn fill_rect(x: usize, y: usize, w: usize, h: usize, color: Color) {
    let Some(fb) = FB.get() else { return };
    let pixel = color.to_pixel(fb.pixel_format);
    let x_end = (x + w).min(fb.width as usize);
    let y_end = (y + h).min(fb.height as usize);
    let base = fb.base as *mut u32;
    for yy in y..y_end {
        for xx in x..x_end {
            // stride で1行の長さを計算する（width ではない）
            unsafe { base.add(yy * fb.stride as usize + xx).write_volatile(pixel) }
        }
    }
}

pub fn fill_screen(color: Color) {
    if let Some(fb) = FB.get() {
        fill_rect(0, 0, fb.width as usize, fb.height as usize, color);
    }
}
