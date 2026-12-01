#![no_main]
#![no_std]

// When using 'no_std', 'alloc' won't be linked by cargo.
extern crate alloc;

mod handoff;

use alloc::string::String;
use alloc::string::ToString;
use core::fmt::Write;
use log::info;
use uefi::CString16;
use uefi::Identify;
use uefi::allocator::Allocator;
use uefi::boot::PAGE_SIZE;
use uefi::boot::exit_boot_services;
use uefi::boot::{MemoryType, SearchType};
use uefi::fs::FileSystem;
use uefi::mem::memory_map::MemoryMap;
use uefi::prelude::*;
use uefi::proto::console::gop;
use uefi::proto::console::gop::GraphicsOutput;
use uefi::proto::console::gop::PixelFormat;
use uefi::proto::device_path::DevicePath;
use xmas_elf::ElfFile;
use xmas_elf::header::Type;
use xmas_elf::program;

static KERNEL_BASE: u64 = 0x100000;

#[entry]
fn main() -> Status {
    // init logging
    uefi::helpers::init().unwrap();

    // FileSystem
    // open a file system of the disk in which this 'loader' is
    let esp_sys =
        boot::get_image_file_system(boot::image_handle()).expect("Failed to get file system");
    let mut fs = FileSystem::new(esp_sys);
    let path = CString16::try_from("\\mmap.txt").expect("Failed try_from for CString16");

    let mut mmap_contents = String::new();

    // MemoryMap
    let memmap = boot::memory_map(MemoryType::LOADER_DATA).expect("Failed to get memorymap");
    for m in memmap.entries() {
        let mut s = String::new();
        info!("{:?}", m);
        writeln!(&mut s, "{:?}", m).expect("writeln!() failed");
        mmap_contents.push_str(s.as_ref());
    }

    match fs.write(path.as_ref(), mmap_contents) {
        Ok(_) => info!("Wrote into file"),
        // (rsos-expo で変更: 書き込めなくても起動を続ける)
        Err(e) => log::warn!("Failed to write file: {e}"),
    }

    // GOP
    let gop_handle = boot::locate_handle_buffer(SearchType::ByProtocol(&gop::GraphicsOutput::GUID))
        .expect("Failed to obtain gop handle");
    let mut selected_h: Option<Handle> = None;
    // h is a handle
    for h in gop_handle.iter() {
        // parametars to open protocol
        let params = boot::OpenProtocolParams {
            handle: *h,
            agent: boot::image_handle(),
            controller: None,
        };

        match boot::test_protocol::<DevicePath>(params) {
            Ok(true) => selected_h = Some(*h),
            Ok(false) => (),
            Err(e) => info!("'test_protocol' failed {}", e),
        }
    }
    let selected_h = selected_h.expect("No GOP found");
    let mut go = boot::open_protocol_exclusive::<GraphicsOutput>(selected_h)
        .expect("Failed to open protocol");

    let path = CString16::try_from("\\gop_info.txt").expect("Failed try_from for CString16");

    let mut gop_contents = String::new();
    writeln!(
        gop_contents,
        "framebuffer pointer: {:?}
framebuffer size: {:?}
resolution: {:?}
pixel format: {:?}
pixel bitmask: {:?}
stride: {:?}",
        go.frame_buffer().as_mut_ptr(),
        go.frame_buffer().size(),
        go.current_mode_info().resolution(),
        go.current_mode_info().pixel_format(),
        go.current_mode_info().pixel_bitmask(),
        go.current_mode_info().stride()
    )
    .expect("writeln!() failed");

    match fs.write(path.as_ref(), gop_contents) {
        Ok(_) => info!("Wrote into file"),
        // (rsos-expo で変更: 書き込めなくても起動を続ける)
        Err(e) => log::warn!("Failed to write file: {e}"),
    }

    info!("framebuffer pointer: {:?}", go.frame_buffer().as_mut_ptr());
    info!("framebuffer size: {:?}", go.frame_buffer().size());
    info!("resolution: {:?}", go.current_mode_info().resolution());
    let format = go.current_mode_info().pixel_format();
    info!("pixel format: {:?}", format);
    info!(
        "pixel bitmask: {:?}",
        go.current_mode_info().pixel_bitmask()
    );
    let stride = go.current_mode_info().stride();
    info!("stride: {:?}", stride);

    // カーネルに渡すフレームバッファ情報と再起動用の関数 (rsos-expo で追加)
    let fb_info = handoff::framebuffer_info(&mut go);
    let reset_system = handoff::reset_system_addr();

    let fb_size = go.frame_buffer().size();

    let mut fb = go.frame_buffer();
    for i in 0..fb_size {
        unsafe {
            fb.write_byte(i, 0xff);
        }
    }

    let bgr = Bgr {
        blue: 0xf0,
        green: 0xed,
        red: 0x59,
    };

    for x in 0..100 {
        for y in 0..100 {
            unsafe {
                write_fb(&mut fb, x, y, bgr, stride, format);
            }
        }
    }

    // kernel loading
    let kernel_path = CString16::try_from("\\kernel.elf").expect("Failed try_from for CString16");
    let kernel_data = fs
        .read(kernel_path.as_ref())
        .expect("Failed to read kenrel");

    // TODO: 1. read all PT_LOAD in ELF header and decide range of address
    //          to allocate memory and copy kernel.elf
    let elf = match ElfFile::new(&kernel_data) {
        Ok(value) => value,
        Err(e) => {
            log::error!("Failed to parse kernel ELF {e}");
            return Status::LOAD_ERROR;
        }
    };

    let mut first_addr: Option<u64> = None;
    let mut ending_addr = 0;

    for ph in elf.program_iter() {
        if let Ok(program::Type::Load) = ph.get_type() {
            info!("{:?}", ph);
            first_addr.get_or_insert(ph.virtual_addr());
            ending_addr = ph.virtual_addr() + ph.mem_size();
        }
    }

    // TODO: 2. allocate pages with the range decided above
    let page_count =
        ((ending_addr - first_addr.unwrap()) + (PAGE_SIZE - 1) as u64) / PAGE_SIZE as u64;
    boot::allocate_pages(
        boot::AllocateType::Address(first_addr.unwrap()),
        // (rsos-expo で変更: LOADER_DATA → LOADER_CODE。データ領域に NX を付けるファームウェア対策)
        MemoryType::LOADER_CODE,
        page_count as usize,
    )
    .expect("Failed to allocate pages");

    // TODO: 3. copy 'file_size' bytes from 'offset' into 'virtual_addr' and add 0 padding to the rest of a segment
    for ph in elf.program_iter() {
        if let Ok(program::Type::Load) = ph.get_type() {
            unsafe {
                core::ptr::copy_nonoverlapping(
                    kernel_data.as_ptr().add(ph.offset() as usize),
                    ph.virtual_addr() as *mut u8,
                    ph.file_size() as usize,
                );

                core::ptr::write_bytes(
                    (ph.virtual_addr() + ph.file_size()) as *mut u8,
                    0,
                    (ph.mem_size() - ph.file_size()) as usize,
                );
            }
        }
    }

    // extract entry point
    let entry_addr = elf.header.pt2.entry_point();

    unsafe {
        // TODO: 4. exit from boot service
        let fb_addr = fb.as_mut_ptr();
        let mmap = exit_boot_services(None);

        // カーネルに渡すブート情報 (rsos-expo で追加)
        // main は戻らないので、boot_info と mmap はカーネル実行中も生きている
        let boot_info = boot_info::BootInfo {
            framebuffer: fb_info,
            memory_map: handoff::memory_map_info(&mmap),
            uefi_reset_system: reset_system,
        };

        // TODO: 5. call (jump to) entrypoint
        // (rsos-expo で変更: 引数にブート情報を渡す)
        let entry_point: extern "sysv64" fn(&boot_info::BootInfo) -> ! =
            core::mem::transmute(entry_addr as *const ());
        entry_point(&boot_info);
    }

    // info!("Get into loop...");
    //
    // loop {}
}

