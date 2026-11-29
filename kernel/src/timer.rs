//! タイマ割り込み（Local APIC タイマ、1000Hz）と時刻。
//!
//! - 8259 PIC は番号を 32〜47 に付け直してから全部マスクする（使わない）。
//! - Local APIC は xAPIC（MMIO）と x2APIC（MSR）の両方に対応する。どちらかはファームウェアの設定次第。
//! - タイマの速さは PIT channel 2 で 10ms 測って較正する。PIT が動かない機械では CPUID の周波数情報、
//!   それもなければ 100MHz と仮定する（アニメーションの速さが多少ずれるだけで止まりはしない）。

use crate::interrupts::{self, InterruptFrame, VEC_APIC_TIMER, VEC_SPURIOUS};
use crate::port::{inb, outb};
use core::arch::asm;
use core::arch::x86_64::__cpuid;
use core::sync::atomic::{AtomicU64, Ordering};

pub const HZ: u64 = 1000;

static TICKS: AtomicU64 = AtomicU64::new(0);

/// 起動してからのミリ秒
pub fn ms() -> u64 {
    TICKS.load(Ordering::Relaxed) * 1000 / HZ
}

/// 指定ミリ秒待つ（割り込みが来るまで hlt で休む）
pub fn sleep_ms(d: u64) {
    let end = ms() + d;
    while ms() < end {
        unsafe { asm!("hlt", options(nomem, nostack)) };
    }
}

// ---------------------------------------------------------------- 8259 PIC

fn disable_pic() {
    unsafe {
        // ICW1〜4: 初期化して番号を 32〜47 に付け直す（マスクしていても、紛れ込んだ割り込みを例外と取り違えないため）
        outb(0x20, 0x11);
        outb(0xa0, 0x11);
        outb(0x21, interrupts::VEC_IRQ_BASE);
        outb(0xa1, interrupts::VEC_IRQ_BASE + 8);
        outb(0x21, 0x04);
        outb(0xa1, 0x02);
        outb(0x21, 0x01);
        outb(0xa1, 0x01);
        // 全部マスク
        outb(0x21, 0xff);
        outb(0xa1, 0xff);
    }
}

// ---------------------------------------------------------------- Local APIC

const IA32_APIC_BASE: u32 = 0x1b;

const REG_ID: u32 = 0x20;
const REG_TPR: u32 = 0x80;
const REG_EOI: u32 = 0xb0;
const REG_LVT_THERMAL: u32 = 0x330;
const REG_LVT_PERF: u32 = 0x340;
const REG_LVT_LINT0: u32 = 0x350;
const REG_LVT_ERROR: u32 = 0x370;
const LVT_MASK: u32 = 1 << 16;
const REG_SVR: u32 = 0xf0;
const REG_LVT_TIMER: u32 = 0x320;
const REG_TIMER_INIT: u32 = 0x380;
const REG_TIMER_CUR: u32 = 0x390;
const REG_TIMER_DIV: u32 = 0x3e0;

#[derive(Clone, Copy)]
enum ApicMode {
    XApic(u64),
    X2Apic,
}

static mut MODE: ApicMode = ApicMode::XApic(0xfee0_0000);

unsafe fn rdmsr(msr: u32) -> u64 {
    let (lo, hi): (u32, u32);
    unsafe { asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags)) };
    ((hi as u64) << 32) | lo as u64
}

unsafe fn wrmsr(msr: u32, v: u64) {
    unsafe {
        asm!("wrmsr", in("ecx") msr, in("eax") v as u32, in("edx") (v >> 32) as u32, options(nomem, nostack, preserves_flags))
    };
}

fn apic_read(reg: u32) -> u32 {
    unsafe {
        match MODE {
            ApicMode::XApic(base) => ((base + reg as u64) as *const u32).read_volatile(),
            ApicMode::X2Apic => rdmsr(0x800 + (reg >> 4)) as u32,
        }
    }
}

fn apic_write(reg: u32, v: u32) {
    unsafe {
        match MODE {
            ApicMode::XApic(base) => ((base + reg as u64) as *mut u32).write_volatile(v),
            ApicMode::X2Apic => wrmsr(0x800 + (reg >> 4), v as u64),
        }
    }
}

