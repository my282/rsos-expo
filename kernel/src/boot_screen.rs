//! 起動画面: 上にロゴ、下に起動ログ（コンソール）。
//! 起動ログは `step` で「[    ] 処理名」を出してから処理し、終わったら「[ OK ]」に書き換える。
//! 実機で止まったとき、どこで止まったかが画面で分かるようにするため。

use crate::console::{self, Console};
use crate::font::Font;
use crate::framebuffer::{self, Color};
use crate::print;

pub const BG_TOP: Color = Color::new(0x0c, 0x10, 0x22);
pub const BG: Color = Color::new(0x10, 0x18, 0x30);
pub const TEXT: Color = Color::new(0xe0, 0xe6, 0xf0);
pub const DIM: Color = Color::new(0x80, 0x8c, 0xa8);
pub const ACCENT: Color = Color::new(0xf7, 0x7f, 0x2a);
pub const OK: Color = Color::new(0x5c, 0xd6, 0x7a);

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// ロゴの領域の高さ
const LOGO_H: usize = 220;

/// ロゴを描き、その下をコンソールにする。
pub fn init() {
    let (w, h) = (framebuffer::width(), framebuffer::height());
    {
        let mut guard = framebuffer::SCREEN.lock();
        let s = guard.as_mut().unwrap();
        s.clear(BG);
        s.fill_gradient_v(0, 0, w, LOGO_H, BG_TOP, BG);
        draw_logo(s, 60, 40);
        // 団体ロゴ（あれば）を右上に
        if let Some(l) = crate::logo::LOGO_LARGE {
            let x = w as isize - 60 - l.width as isize;
            l.draw(s, x, 52, Color::new(0xe8, 0xec, 0xf4));
        }
        // 区切り線
        s.fill_rect(60, LOGO_H as isize - 12, w.saturating_sub(120), 2, Color::new(0x30, 0x3c, 0x60));
        s.present();
    }
    console::init(Console::new(60, LOGO_H, w.saturating_sub(120), h.saturating_sub(LOGO_H + 20), Font::NORMAL, TEXT, BG));
}

/// エンブレム（歯車風の輪）と「rsos」の文字
pub fn draw_logo(s: &mut crate::framebuffer::Canvas, x: isize, y: isize) {
    let r = 64.0;
    let cx = x as f32 + r;
    let cy = y as f32 + r;
    // 歯車の歯
    for i in 0..12 {
        let t = i as f32 * core::f32::consts::PI * 2.0 / 12.0;
        s.fill_circle(cx + libm::cosf(t) * (r - 4.0), cy + libm::sinf(t) * (r - 4.0), 10.0, ACCENT);
    }
    s.fill_circle(cx, cy, r - 6.0, ACCENT);
    s.fill_circle(cx, cy, r - 18.0, BG_TOP);
    s.draw_ring(cx, cy, r - 24.0, r - 28.0, ACCENT);
    // 中央に「R」
    let f = Font::TITLE;
    let scale = 2;
    let tw = (f.width() * scale) as f32;
    let th = (f.height() * scale) as f32;
    f.draw_str_scaled(s, (cx - tw / 2.0) as isize, (cy - th / 2.0) as isize, "R", Color::WHITE, scale);

    // 右側に名前と説明
    let tx = x + (r * 2.0) as isize + 40;
    let end = f.draw_str_scaled(s, tx, y - 4, "rsos", Color::WHITE, 3);
    Font::LARGE.draw_str(s, end + 16, y + 52, VERSION, DIM);
    Font::LARGE.draw_str(s, tx, y + 104, "A hobby operating system written in Rust", TEXT);
    Font::NORMAL.draw_str(s, tx, y + 136, "x86_64 / UEFI  -  made for the school festival 2026", DIM);
}

/// 起動ログの1段階。処理中は「[    ]」、終わったら「[ OK ]」と表示する。
pub fn step<T>(name: &str, f: impl FnOnce() -> T) -> T {
    console::set_color(DIM);
    print!("[    ] ");
    console::set_color(TEXT);
    print!("{}", name);
    let r = f();
    print!("\r");
    console::set_color(OK);
    print!("[ OK ]");
    console::set_color(TEXT);
    print!("\n");
    r
}
