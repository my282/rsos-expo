//! panic ハンドラ: 画面を赤くしてメッセージを表示し（シリアルにも出す）、停止する。
//! ロックやヒープに頼らず、VRAM へ直接描く。

use crate::font::Font;
use crate::framebuffer::{self, Color};
use crate::serial_println;
use core::arch::asm;
use core::fmt::{self, Write};
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, Ordering};

static PANICKING: AtomicBool = AtomicBool::new(false);

const BG: Color = Color::new(0xb0, 0x10, 0x20);
const FG: Color = Color::WHITE;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    unsafe { asm!("cli", options(nomem, nostack)) };

    // panic 処理中にまた panic したら、これ以上何もせず止まる
    if PANICKING.swap(true, Ordering::SeqCst) {
        halt_forever();
    }

    fatal_inner(format_args!("{}", info));
}

/// 致命的なエラー（CPU 例外など）を panic 画面に出して停止する
pub fn fatal(msg: fmt::Arguments) -> ! {
    unsafe { asm!("cli", options(nomem, nostack)) };
    if PANICKING.swap(true, Ordering::SeqCst) {
        halt_forever();
    }
    fatal_inner(msg);
}

fn fatal_inner(msg: fmt::Arguments) -> ! {
    // シリアルのロックを持ったまま止まった場合に備え、強制的に解除する
    unsafe { crate::serial::SERIAL.force_unlock() };
    // 実機には COM1 がないこともあるので、画面を先に描く
    show_on_screen(msg);
    serial_println!("\n!!! KERNEL PANIC !!!\n{}", msg);
    halt_forever();
}

/// 赤い画面に「KERNEL PANIC」とメッセージを描く。CPU 例外の表示（3-01）からも使う。
fn show_on_screen(msg: fmt::Arguments) {
    framebuffer::direct_fill_screen(BG);
    let mut w = DirectWriter { x: 40, y: 40, left: 40, font: Font::TITLE };
    let _ = w.write_str("KERNEL PANIC\n\n");
    w.font = Font::NORMAL;
    let _ = w.write_fmt(msg);
    let _ = w.write_str("\n\nThe system has stopped. Please restart the computer.");
}

pub fn halt_forever() -> ! {
    loop {
        unsafe { asm!("cli; hlt", options(nomem, nostack)) };
    }
}

/// VRAM に直接文字を書く Writer（画面右端で折り返す）
struct DirectWriter {
    x: isize,
    y: isize,
    left: isize,
    font: Font,
}

impl Write for DirectWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let right = framebuffer::width() as isize - self.left;
        for c in s.chars() {
            if c == '\n' || self.x + self.font.width() as isize > right {
                self.x = self.left;
                self.y += self.font.height() as isize + 4;
                if c == '\n' {
                    continue;
                }
            }
            self.font.draw_char_with(c, self.x, self.y, |x, y, a| {
                framebuffer::direct_blend_pixel(x, y, FG, BG, a)
            });
            self.x += self.font.width() as isize;
        }
        Ok(())
    }
}
