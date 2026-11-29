//! 実機確認用の診断情報（起動ログに出す）。12/1 に写真で持ち帰るため。

use crate::println;
use core::arch::asm;
use core::arch::x86_64::__cpuid;

fn rdmsr(msr: u32) -> u64 {
    let (lo, hi): (u32, u32);
    unsafe { asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags)) };
    ((hi as u64) << 32) | lo as u64
}

fn mtrr_type_name(t: u64) -> &'static str {
    match t {
        0 => "UC",
        1 => "WC",
        4 => "WT",
        5 => "WP",
        6 => "WB",
        _ => "?",
    }
}

/// 物理アドレス addr に効いている MTRR のメモリタイプ（可変 MTRR を見る。なければ既定のタイプ）
fn mtrr_type(addr: u64) -> (u64, bool) {
    let cap = rdmsr(0xfe);
    let def = rdmsr(0x2ff);
    if def & (1 << 11) == 0 {
        return (0, false); // MTRR 無効 = 全部 UC
    }
    let vcnt = (cap & 0xff) as u32;
    for i in 0..vcnt {
        let base = rdmsr(0x200 + 2 * i);
        let mask = rdmsr(0x201 + 2 * i);
        if mask & (1 << 11) == 0 {
            continue;
        }
        let m = mask & !0xfff;
        if addr & m == base & m & !0xfff {
            return (base & 0xff, true);
        }
    }
    (def & 0xff, false)
}

pub fn print(fb_base: u64, tpr_initial: u32, apic_base: u64) {
    let r1 = __cpuid(1);
    let family = ((r1.eax >> 8) & 0xf) + ((r1.eax >> 20) & 0xff);
    let model = ((r1.eax >> 4) & 0xf) | (((r1.eax >> 16) & 0xf) << 4);
    let max = __cpuid(0).eax;
    use alloc::format;
    use alloc::string::String;
    let leaf = |n: u32| -> String {
        if max >= n {
            let r = __cpuid(n);
            format!("{}/{}/{}", r.eax, r.ebx, r.ecx)
        } else {
            String::from("n/a")
        }
    };
    let (t, var) = mtrr_type(fb_base);
    println!(
        "       diag: cpu family {:#x} model {:#x} stepping {}  cpuid15 {}  cpuid16(MHz) {}",
        family,
        model,
        r1.eax & 0xf,
        leaf(0x15),
        leaf(0x16)
    );
    println!(
        "       diag: apic_base {:#x}  tpr(initial) {:#x}  framebuffer MTRR {} ({})",
        apic_base,
        tpr_initial,
        mtrr_type_name(t),
        if var { "variable" } else { "default" }
    );
}
