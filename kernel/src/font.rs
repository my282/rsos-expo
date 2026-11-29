//! 文字の描画。フォントは Noto Sans Mono（SIL Open Font License 1.1）を
//! noto-sans-mono-bitmap クレートで事前にラスタライズしたもの。各ピクセルが濃さ (0〜255) を持つ。

use crate::framebuffer::Canvas;
use crate::framebuffer::Color;
pub use noto_sans_mono_bitmap::{FontWeight, RasterHeight};
use noto_sans_mono_bitmap::{get_raster, get_raster_width};

#[derive(Clone, Copy)]
pub struct Font {
    pub weight: FontWeight,
    pub size: RasterHeight,
}

impl Font {
    pub const NORMAL: Font = Font { weight: FontWeight::Regular, size: RasterHeight::Size16 };
    pub const LARGE: Font = Font { weight: FontWeight::Regular, size: RasterHeight::Size24 };
    pub const TITLE: Font = Font { weight: FontWeight::Bold, size: RasterHeight::Size32 };

    /// 1文字の幅（等幅）
    pub const fn width(self) -> usize {
        get_raster_width(self.weight, self.size)
    }
    pub const fn height(self) -> usize {
        self.size.val()
    }

    pub fn text_width(self, s: &str) -> usize {
        s.chars().count() * self.width()
    }

    /// 1文字を描く。`plot(x, y, alpha)` が濃さ 0 以外のピクセルごとに呼ばれる。
    pub fn draw_char_with(self, c: char, x: isize, y: isize, mut plot: impl FnMut(isize, isize, u8)) {
        let raster = get_raster(c, self.weight, self.size)
            .or_else(|| get_raster('?', self.weight, self.size))
            .expect("'?' must exist in the font");
        for (dy, row) in raster.rows().enumerate() {
            for (dx, &a) in row.iter().enumerate() {
                if a != 0 {
                    plot(x + dx as isize, y + dy as isize, a);
                }
            }
        }
    }

    /// 文字列を scale 倍に拡大して描く（ロゴなどの大きな文字用）。描き終えた右端の x を返す。
    pub fn draw_str_scaled(self, canvas: &mut Canvas, x: isize, y: isize, s: &str, color: Color, scale: usize) -> isize {
        let mut cx = x;
        let sc = scale as isize;
        for c in s.chars() {
            self.draw_char_with(c, 0, 0, |px, py, a| {
                for dy in 0..sc {
                    for dx in 0..sc {
                        canvas.blend_pixel(cx + px * sc + dx, y + py * sc + dy, color, a);
                    }
                }
            });
            cx += (self.width() * scale) as isize;
        }
        cx
    }

    /// キャンバスに文字列を描く（改行は扱わない）。描き終えた右端の x を返す。
    pub fn draw_str(self, canvas: &mut Canvas, x: isize, y: isize, s: &str, color: Color) -> isize {
        let mut cx = x;
        for c in s.chars() {
            self.draw_char_with(c, cx, y, |px, py, a| canvas.blend_pixel(px, py, color, a));
            cx += self.width() as isize;
        }
        cx
    }
}
