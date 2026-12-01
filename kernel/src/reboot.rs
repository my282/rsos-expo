//! 再起動。
//!
//! 最初に IDT を空にしてから、いくつかの方法を順に試す。IDT が空なので、どの方法の途中で例外が起きても
//! 赤い画面で止まらず、トリプルフォルトで CPU がリセットされる（それも最後の手段として使う）。
//!   1. キーボードコントローラ（0x64 に 0xFE）
//!   2. リセット制御レジスタ（0xCF9、Intel 系チップセット）
//!   3. UEFI ランタイムサービスの ResetSystem
//!   4. トリプルフォルト
//! テスト用に `RSOS_REBOOT_ONLY=kbd|cf9|efi|triple` でビルドすると、その方法だけを使う。

use crate::port::{inb, outb};
use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};

static UEFI_RESET_SYSTEM: AtomicU64 = AtomicU64::new(0);

pub fn init(uefi_reset_system: u64) {
    UEFI_RESET_SYSTEM.store(uefi_reset_system, Ordering::Relaxed);
}

/// 少し待つ（割り込みを止めているのでタイマは使えない。おおよそでよい）
fn short_wait() {
    for _ in 0..50_000_000u64 {
        core::hint::spin_loop();
    }
}

pub fn reboot() -> ! {
    unsafe { asm!("cli", options(nomem, nostack)) };
    crate::serial_println!("rebooting...");

    // 空の IDT を読み込む（以降の例外はすべてトリプルフォルト = リセットになる）
    #[repr(C, packed)]
    struct Ptr {
        limit: u16,
        base: u64,
    }
    let empty = Ptr { limit: 0, base: 0 };
    unsafe { asm!("lidt [{}]", in(reg) &empty, options(readonly, nostack)) };

    let only = option_env!("RSOS_REBOOT_ONLY");
    let want = |m: &str| only.is_none_or(|o| o == m);

    if want("kbd") {
        unsafe {
            if inb(0x64) != 0xff {
                // 入力バッファが空くのを待ってからリセットを指示
                for _ in 0..100_000 {
                    if inb(0x64) & 0x02 == 0 {
                        break;
                    }
                }
                outb(0x64, 0xfe);
                short_wait();
            }
        }
    }
    if want("cf9") {
        unsafe {
            let v = inb(0xcf9) & !0x0e;
            outb(0xcf9, v | 0x02); // リセット要求の準備（hard reset）
            outb(0xcf9, v | 0x06); // リセット実行
        }
        short_wait();
    }
    if want("efi") {
        let f = UEFI_RESET_SYSTEM.load(Ordering::Relaxed);
        if f != 0 {
            let reset: extern "efiapi" fn(u32, usize, usize, *const u8) -> ! = unsafe { core::mem::transmute(f) };
            reset(0 /* EfiResetCold */, 0, 0, core::ptr::null());
        }
    }
    // トリプルフォルト
    unsafe { asm!("int3", options(nomem, nostack)) };
    loop {
        unsafe { asm!("hlt", options(nomem, nostack)) };
    }
}

/// 自動再起動の間隔（秒）。ビルド時の環境変数 RSOS_REBOOT_SECONDS で変えられる（0 なら自動再起動しない）。既定 3 分。
pub const fn interval_secs() -> u64 {
    match option_env!("RSOS_REBOOT_SECONDS") {
        Some(s) => parse(s.as_bytes()),
        None => 180,
    }
}

const fn parse(b: &[u8]) -> u64 {
    let mut v = 0;
    let mut i = 0;
    while i < b.len() {
        v = v * 10 + (b[i] - b'0') as u64;
        i += 1;
    }
    v
}
