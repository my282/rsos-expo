#![no_std]
#![no_main]

extern crate alloc;

mod boot_screen;
mod console;
mod demo;
mod diag;
mod font;
mod framebuffer;
mod interrupts;
mod keyboard;
mod logo;
mod memory;
mod panic;
mod port;
mod reboot;
mod serial;
mod timer;

use boot_info::{BootInfo, UEFI_PAGE_SIZE, memory_type};
use core::arch::asm;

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
    reboot::init(info.uefi_reset_system);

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
    let t = boot_screen::step("Local APIC timer (1000 Hz)", timer::init);
    println!(
        "       {} mode, {} MHz bus, calibrated by {:?}",
        if t.x2apic { "x2APIC" } else { "xAPIC" },
        t.apic_hz * 16 / 1_000_000,
        t.calibration
    );
    diag::print(fb.base, t.tpr_initial, t.apic_base);
    boot_screen::step("Enable interrupts", interrupts::enable);
    boot_screen::step("Check timer interrupts are arriving", timer::check_ticking);
    boot_screen::step("Wait 1 second using the timer", || timer::sleep_ms(1000));
    println!("       uptime {} ms", timer::ms());
    measure_present();
    let unknown = interrupts::UNKNOWN_IRQS.load(core::sync::atomic::Ordering::Relaxed);
    if unknown > 0 {
        println!("       note: {} unexpected interrupts so far", unknown);
    }

    if option_env!("RSOS_FAULT_TEST").is_some() {
        // 存在しないアドレスを読んで Page Fault を起こす
        let p = 0xffff_8000_dead_0000u64 as *const u64;
        let _ = unsafe { p.read_volatile() };
    }
    if option_env!("RSOS_PANIC_TEST").is_some() {
        panic!("panic test (RSOS_PANIC_TEST)");
    }

    println!();
    if reboot::interval_secs() > 0 {
        println!("Auto reboot: every {} seconds (press R to reboot now)", reboot::interval_secs());
    }
    println!("Boot complete. Starting demo in 3 seconds...");
    timer::sleep_ms(3000);
    demo::run();
}

/// 全画面の転送にかかる時間を測って表示する（実機の VRAM が遅いかどうかを 12/1 に確かめるため）
fn measure_present() {
    let start = timer::ms();
    let n = 10;
    for _ in 0..n {
        // 割り込みハンドラは SCREEN に触らないので、割り込みを止めずに測る（止めるとタイマを取りこぼす）
        if let Some(s) = framebuffer::SCREEN.lock().as_ref() {
            s.present();
        }
    }
    let per = (timer::ms() - start) as f32 / n as f32;
    println!("       full-screen present: {:.1} ms", per);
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

