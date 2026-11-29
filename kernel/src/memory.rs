//! 物理メモリの確保（最小限）とヒープ。
//!
//! ページテーブルは UEFI の恒等マップ（仮想アドレス = 物理アドレス）のまま使う。
//! 空き領域は UEFI メモリマップの CONVENTIONAL だけを使う。BOOT_SERVICES_* も理屈上は空きだが、
//! カーネルのスタック（UEFI のスタックをそのまま使っている）がそこにあるので触らない。

use boot_info::{MemoryMapInfo, UEFI_PAGE_SIZE, memory_type};
use linked_list_allocator::LockedHeap;

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

/// ヒープの大きさ。バックバッファ（最大 1920x1200x4 ≒ 9MB）が入る大きさにする。
pub const HEAP_SIZE: u64 = 32 * 1024 * 1024;

/// 1MiB 未満は古いハードウェアが使うことがあるので避ける。
const LOW_LIMIT: u64 = 0x10_0000;

/// メモリマップから HEAP_SIZE 以上の連続した空き領域を探してヒープにする。見つかった先頭アドレスを返す。
pub fn init_heap(mm: &MemoryMapInfo) -> u64 {
    let mut best: Option<(u64, u64)> = None; // (start, end)
    for d in unsafe { mm.iter() } {
        if d.ty != memory_type::CONVENTIONAL {
            continue;
        }
        let start = d.physical_start.max(LOW_LIMIT);
        let end = d.physical_start + d.page_count * UEFI_PAGE_SIZE;
        if end <= start || end - start < HEAP_SIZE {
            continue;
        }
        // 一番低いアドレスの候補を使う（4GiB 未満にある可能性が高く、恒等マップされている）
        if best.is_none_or(|(s, _)| start < s) {
            best = Some((start, end));
        }
    }
    let (start, _) = best.expect("no free memory region large enough for the heap");
    unsafe {
        ALLOCATOR.lock().init(start as *mut u8, HEAP_SIZE as usize);
    }
    start
}