pub fn eoi() {
    apic_write(REG_EOI, 0);
}

/// 較正の方法（起動ログに出す）
#[derive(Debug, Clone, Copy)]
pub enum Calibration {
    Pit,
    Cpuid,
    Guess,
}

pub struct TimerInfo {
    pub x2apic: bool,
    pub apic_hz: u64,
    pub calibration: Calibration,
    pub tpr_initial: u32,
    pub apic_base: u64,
}

pub fn init() -> TimerInfo {
    disable_pic();

    // APIC を有効化（グローバル有効ビット 11 を立てる。x2APIC かどうかはファームウェアの設定を引き継ぐ）
    let base_msr = unsafe { rdmsr(IA32_APIC_BASE) };
    let x2apic = base_msr & (1 << 10) != 0;
    unsafe {
        if base_msr & (1 << 11) == 0 {
            wrmsr(IA32_APIC_BASE, base_msr | (1 << 11));
        }
        MODE = if x2apic { ApicMode::X2Apic } else { ApicMode::XApic(base_msr & 0xf_ffff_f000) };
    }
    let _ = apic_read(REG_ID);
    let tpr_initial = apic_read(REG_TPR);

    // スプリアス割り込みベクタを設定し、APIC をソフトウェア的に有効化（bit 8）
    apic_write(REG_SVR, VEC_SPURIOUS as u32 | 0x100);
    // 優先度しきい値を 0 に（ファームウェアが高い値のまま残すとタイマ割り込みが届かない）
    apic_write(REG_TPR, 0);
    // 使わない割り込み源をマスク（LINT0 = 8259 経由の割り込み。LINT1 = NMI はファームウェアの設定のまま）
    for reg in [REG_LVT_TIMER, REG_LVT_THERMAL, REG_LVT_PERF, REG_LVT_LINT0, REG_LVT_ERROR] {
        apic_write(reg, apic_read(reg) | LVT_MASK);
    }
    mask_ioapic();
    interrupts::set_handler(VEC_APIC_TIMER, on_tick);

    // 分周 16
    apic_write(REG_TIMER_DIV, 0x3);
    let (apic_hz, calibration) = calibrate();

    // 周期モード（bit 17）で HZ 回/秒
    let count = (apic_hz / HZ).clamp(1, u32::MAX as u64) as u32;
    apic_write(REG_LVT_TIMER, VEC_APIC_TIMER as u32 | (1 << 17));
    apic_write(REG_TIMER_INIT, count);

    TimerInfo { x2apic, apic_hz, calibration, tpr_initial, apic_base: base_msr }
}

/// I/O APIC（標準のアドレス 0xFEC00000）の全エントリをマスクする。
/// ファームウェアが有効にしたまま渡した割り込み（HPET など）が、知らないベクタで届かないようにする。
fn mask_ioapic() {
    const IOAPIC: u64 = 0xfec0_0000;
    unsafe {
        let sel = IOAPIC as *mut u32;
        let win = (IOAPIC + 0x10) as *mut u32;
        sel.write_volatile(1); // バージョンレジスタ
        let ver = win.read_volatile();
        if ver == 0xffff_ffff {
            return; // ない
        }
        let max = ((ver >> 16) & 0xff).min(239);
        for i in 0..=max {
            sel.write_volatile(0x10 + i * 2);
            let lo = win.read_volatile();
            sel.write_volatile(0x10 + i * 2);
            win.write_volatile(lo | LVT_MASK);
        }
    }
}

