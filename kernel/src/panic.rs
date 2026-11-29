//! panic ハンドラ: 画面を赤くしてシリアルにメッセージを出し、停止する。
//! フォントができたら（2-02）画面にもメッセージを出す。

use crate::framebuffer::{self, Color};
use crate::serial_println;
use core::arch::asm;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, Ordering};

static PANICKING: AtomicBool = AtomicBool::new(false);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    unsafe { asm!("cli", options(nomem, nostack)) };

    // panic 処理中にまた panic したら、これ以上何もせず止まる
    if PANICKING.swap(true, Ordering::SeqCst) {
        halt_forever();
    }

    // シリアルのロックを持ったまま panic した場合に備え、強制的に解除する
    unsafe { crate::serial::SERIAL.force_unlock() };
    serial_println!("\n!!! KERNEL PANIC !!!\n{}", info);

    framebuffer::direct_fill_screen(Color::new(0xb0, 0x10, 0x20));

    halt_forever();
}

pub fn halt_forever() -> ! {
    loop {
        unsafe { asm!("cli; hlt", options(nomem, nostack)) };
    }
}
