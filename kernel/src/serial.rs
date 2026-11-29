//! COM1 (UART 16550 互換) へのシリアル出力。
//! QEMU では `-serial stdio` / `-serial file:..` に出る。実機に COM1 がなくても書き込むだけなので害はない。

use crate::port::{inb, outb};
use core::fmt;
use spin::Mutex;

const COM1: u16 = 0x3f8;

pub struct SerialPort {
    base: u16,
    /// 初期化時のループバック試験に通ったか。通らなければ（ポートがない）書き込みを捨てる
    present: bool,
}

impl SerialPort {
    const fn new(base: u16) -> Self {
        Self { base, present: false }
    }

    /// 115200 baud, 8N1, FIFO 有効で初期化する。
    fn init(&mut self) {
        let b = self.base;
        unsafe {
            outb(b + 1, 0x00); // 割り込み無効
            outb(b + 3, 0x80); // DLAB=1（分周比を設定するモード）
            outb(b, 0x01); // 分周比 下位 (115200 / 1)
            outb(b + 1, 0x00); // 分周比 上位
            outb(b + 3, 0x03); // DLAB=0, 8bit, パリティなし, ストップビット1
            outb(b + 2, 0xc7); // FIFO 有効・クリア, しきい値 14 バイト
            outb(b + 4, 0x1e); // ループバックモードで試験
            outb(b, 0xae);
            // 実機の UART はループバックでもボーレートで送受信するので、受信 (LSR bit0) を待ってから読む
            let mut received = false;
            for _ in 0..100_000 {
                if inb(b + 5) & 0x01 != 0 {
                    received = true;
                    break;
                }
            }
            self.present = received && inb(b) == 0xae;
            outb(b + 4, 0x0f); // 通常モード (DTR, RTS, OUT1, OUT2)
        }
    }

    fn write_byte(&mut self, byte: u8) {
        if !self.present {
            return;
        }
        // 送信バッファが空くまで待つ（ポートが壊れていても固まらないよう回数に上限）
        // 一度でも待ちきれなかったら、以降は出力を諦める（起動が止まったように見えるのを防ぐ）
        let mut ready = false;
        for _ in 0..100_000 {
            if unsafe { inb(self.base + 5) } & 0x20 != 0 {
                ready = true;
                break;
            }
        }
        if !ready {
            self.present = false;
            return;
        }
        unsafe { outb(self.base, byte) }
    }
}

impl fmt::Write for SerialPort {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                self.write_byte(b'\r');
            }
            self.write_byte(b);
        }
        Ok(())
    }
}

pub static SERIAL: Mutex<SerialPort> = Mutex::new(SerialPort::new(COM1));

pub fn init() {
    SERIAL.lock().init();
}

/// COM1 が見つかって出力できているか
pub fn is_present() -> bool {
    SERIAL.lock().present
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    use fmt::Write;
    // 割り込みハンドラがロック中に割り込んで同じロックを取るとデッドロックするので、割り込みを止める
    crate::interrupts::without_interrupts(|| {
        let _ = SERIAL.lock().write_fmt(args);
    });
}

#[macro_export]
macro_rules! serial_print {
    ($($arg:tt)*) => ($crate::serial::_print(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! serial_println {
    () => ($crate::serial_print!("\n"));
    ($($arg:tt)*) => ($crate::serial_print!("{}\n", format_args!($($arg)*)));
}
