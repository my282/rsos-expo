//! 団体ロゴ（ビルド時に ../images/rist.png があれば埋め込まれる。なければ None）。

use crate::framebuffer::{Canvas, Color};

pub struct Logo {
    pub width: u32,
    pub height: u32,
    /// 各ピクセルの濃さ (0〜255)
    pub alpha: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/logo_data.rs"));

impl Logo {
    pub fn draw(&self, s: &mut Canvas, x: isize, y: isize, color: Color) {
        for row in 0..self.height as usize {
            for col in 0..self.width as usize {
                let a = self.alpha[row * self.width as usize + col];
                if a > 8 {
                    s.blend_pixel(x + col as isize, y + row as isize, color, a);
                }
            }
        }
    }
}