#[derive(Copy, Clone)]
struct Bgr {
    blue: u8,
    green: u8,
    red: u8,
}

impl Bgr {
    fn to_bytes(self) -> [u8; 4] {
        [self.blue, self.green, self.red, 0x00]
    }

    fn to_rgb_bytes(self) -> [u8; 4] {
        [self.red, self.green, self.blue, 0x00]
    }
}

// [ INFO]:  src/main.rs@078: framebuffer pointer: 0x80000000
// [ INFO]:  src/main.rs@079: framebuffer size: 4096000 (= 1280 * 800 * 4)
// [ INFO]:  src/main.rs@080: resolution: (1280, 800)
// [ INFO]:  src/main.rs@081: pixel format: Bgr
// [ INFO]:  src/main.rs@082: pixel bitmask: None
// [ INFO]:  src/main.rs@086: stride: 1280

unsafe fn write_fb(
    fb: &mut gop::FrameBuffer,
    x: usize,
    y: usize,
    bgr: Bgr,
    stride: usize,
    format: PixelFormat,
) {
    let offset = 4 * (stride * y + x);
    unsafe {
        match write_rgb(fb, offset, bgr, format) {
            Ok(()) => (),
            Err(error) => info!("Write_rgb failed: {error}"),
        };
    }
}

unsafe fn write_rgb(
    fb: &mut gop::FrameBuffer,
    offset: usize,
    bgr: Bgr,
    format: PixelFormat,
) -> Result<(), String> {
    match format {
        PixelFormat::Rgb => unsafe {
            fb.write_value(offset, bgr.to_rgb_bytes());
        },
        PixelFormat::Bgr => unsafe {
            fb.write_value(offset, bgr.to_bytes());
        },
        PixelFormat::Bitmask => return Err("Bitmask".to_string()),
        PixelFormat::BltOnly => return Err("BitOnly".to_string()),
    }

    // check format
    Ok(())
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;
