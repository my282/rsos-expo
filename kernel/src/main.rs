#![no_std]
#![no_main]

extern crate alloc;

mod framebuffer;
mod memory;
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

    // panic 時に画面を赤くできるよう、フレームバッファを真っ先に登録する
    framebuffer::init_early(fb);

    serial::init();
    serial_println!("rsos-expo kernel started");
    serial_println!("{:?}", fb);
    print_memory_map(&info);

    let heap = memory::init_heap(&info.memory_map);
    serial_println!("heap: {:#x} ({} MiB)", heap, memory::HEAP_SIZE / 1024 / 1024);

    framebuffer::init_canvas();
    {
        let mut guard = framebuffer::SCREEN.lock();
        let s = guard.as_mut().unwrap();
        let (w, h) = (s.width(), s.height());
        s.fill_gradient_v(0, 0, w, h, Color::new(0x10, 0x18, 0x30), Color::new(0x30, 0x48, 0x80));
        s.fill_rect(40, 40, 200, 120, Color::new(0xf0, 0xed, 0x59));
        s.fill_rect(w as isize - 240, h as isize - 160, 300, 300, Color::new(0x59, 0xed, 0xf0));
        s.present();
    }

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
