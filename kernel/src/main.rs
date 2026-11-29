#![no_std]
#![no_main]

use boot_info::{BootInfo, PixelFormat};
use core::arch::asm;
use core::panic::PanicInfo;

#[unsafe(no_mangle)]
extern "sysv64" fn _start(boot_info: &'static BootInfo) -> ! {
    // ローダのスタック上にある構造体なので、まず自分の領域にコピーしておく
    let info = *boot_info;
    let fb = info.framebuffer;

    // 画面全体を紺色で塗る（stride で1行の長さを計算する。width ではない）
    let (r, g, b) = (0x1e, 0x2a, 0x4a);
    let pixel: u32 = match fb.pixel_format {
        PixelFormat::Bgr => (r << 16) | (g << 8) | b,
        PixelFormat::Rgb => (b << 16) | (g << 8) | r,
    };
    let base = fb.base as *mut u32;
    for y in 0..fb.height as usize {
        for x in 0..fb.width as usize {
            unsafe {
                base.add(y * fb.stride as usize + x).write_volatile(pixel);
            }
        }
    }

    loop {
        hlt()
    }
}

fn hlt() {
    unsafe { asm!("hlt") }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}
