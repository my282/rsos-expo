#![no_std]
#![no_main]

mod port;
mod serial;

use boot_info::{BootInfo, PixelFormat, UEFI_PAGE_SIZE, memory_type};
use core::arch::asm;
use core::panic::PanicInfo;

#[unsafe(no_mangle)]
extern "sysv64" fn _start(boot_info: &'static BootInfo) -> ! {
    // ローダのスタック上にある構造体なので、まず自分の領域にコピーしておく
    let info = *boot_info;
    let fb = info.framebuffer;

    serial::init();
    serial_println!("rsos-expo kernel started");
    serial_println!("{:?}", fb);
    print_memory_map(&info);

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

fn print_memory_map(info: &BootInfo) {
    let mm = info.memory_map;
    serial_println!("memory map: {} bytes, descriptor size {}", mm.map_size, mm.descriptor_size);
    let mut free_pages = 0;
    for d in unsafe { mm.iter() } {
        if d.ty == memory_type::CONVENTIONAL
            || d.ty == memory_type::BOOT_SERVICES_CODE
            || d.ty == memory_type::BOOT_SERVICES_DATA
        {
            free_pages += d.page_count;
        }
        serial_println!(
            "  type {:2}  {:#012x}-{:#012x}  {} pages",
            d.ty,
            d.physical_start,
            d.physical_start + d.page_count * UEFI_PAGE_SIZE,
            d.page_count
        );
    }
    serial_println!("usable after boot: {} MiB", free_pages * UEFI_PAGE_SIZE / 1024 / 1024);
}

fn hlt() {
    unsafe { asm!("hlt") }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}
