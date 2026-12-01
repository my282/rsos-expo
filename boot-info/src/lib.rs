//! ローダからカーネルへ渡すブート情報。
//!
//! loader (x86_64-unknown-uefi) と kernel (x86_64-unknown-none) の両方から path 依存で使う。
//! 両者は別々にコンパイルされるので、構造体はすべて `#[repr(C)]` にしてレイアウトを固定する。
//! カーネルのエントリは `extern "sysv64" fn(&'static BootInfo) -> !`（第1引数 = RDI）。
#![no_std]

/// ブート情報の本体。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BootInfo {
    pub framebuffer: FrameBufferInfo,
    pub memory_map: MemoryMapInfo,
    /// UEFI ランタイムサービスの ResetSystem 関数のアドレス（取れなければ 0）。
    /// 型は `extern "efiapi" fn(reset_type: u32, status: usize, data_size: usize, data: *const u8) -> !`
    pub uefi_reset_system: u64,
}

/// GOP のフレームバッファ情報。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FrameBufferInfo {
    /// フレームバッファ先頭の物理アドレス（UEFI の恒等マップのまま使える）
    pub base: u64,
    /// フレームバッファ全体のバイト数
    pub size: u64,
    /// 横方向の表示ピクセル数
    pub width: u32,
    /// 縦方向の表示ピクセル数
    pub height: u32,
    /// 1行あたりのピクセル数。width と一致するとは限らない（実機では 1366 に対し 1376）
    pub stride: u32,
    pub pixel_format: PixelFormat,
}

/// 1ピクセル 4 バイトのうち、どのバイトがどの色か。
/// ローダはこの2種類以外（Bitmask / BltOnly）なら起動を中止する。
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// バイト順に R, G, B, 予約
    Rgb = 0,
    /// バイト順に B, G, R, 予約
    Bgr = 1,
}

/// ExitBootServices 時点の UEFI メモリマップ（ディスクリプタの配列をそのまま渡す）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MemoryMapInfo {
    /// ディスクリプタ配列の先頭の物理アドレス（LOADER_DATA 領域にある）
    pub buffer: u64,
    /// 配列全体のバイト数
    pub map_size: u64,
    /// ディスクリプタ1個のバイト数。size_of::<MemoryDescriptor>() と一致するとは限らない
    pub descriptor_size: u64,
}

/// UEFI の EFI_MEMORY_DESCRIPTOR（UEFI 仕様 7.2 GetMemoryMap）。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MemoryDescriptor {
    pub ty: u32,
    pub physical_start: u64,
    pub virtual_start: u64,
    pub page_count: u64,
    pub attribute: u64,
}

/// UEFI のメモリタイプのうち、カーネルが気にするもの。
pub mod memory_type {
    pub const LOADER_CODE: u32 = 1;
    pub const LOADER_DATA: u32 = 2;
    pub const BOOT_SERVICES_CODE: u32 = 3;
    pub const BOOT_SERVICES_DATA: u32 = 4;
    pub const CONVENTIONAL: u32 = 7;
}

/// UEFI のページサイズ（メモリマップの page_count の単位）。
pub const UEFI_PAGE_SIZE: u64 = 4096;

impl MemoryMapInfo {
    /// ディスクリプタを順に返す。
    ///
    /// # Safety
    /// `buffer` から `map_size` バイトが有効なメモリマップであること。
    pub unsafe fn iter(&self) -> impl Iterator<Item = MemoryDescriptor> + '_ {
        let count = if self.descriptor_size == 0 {
            0
        } else {
            self.map_size / self.descriptor_size
        };
        (0..count).map(move |i| {
            let p = (self.buffer + i * self.descriptor_size) as *const MemoryDescriptor;
            // ディスクリプタサイズが構造体サイズと違いうるので、アラインを仮定せずに読む
            unsafe { p.read_unaligned() }
        })
    }
}