/// タイマ割り込みが来ているか確かめる（hlt で待つと永久に止まりうるので、pause で回数を区切って待つ）。
/// 来なければ APIC の状態を panic 画面に出す。
pub fn check_ticking() {
    let before = TICKS.load(Ordering::Relaxed);
    for _ in 0..2_000_000_000u64 {
        if TICKS.load(Ordering::Relaxed) > before + 10 {
            return;
        }
        core::hint::spin_loop();
    }
    crate::panic::fatal(format_args!(
        "Timer interrupts are not arriving.\nLVT timer {:#x}  initial {:#x}  current {:#x}  divide {:#x}\nTPR {:#x}  SVR {:#x}  IA32_APIC_BASE {:#x}  ticks {}",
        apic_read(REG_LVT_TIMER),
        apic_read(REG_TIMER_INIT),
        apic_read(REG_TIMER_CUR),
        apic_read(REG_TIMER_DIV),
        apic_read(REG_TPR),
        apic_read(REG_SVR),
        unsafe { rdmsr(IA32_APIC_BASE) },
        TICKS.load(Ordering::Relaxed),
    ));
}

/// APIC タイマ（分周 16 後）の 1 秒あたりのカウント数を求める
fn calibrate() -> (u64, Calibration) {
    if option_env!("RSOS_NO_PIT").is_none() {
        if let Some(hz) = calibrate_with_pit() {
            return (hz, Calibration::Pit);
        }
    }
    // CPUID 0x15: ECX = コア水晶の周波数 (Hz)。0x16: ECX = バス周波数 (MHz)。APIC タイマはこれで動く。
    let max_leaf = __cpuid(0).eax;
    if max_leaf >= 0x15 {
        let r = __cpuid(0x15);
        if r.ecx != 0 {
            return (r.ecx as u64 / 16, Calibration::Cpuid);
        }
        // Skylake〜Comet Lake は水晶の周波数を報告しない（ECX=0）が 24MHz（Linux と同じ扱い）
        if r.eax != 0 && r.ebx != 0 {
            return (24_000_000 / 16, Calibration::Cpuid);
        }
    }
    if max_leaf >= 0x16 {
        let bus_mhz = __cpuid(0x16).ecx as u64 & 0xffff;
        if bus_mhz != 0 {
            return (bus_mhz * 1_000_000 / 16, Calibration::Cpuid);
        }
    }
    (100_000_000 / 16, Calibration::Guess)
}

/// PIT channel 2 を 10ms のワンショットにして、その間に APIC タイマがいくつ減るかを数える。
/// PIT が動いていなければ（一定回数待っても終わらなければ）None。
fn calibrate_with_pit() -> Option<u64> {
    const PIT_HZ: u64 = 1_193_182;
    const MS: u64 = 10;
    let pit_count = (PIT_HZ * MS / 1000) as u16;
    unsafe {
        // ゲートを開け、スピーカーは切る
        let p61 = inb(0x61);
        outb(0x61, (p61 & !0x02) | 0x01);
        // channel 2, lo/hi, mode 0 (カウント終了で OUT が立つ)
        outb(0x43, 0xb0);
        outb(0x42, pit_count as u8);
        outb(0x42, (pit_count >> 8) as u8);
        // ゲートを一度閉じて開け直すとカウント開始
        let p61 = inb(0x61);
        outb(0x61, p61 & !0x01);
        outb(0x61, p61 | 0x01);
        // 開始直後は OUT2 (bit5) が 0 のはず。最初から 1 なら PIT は当てにならない
        if inb(0x61) & 0x20 != 0 {
            return None;
        }

        apic_write(REG_TIMER_INIT, u32::MAX);
        let mut done = false;
        // inb は実機で 1µs 程度。10ms なら 1 万回程度で終わるはずなので、50 万回で打ち切る
        for _ in 0..500_000 {
            if inb(0x61) & 0x20 != 0 {
                done = true;
                break;
            }
        }
        let cur = apic_read(REG_TIMER_CUR);
        apic_write(REG_TIMER_INIT, 0);
        if !done {
            return None;
        }
        let elapsed = (u32::MAX - cur) as u64;
        let hz = elapsed * 1000 / MS;
        // 分周前で 1MHz〜5GHz の範囲になければおかしい
        if hz * 16 < 1_000_000 || hz * 16 > 5_000_000_000 {
            return None;
        }
        Some(hz)
    }
}

fn on_tick(_f: &mut InterruptFrame) {
    TICKS.fetch_add(1, Ordering::Relaxed);
    eoi();
}
