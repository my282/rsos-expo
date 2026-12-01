//! カーネルへ渡すブート情報（`boot_info::BootInfo`）を組み立てる。
//! (rsos-expo で Claude が追加。docs/loader-changes.md 参照)

use boot_info::{FrameBufferInfo, MemoryMapInfo, PixelFormat};
use uefi::mem::memory_map::{MemoryMap, MemoryMapOwned};
use uefi::proto::console::gop::{self, GraphicsOutput};

/// GOP の現在のモードからフレームバッファ情報を作る。
/// カーネルが扱えないピクセル形式（Bitmask / BltOnly）なら panic する（ExitBootServices 前に呼ぶこと）。
pub fn framebuffer_info(go: &mut GraphicsOutput) -> FrameBufferInfo {
    let mode = go.current_mode_info();
    let pixel_format = match mode.pixel_format() {
        gop::PixelFormat::Rgb => PixelFormat::Rgb,
        gop::PixelFormat::Bgr => PixelFormat::Bgr,
        other => panic!("unsupported pixel format for kernel: {:?}", other),
    };
    let (width, height) = mode.resolution();
    let stride = mode.stride();
    let mut fb = go.frame_buffer();
    FrameBufferInfo {
        base: fb.as_mut_ptr() as u64,
        size: fb.size() as u64,
        width: width as u32,
        height: height as u32,
        stride: stride as u32,
        pixel_format,
    }
}

/// UEFI ランタイムサービスの ResetSystem のアドレス（カーネルからの再起動用）。
/// ランタイムサービスは ExitBootServices 後も使える（仮想アドレスへの切り替えはしないので物理アドレスのまま）。
pub fn reset_system_addr() -> u64 {
    match uefi::table::system_table_raw() {
        Some(st) => unsafe {
            let rt = (*st.as_ptr()).runtime_services;
            if rt.is_null() { 0 } else { (*rt).reset_system as u64 }
        },
        None => 0,
    }
}

/// exit_boot_services が返したメモリマップをカーネル向けに変換する。
/// `mmap` のバッファはカーネルから参照されるので、呼び出し側で解放（drop）しないこと。
pub fn memory_map_info(mmap: &MemoryMapOwned) -> MemoryMapInfo {
    let meta = mmap.meta();
    MemoryMapInfo {
        buffer: mmap.buffer().as_ptr() as u64,
        map_size: meta.map_size as u64,
        descriptor_size: meta.desc_size as u64,
    }
}
