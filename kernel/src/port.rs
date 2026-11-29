//! x86 の I/O ポート命令（in / out）。

use core::arch::asm;

/// # Safety
/// 書き込み先ポートの意味を理解していること（デバイスの状態を変える）。
pub unsafe fn outb(port: u16, value: u8) {
    unsafe { asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags)) }
}

/// # Safety
/// 読み出しで状態が変わるデバイスもある。
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    unsafe { asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack, preserves_flags)) }
    value
}
