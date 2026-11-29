#![no_std]
#![no_main]

mod framebuffer;
mod panic;
mod port;
mod serial;

use boot_info::{BootInfo, UEFI_PAGE_SIZE, memory_type};
use core::arch::asm;
use framebuffer::Color;

#[unsafe(no_mangle)]
extern "sysv64" fn _start(boot_info: &'static BootInfo) -> ! {
    // ローダのスタック上にある構造体なので、まず自分の領域にコピーしておく
    let info = *boot_info;
    let fb = info.framebuffer;

    serial::init();
    serial_println!("rsos-expo kernel started");
    serial_println!("{:?}", fb);
    print_memory_map(&info);

    framebuffer::init(fb);
    framebuffer::fill_screen(Color::new(0x1e, 0x2a, 0x4a));

    if option_env!("RSOS_PANIC_TEST").is_some() {
        panic!("panic test (RSOS_PANIC_TEST)");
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
