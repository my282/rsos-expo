#![no_std]
#![no_main]

extern crate alloc;

mod boot_screen;
mod console;
mod font;
mod framebuffer;
mod interrupts;
mod memory;
mod panic;
mod port;
mod serial;

use boot_info::{BootInfo, UEFI_PAGE_SIZE, memory_type};
use core::arch::asm;
use framebuffer::Color;

const KERNEL_STACK_SIZE: usize = 256 * 1024;

#[repr(C, align(16))]
struct KernelStack([u8; KERNEL_STACK_SIZE]);

static mut KERNEL_STACK: KernelStack = KernelStack([0; KERNEL_STACK_SIZE]);

/// エントリポイント。UEFI のスタック（BOOT_SERVICES_DATA）からカーネル自身のスタックに切り替えて kernel_main へ。
/// RDI（ブート情報へのポインタ）はそのまま kernel_main の第1引数になる。
#[unsafe(no_mangle)]
#[unsafe(naked)]
extern "sysv64" fn _start(_boot_info: &'static BootInfo) -> ! {
    core::arch::naked_asm!(
        "lea rsp, [rip + {stack} + {size}]",
        "xor ebp, ebp",
        "call {main}",
        "2: hlt",
        "jmp 2b",
        stack = sym KERNEL_STACK,
        size = const KERNEL_STACK_SIZE,
        main = sym kernel_main,
    );
}

extern "sysv64" fn kernel_main(boot_info: &'static BootInfo) -> ! {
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
    boot_screen::init();

    // ここまでに済んだ段階をまとめて表示する
    let (w, h) = (framebuffer::width(), framebuffer::height());
    boot_screen::step("Boot info received from UEFI loader", || ());
    if serial::is_present() {
        boot_screen::step("Serial port (COM1)", || ());
    } else {
        println!("[ -- ] Serial port (COM1): not found");
    }
    boot_screen::step("Heap memory (32 MiB)", || ());
    boot_screen::step("Framebuffer", || ());
    println!("       {}x{}, stride {}, {:?}", w, h, fb.stride, fb.pixel_format);

    boot_screen::step("Kernel stack (256 KiB)", || ());
    boot_screen::step("GDT and TSS", interrupts::init_gdt);
    boot_screen::step("IDT and CPU exception handlers", interrupts::init_idt);
    unsafe { asm!("int3") };

    if option_env!("RSOS_FAULT_TEST").is_some() {
        // 存在しないアドレスを読んで Page Fault を起こす
        let p = 0xffff_8000_dead_0000u64 as *const u64;
        let _ = unsafe { p.read_volatile() };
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
