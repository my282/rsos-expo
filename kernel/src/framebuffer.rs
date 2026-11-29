//! フレームバッファへの描画。
//!
//! - `Canvas`: メモリ上の描画先（バックバッファ）。描いてから `present` で画面へまとめて転送するので、ちらつかない。
//! - ピクセル形式（Rgb / Bgr）の判定は `init` で1回だけ行い、色→ピクセル値の変換はシフト量で行う（ピクセルごとに分岐しない）。
//! - 画面（VRAM）への書き込みは必ず stride で行を進める（実機では width 1366 に対し stride 1376）。

use alloc::vec;
use alloc::vec::Vec;
use boot_info::{FrameBufferInfo, PixelFormat};
use spin::{Mutex, Once};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
    pub const BLACK: Color = Color::new(0, 0, 0);
    pub const WHITE: Color = Color::new(0xff, 0xff, 0xff);

    /// 2色を t/255 の割合で混ぜる（t=0 で self, t=255 で other）
    pub fn lerp(self, other: Color, t: u8) -> Color {
        let f = |a: u8, b: u8| ((a as u32 * (255 - t as u32) + b as u32 * t as u32) / 255) as u8;
        Color::new(f(self.r, other.r), f(self.g, other.g), f(self.b, other.b))
    }
}

/// 色をピクセル値に変換するためのシフト量（init で1回だけ決める）
#[derive(Clone, Copy)]
struct PixelLayout {
    r_shift: u32,
    g_shift: u32,
    b_shift: u32,
}

impl PixelLayout {
    fn from_format(format: PixelFormat) -> Self {
        match format {
            // メモリ上のバイト順 B,G,R,_ → リトルエンディアンの u32 では 0x00RRGGBB
            PixelFormat::Bgr => Self { r_shift: 16, g_shift: 8, b_shift: 0 },
            // メモリ上のバイト順 R,G,B,_ → 0x00BBGGRR
            PixelFormat::Rgb => Self { r_shift: 0, g_shift: 8, b_shift: 16 },
        }
    }

    #[inline]
    fn pixel(self, c: Color) -> u32 {
        ((c.r as u32) << self.r_shift) | ((c.g as u32) << self.g_shift) | ((c.b as u32) << self.b_shift)
    }

    #[inline]
    fn color(self, px: u32) -> Color {
        Color::new((px >> self.r_shift) as u8, (px >> self.g_shift) as u8, (px >> self.b_shift) as u8)
    }
}

struct Hw {
    info: FrameBufferInfo,
    layout: PixelLayout,
}

static HW: Once<Hw> = Once::new();

/// 画面と同じ大きさのバックバッファ。描画はこれに対して行う。
pub static SCREEN: Mutex<Option<Canvas>> = Mutex::new(None);

/// ブート情報を登録する（ヒープ不要。panic 表示用に最初に呼ぶ）。
pub fn init_early(mut info: FrameBufferInfo) {
    // stride * height がフレームバッファの大きさを超えないか確認し、超えるなら描く行数を減らす
    let max_rows = info.size / (info.stride as u64 * 4).max(1);
    if (info.height as u64) > max_rows {
        info.height = max_rows as u32;
    }
    info.width = info.width.min(info.stride);
    HW.call_once(|| Hw { info, layout: PixelLayout::from_format(info.pixel_format) });
}

/// バックバッファを確保する（ヒープ初期化後に呼ぶ）。
pub fn init_canvas() {
    let hw = HW.get().expect("framebuffer not initialized");
    *SCREEN.lock() = Some(Canvas::new(hw.info.width as usize, hw.info.height as usize, hw.layout));
}

pub fn width() -> usize {
    HW.get().map_or(0, |h| h.info.width as usize)
}
pub fn height() -> usize {
    HW.get().map_or(0, |h| h.info.height as usize)
}

/// バックバッファを経由せずに VRAM へ直接塗る。panic 表示など、ロックやヒープに頼れないとき用。
pub fn direct_fill_rect(x: usize, y: usize, w: usize, h: usize, color: Color) {
    let Some(hw) = HW.get() else { return };
    let px = hw.layout.pixel(color);
    let x_end = (x + w).min(hw.info.width as usize);
    let y_end = (y + h).min(hw.info.height as usize);
    let base = hw.info.base as *mut u32;
    for yy in y..y_end {
        let row = unsafe { base.add(yy * hw.info.stride as usize) };
        for xx in x..x_end {
            unsafe { row.add(xx).write_volatile(px) }
        }
    }
}

/// VRAM の1点を、指定色と既知の背景色を alpha (0〜255) で混ぜて塗る（panic 表示の文字用）。
pub fn direct_blend_pixel(x: isize, y: isize, fg: Color, bg: Color, alpha: u8) {
    let Some(hw) = HW.get() else { return };
    if x < 0 || y < 0 || x as usize >= hw.info.width as usize || y as usize >= hw.info.height as usize {
        return;
    }
    let px = hw.layout.pixel(bg.lerp(fg, alpha));
    unsafe {
        (hw.info.base as *mut u32)
            .add(y as usize * hw.info.stride as usize + x as usize)
            .write_volatile(px)
    }
}

pub fn direct_fill_screen(color: Color) {
    direct_fill_rect(0, 0, width(), height(), color);
}

pub struct Canvas {
    width: usize,
    height: usize,
    layout: PixelLayout,
    buf: Vec<u32>,
}

