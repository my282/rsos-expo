//! 画面の一部（矩形領域）に文字を流すテキストコンソール。`println!` で使う。
//! 出力はシリアルにも同じものを流す。

use crate::font::Font;
use crate::framebuffer::{self, Color};
use core::fmt;
use spin::Mutex;

pub struct Console {
    x: usize,
    y: usize,
    cols: usize,
    rows: usize,
    col: usize,
    row: usize,
    font: Font,
    pub fg: Color,
    bg: Color,
}

impl Console {
    /// (x, y) から幅 w・高さ h の領域をコンソールにする。領域は bg で塗る。
    pub fn new(x: usize, y: usize, w: usize, h: usize, font: Font, fg: Color, bg: Color) -> Self {
        let c = Self {
            x,
            y,
            cols: (w / font.width()).max(1),
            rows: (h / font.height()).max(1),
            col: 0,
            row: 0,
            font,
            fg,
            bg,
        };
        c.clear();
        c
    }

    fn pixel_height(&self) -> usize {
        self.rows * self.font.height()
    }

    pub fn clear(&self) {
        let mut guard = framebuffer::SCREEN.lock();
        let Some(s) = guard.as_mut() else { return };
        let w = self.cols * self.font.width();
        s.fill_rect(self.x as isize, self.y as isize, w, self.pixel_height(), self.bg);
        s.present_rect(self.x, self.y, w, self.pixel_height());
    }

    fn newline(&mut self) {
        self.col = 0;
        if self.row + 1 < self.rows {
            self.row += 1;
            return;
        }
        // 最終行なら領域全体を1行分スクロールする
        let mut guard = framebuffer::SCREEN.lock();
        let Some(s) = guard.as_mut() else { return };
        let lh = self.font.height();
        let w = self.cols * self.font.width();
        s.scroll_up(self.x, self.y, w, self.pixel_height(), lh, self.bg);
        s.present_rect(self.x, self.y, w, self.pixel_height());
    }

    fn write_char(&mut self, c: char) {
        match c {
            '\n' => self.newline(),
            '\r' => self.col = 0,
            c => {
                if self.col >= self.cols {
                    self.newline();
                }
                let fw = self.font.width();
                let fh = self.font.height();
                let px = (self.x + self.col * fw) as isize;
                let py = (self.y + self.row * fh) as isize;
                let mut guard = framebuffer::SCREEN.lock();
                if let Some(s) = guard.as_mut() {
                    s.fill_rect(px, py, fw, fh, self.bg);
                    let fg = self.fg;
                    self.font.draw_char_with(c, px, py, |x, y, a| s.blend_pixel(x, y, fg, a));
                    s.present_rect(px as usize, py as usize, fw, fh);
                }
                self.col += 1;
            }
        }
    }
}

impl fmt::Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            self.write_char(c);
        }
        Ok(())
    }
}

pub static CONSOLE: Mutex<Option<Console>> = Mutex::new(None);

pub fn init(console: Console) {
    *CONSOLE.lock() = Some(console);
}

/// 文字色を変える（起動ログの [ OK ] などに使う）
pub fn set_color(c: Color) {
    crate::interrupts::without_interrupts(|| {
        if let Some(con) = CONSOLE.lock().as_mut() {
            con.fg = c;
        }
    });
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    use fmt::Write;
    crate::serial::_print(args);
    // 割り込みハンドラとのデッドロックを防ぐため、割り込みを止めてからロックする（順序: CONSOLE → SCREEN）
    crate::interrupts::without_interrupts(|| {
        if let Some(con) = CONSOLE.lock().as_mut() {
            let _ = con.write_fmt(args);
        }
    });
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::console::_print(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}