impl Canvas {
    fn new(width: usize, height: usize, layout: PixelLayout) -> Self {
        Self { width, height, layout, buf: vec![0; width * height] }
    }

    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }

    #[inline]
    pub fn put_pixel(&mut self, x: isize, y: isize, c: Color) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let px = self.layout.pixel(c);
            self.buf[y as usize * self.width + x as usize] = px;
        }
    }

    /// 今ある色と指定色を alpha (0〜255) で混ぜて塗る（文字のアンチエイリアス用）
    #[inline]
    pub fn blend_pixel(&mut self, x: isize, y: isize, c: Color, alpha: u8) {
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let i = y as usize * self.width + x as usize;
            let under = self.layout.color(self.buf[i]);
            self.buf[i] = self.layout.pixel(under.lerp(c, alpha));
        }
    }

    /// 矩形を塗る（はみ出した分は切り捨て、負の座標も可）
    pub fn fill_rect(&mut self, x: isize, y: isize, w: usize, h: usize, c: Color) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = ((x + w as isize).max(0) as usize).min(self.width);
        let y1 = ((y + h as isize).max(0) as usize).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let px = self.layout.pixel(c);
        for yy in y0..y1 {
            self.buf[yy * self.width + x0..yy * self.width + x1].fill(px);
        }
    }

    pub fn clear(&mut self, c: Color) {
        let px = self.layout.pixel(c);
        self.buf.fill(px);
    }

    /// 円を塗る（縁はアンチエイリアス）
    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        let x0 = (cx - r - 1.0) as isize;
        let x1 = (cx + r + 1.0) as isize;
        let y0 = (cy - r - 1.0) as isize;
        let y1 = (cy + r + 1.0) as isize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = libm::sqrtf(dx * dx + dy * dy);
                let a = (r - d + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.blend_pixel(x, y, c, (a * 255.0) as u8);
                }
            }
        }
    }

    /// 輪（ドーナツ形）を描く
    pub fn draw_ring(&mut self, cx: f32, cy: f32, r_outer: f32, r_inner: f32, c: Color) {
        let x0 = (cx - r_outer - 1.0) as isize;
        let x1 = (cx + r_outer + 1.0) as isize;
        let y0 = (cy - r_outer - 1.0) as isize;
        let y1 = (cy + r_outer + 1.0) as isize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d = libm::sqrtf(dx * dx + dy * dy);
                let a = (r_outer - d + 0.5).clamp(0.0, 1.0) * (d - r_inner + 0.5).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.blend_pixel(x, y, c, (a * 255.0) as u8);
                }
            }
        }
    }

    /// 線を引く（Bresenham）
    pub fn draw_line(&mut self, x0: isize, y0: isize, x1: isize, y1: isize, c: Color) {
        let (mut x, mut y) = (x0, y0);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        // 画面から極端に外れた線で長時間回らないよう、回数に上限
        for _ in 0..(dx - dy + 1).min(8192) {
            self.put_pixel(x, y, c);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// 太さ 2 の線
    pub fn draw_line_thick(&mut self, x0: isize, y0: isize, x1: isize, y1: isize, c: Color) {
        self.draw_line(x0, y0, x1, y1, c);
        self.draw_line(x0 + 1, y0, x1 + 1, y1, c);
        self.draw_line(x0, y0 + 1, x1, y1 + 1, c);
    }

    /// 上下方向のグラデーションで矩形を塗る
    pub fn fill_gradient_v(&mut self, x: isize, y: isize, w: usize, h: usize, top: Color, bottom: Color) {
        for i in 0..h {
            let t = if h <= 1 { 0 } else { (i * 255 / (h - 1)) as u8 };
            self.fill_rect(x, y + i as isize, w, 1, top.lerp(bottom, t));
        }
    }

    /// 1bit の画像（各行 `(w+7)/8` バイト、MSB が左）を指定色で描く。0 のビットは描かない。
    pub fn draw_bitmap1(&mut self, x: isize, y: isize, w: usize, h: usize, bits: &[u8], c: Color) {
        let stride = w.div_ceil(8);
        for row in 0..h {
            for col in 0..w {
                if bits[row * stride + col / 8] & (0x80 >> (col % 8)) != 0 {
                    self.put_pixel(x + col as isize, y + row as isize, c);
                }
            }
        }
    }

    /// 矩形領域 (x, y, w, h) の内容を上に `dy` ピクセルずらす（コンソールのスクロール用）。空いた所は `fill` で塗る。
    pub fn scroll_up(&mut self, x: usize, y: usize, w: usize, h: usize, dy: usize, fill: Color) {
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        if dy == 0 || x >= x_end || y >= y_end {
            return;
        }
        let dy = dy.min(y_end - y);
        let sw = self.width;
        for yy in y..y_end - dy {
            let src = (yy + dy) * sw + x;
            self.buf.copy_within(src..src + (x_end - x), yy * sw + x);
        }
        self.fill_rect(x as isize, (y_end - dy) as isize, x_end - x, dy, fill);
    }

    /// バックバッファの矩形範囲を画面（VRAM）へ転送する。
    /// VRAM はキャッシュされない設定のこともあり書き込みが遅いので、変わった所だけ転送すること。
    pub fn present_rect(&self, x: usize, y: usize, w: usize, h: usize) {
        let Some(hw) = HW.get() else { return };
        let stride = hw.info.stride as usize;
        let base = hw.info.base as *mut u32;
        let x_end = (x + w).min(self.width);
        let y_end = (y + h).min(self.height);
        if x >= x_end {
            return;
        }
        for yy in y..y_end {
            let src = &self.buf[yy * self.width + x..yy * self.width + x_end];
            unsafe {
                core::ptr::copy_nonoverlapping(src.as_ptr(), base.add(yy * stride + x), x_end - x);
            }
        }
    }

    /// バックバッファの指定範囲の行を画面（VRAM）へ転送する。
    pub fn present_rows(&self, y: usize, h: usize) {
        self.present_rect(0, y, self.width, h);
    }

    /// バックバッファ全体を画面へ転送する。
    pub fn present(&self) {
        self.present_rows(0, self.height);
    }
}
