//! GDT / TSS / IDT と、割り込み・例外の入口。
//!
//! stable Rust では `extern "x86-interrupt"` が使えないので、各ベクタの入口を naked 関数で書き、
//! 共通の入口 `common_entry` でレジスタを保存してから Rust の `dispatch` を呼ぶ。
//! スタック上の並び（低いアドレスから）: r15..rax（15個）, vector, error_code, rip, cs, rflags, rsp, ss

use core::arch::{asm, naked_asm};
use core::mem::size_of;
use spin::Mutex;

// ---------------------------------------------------------------- 割り込みフラグ

/// 割り込みを止めて f を実行し、元の状態に戻す（ロックを取る処理を割り込みと競合させないため）
pub fn without_interrupts<T>(f: impl FnOnce() -> T) -> T {
    let flags: u64;
    unsafe { asm!("pushfq; pop {}", out(reg) flags, options(nomem, preserves_flags)) };
    let enabled = flags & (1 << 9) != 0;
    if enabled {
        unsafe { asm!("cli", options(nomem, nostack)) };
    }
    let r = f();
    if enabled {
        unsafe { asm!("sti", options(nomem, nostack)) };
    }
    r
}

pub fn enable() {
    unsafe { asm!("sti", options(nomem, nostack)) };
}

// ---------------------------------------------------------------- GDT / TSS

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
const TSS_SEL: u16 = 0x18;

/// ダブルフォルト用の IST 番号（スタックが壊れていても例外を表示できるよう別スタックを使う）
const DOUBLE_FAULT_IST: u8 = 1;
const IST_STACK_SIZE: usize = 16 * 1024;

#[repr(C, align(16))]
struct Stack<const N: usize>([u8; N]);

static mut DOUBLE_FAULT_STACK: Stack<IST_STACK_SIZE> = Stack([0; IST_STACK_SIZE]);

#[repr(C, packed(4))]
struct Tss {
    _reserved0: u32,
    rsp: [u64; 3],
    _reserved1: u64,
    ist: [u64; 7],
    _reserved2: u64,
    _reserved3: u16,
    iomap_base: u16,
}

static mut TSS: Tss = Tss {
    _reserved0: 0,
    rsp: [0; 3],
    _reserved1: 0,
    ist: [0; 7],
    _reserved2: 0,
    _reserved3: 0,
    iomap_base: size_of::<Tss>() as u16,
};

/// null, kernel code, kernel data, TSS(16バイト = 2エントリ)
static mut GDT: [u64; 5] = [
    0,
    0x00af_9a00_0000_ffff, // 64bit コード, DPL0
    0x00cf_9200_0000_ffff, // データ, DPL0
    0,
    0,
];

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

pub fn init_gdt() {
    unsafe {
        let df_stack = &raw const DOUBLE_FAULT_STACK as u64;
        TSS.ist[(DOUBLE_FAULT_IST - 1) as usize] = df_stack + IST_STACK_SIZE as u64;

        // TSS ディスクリプタ（Intel SDM Vol.3 7.2.3）
        let base = &raw const TSS as u64;
        let limit = (size_of::<Tss>() - 1) as u64;
        GDT[3] = (limit & 0xffff)
            | ((base & 0xff_ffff) << 16)
            | (0x89 << 40) // present, type = 64bit TSS (available)
            | (((limit >> 16) & 0xf) << 48)
            | (((base >> 24) & 0xff) << 56);
        GDT[4] = base >> 32;

        let ptr = DescriptorTablePointer { limit: (size_of::<[u64; 5]>() - 1) as u16, base: &raw const GDT as u64 };
        asm!(
            "lgdt [{ptr}]",
            // CS は mov で変えられないので、far return で読み直す
            "push {cs}",
            "lea {tmp}, [rip + 2f]",
            "push {tmp}",
            "retfq",
            "2:",
            "mov ds, {ds:x}",
            "mov es, {ds:x}",
            "mov ss, {ds:x}",
            "xor {tmp:e}, {tmp:e}",
            "mov fs, {tmp:x}",
            "mov gs, {tmp:x}",
            "ltr {tss:x}",
            ptr = in(reg) &ptr,
            cs = in(reg) KERNEL_CS as u64,
            ds = in(reg) KERNEL_DS as u64,
            tss = in(reg) TSS_SEL as u64,
            tmp = out(reg) _,
        );
    }
}

// ---------------------------------------------------------------- IDT

#[repr(C)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    _reserved: u32,
}

impl IdtEntry {
    const EMPTY: IdtEntry =
        IdtEntry { offset_low: 0, selector: 0, ist: 0, type_attr: 0, offset_mid: 0, offset_high: 0, _reserved: 0 };

    fn new(handler: u64, ist: u8) -> Self {
        IdtEntry {
            offset_low: handler as u16,
            selector: KERNEL_CS,
            ist,
            type_attr: 0x8e, // present, DPL0, 64bit 割り込みゲート（入ると IF=0）
            offset_mid: (handler >> 16) as u16,
            offset_high: (handler >> 32) as u32,
            _reserved: 0,
        }
    }
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::EMPTY; 256];

/// 割り込みの時にスタックに積まれているもの
#[repr(C)]
#[derive(Debug)]
pub struct InterruptFrame {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rbx: u64,
    pub rax: u64,
    pub vector: u64,
    pub error_code: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

/// 共通の入口: 汎用レジスタを保存して dispatch(frame) を呼び、戻ったら復元して iretq。
/// 入口時点でスタックは 16 バイト境界 + (5+2)*8。ここで 15 個積むと 16 バイト境界になる。
#[unsafe(naked)]
extern "C" fn common_entry() {
    naked_asm!(
        "push rax", "push rbx", "push rcx", "push rdx", "push rsi", "push rdi", "push rbp",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "cld",
        "mov rdi, rsp",
        "call {dispatch}",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rbp", "pop rdi", "pop rsi", "pop rdx", "pop rcx", "pop rbx", "pop rax",
        "add rsp, 16", // vector と error_code を捨てる
        "iretq",
        dispatch = sym dispatch,
    );
}

/// ベクタごとの入口。CPU がエラーコードを積まない例外ではダミーの 0 を積んで並びを揃える。
macro_rules! entry {
    ($name:ident, $vec:expr, err) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            naked_asm!("push {v}", "jmp {c}", v = const $vec, c = sym common_entry);
        }
    };
    ($name:ident, $vec:expr) => {
        #[unsafe(naked)]
        extern "C" fn $name() {
            naked_asm!("push 0", "push {v}", "jmp {c}", v = const $vec, c = sym common_entry);
        }
    };
}

// 全 256 ベクタに入口を作る（未登録のベクタに割り込みが来ても #GP にならないように）
entry!(v0, 0);
entry!(v1, 1);
entry!(v2, 2);
entry!(v3, 3);
entry!(v4, 4);
entry!(v5, 5);
entry!(v6, 6);
entry!(v7, 7);
entry!(v8, 8, err);
entry!(v9, 9);
entry!(v10, 10, err);
entry!(v11, 11, err);
entry!(v12, 12, err);
entry!(v13, 13, err);
entry!(v14, 14, err);
entry!(v15, 15);
entry!(v16, 16);
entry!(v17, 17, err);
entry!(v18, 18);
entry!(v19, 19);
entry!(v20, 20);
entry!(v21, 21, err);
entry!(v22, 22);
entry!(v23, 23);
entry!(v24, 24);
entry!(v25, 25);
entry!(v26, 26);
entry!(v27, 27);
entry!(v28, 28);
entry!(v29, 29, err);
entry!(v30, 30, err);
entry!(v31, 31);
entry!(v32, 32);
entry!(v33, 33);
entry!(v34, 34);
entry!(v35, 35);
entry!(v36, 36);
entry!(v37, 37);
entry!(v38, 38);
entry!(v39, 39);
entry!(v40, 40);
entry!(v41, 41);
entry!(v42, 42);
entry!(v43, 43);
entry!(v44, 44);
entry!(v45, 45);
entry!(v46, 46);
entry!(v47, 47);
entry!(v48, 48);
entry!(v49, 49);
entry!(v50, 50);
entry!(v51, 51);
entry!(v52, 52);
entry!(v53, 53);
entry!(v54, 54);
entry!(v55, 55);
entry!(v56, 56);
entry!(v57, 57);
entry!(v58, 58);
entry!(v59, 59);
entry!(v60, 60);
entry!(v61, 61);
entry!(v62, 62);
entry!(v63, 63);
entry!(v64, 64);
entry!(v65, 65);
entry!(v66, 66);
entry!(v67, 67);
entry!(v68, 68);
entry!(v69, 69);
entry!(v70, 70);
entry!(v71, 71);
entry!(v72, 72);
entry!(v73, 73);
entry!(v74, 74);
entry!(v75, 75);
entry!(v76, 76);
entry!(v77, 77);
entry!(v78, 78);
entry!(v79, 79);
entry!(v80, 80);
entry!(v81, 81);
entry!(v82, 82);
entry!(v83, 83);
entry!(v84, 84);
entry!(v85, 85);
entry!(v86, 86);
entry!(v87, 87);
entry!(v88, 88);
entry!(v89, 89);
entry!(v90, 90);
entry!(v91, 91);
entry!(v92, 92);
entry!(v93, 93);
entry!(v94, 94);
entry!(v95, 95);
entry!(v96, 96);
entry!(v97, 97);
entry!(v98, 98);
entry!(v99, 99);
entry!(v100, 100);
entry!(v101, 101);
entry!(v102, 102);
entry!(v103, 103);
entry!(v104, 104);
entry!(v105, 105);
entry!(v106, 106);
entry!(v107, 107);
entry!(v108, 108);
entry!(v109, 109);
entry!(v110, 110);
entry!(v111, 111);
entry!(v112, 112);
entry!(v113, 113);
entry!(v114, 114);
entry!(v115, 115);
entry!(v116, 116);
entry!(v117, 117);
entry!(v118, 118);
entry!(v119, 119);
entry!(v120, 120);
entry!(v121, 121);
entry!(v122, 122);
entry!(v123, 123);
entry!(v124, 124);
entry!(v125, 125);
entry!(v126, 126);
entry!(v127, 127);
entry!(v128, 128);
entry!(v129, 129);
entry!(v130, 130);
entry!(v131, 131);
entry!(v132, 132);
entry!(v133, 133);
entry!(v134, 134);
entry!(v135, 135);
entry!(v136, 136);
entry!(v137, 137);
entry!(v138, 138);
entry!(v139, 139);
entry!(v140, 140);
entry!(v141, 141);
entry!(v142, 142);
entry!(v143, 143);
entry!(v144, 144);
entry!(v145, 145);
entry!(v146, 146);
entry!(v147, 147);
entry!(v148, 148);
entry!(v149, 149);
entry!(v150, 150);
entry!(v151, 151);
entry!(v152, 152);
entry!(v153, 153);
entry!(v154, 154);
entry!(v155, 155);
entry!(v156, 156);
entry!(v157, 157);
entry!(v158, 158);
entry!(v159, 159);
entry!(v160, 160);
entry!(v161, 161);
entry!(v162, 162);
entry!(v163, 163);
entry!(v164, 164);
entry!(v165, 165);
entry!(v166, 166);
entry!(v167, 167);
entry!(v168, 168);
entry!(v169, 169);
entry!(v170, 170);
entry!(v171, 171);
entry!(v172, 172);
entry!(v173, 173);
entry!(v174, 174);
entry!(v175, 175);
entry!(v176, 176);
entry!(v177, 177);
entry!(v178, 178);
entry!(v179, 179);
entry!(v180, 180);
entry!(v181, 181);
entry!(v182, 182);
entry!(v183, 183);
entry!(v184, 184);
entry!(v185, 185);
entry!(v186, 186);
entry!(v187, 187);
entry!(v188, 188);
entry!(v189, 189);
entry!(v190, 190);
entry!(v191, 191);
entry!(v192, 192);
entry!(v193, 193);
entry!(v194, 194);
entry!(v195, 195);
entry!(v196, 196);
entry!(v197, 197);
entry!(v198, 198);
entry!(v199, 199);
entry!(v200, 200);
entry!(v201, 201);
entry!(v202, 202);
entry!(v203, 203);
entry!(v204, 204);
entry!(v205, 205);
entry!(v206, 206);
entry!(v207, 207);
entry!(v208, 208);
entry!(v209, 209);
entry!(v210, 210);
entry!(v211, 211);
entry!(v212, 212);
entry!(v213, 213);
entry!(v214, 214);
entry!(v215, 215);
entry!(v216, 216);
entry!(v217, 217);
entry!(v218, 218);
entry!(v219, 219);
entry!(v220, 220);
entry!(v221, 221);
entry!(v222, 222);
entry!(v223, 223);
entry!(v224, 224);
entry!(v225, 225);
entry!(v226, 226);
entry!(v227, 227);
entry!(v228, 228);
entry!(v229, 229);
entry!(v230, 230);
entry!(v231, 231);
entry!(v232, 232);
entry!(v233, 233);
entry!(v234, 234);
entry!(v235, 235);
entry!(v236, 236);
entry!(v237, 237);
entry!(v238, 238);
entry!(v239, 239);
entry!(v240, 240);
entry!(v241, 241);
entry!(v242, 242);
entry!(v243, 243);
entry!(v244, 244);
entry!(v245, 245);
entry!(v246, 246);
entry!(v247, 247);
entry!(v248, 248);
entry!(v249, 249);
entry!(v250, 250);
entry!(v251, 251);
entry!(v252, 252);
entry!(v253, 253);
entry!(v254, 254);
entry!(v255, 255);

pub const VEC_IRQ_BASE: u8 = 32;
pub const VEC_APIC_TIMER: u8 = 48;
pub const VEC_SPURIOUS: u8 = 255;

const ENTRIES: [extern "C" fn(); 256] = [
v0,v1,v2,v3,v4,v5,v6,v7,v8,v9,v10,v11,v12,v13,v14,v15,v16,v17,v18,v19,v20,v21,v22,v23,v24,v25,v26,v27,v28,v29,v30,v31,v32,v33,v34,v35,v36,v37,v38,v39,v40,v41,v42,v43,v44,v45,v46,v47,v48,v49,v50,v51,v52,v53,v54,v55,v56,v57,v58,v59,v60,v61,v62,v63,v64,v65,v66,v67,v68,v69,v70,v71,v72,v73,v74,v75,v76,v77,v78,v79,v80,v81,v82,v83,v84,v85,v86,v87,v88,v89,v90,v91,v92,v93,v94,v95,v96,v97,v98,v99,v100,v101,v102,v103,v104,v105,v106,v107,v108,v109,v110,v111,v112,v113,v114,v115,v116,v117,v118,v119,v120,v121,v122,v123,v124,v125,v126,v127,v128,v129,v130,v131,v132,v133,v134,v135,v136,v137,v138,v139,v140,v141,v142,v143,v144,v145,v146,v147,v148,v149,v150,v151,v152,v153,v154,v155,v156,v157,v158,v159,v160,v161,v162,v163,v164,v165,v166,v167,v168,v169,v170,v171,v172,v173,v174,v175,v176,v177,v178,v179,v180,v181,v182,v183,v184,v185,v186,v187,v188,v189,v190,v191,v192,v193,v194,v195,v196,v197,v198,v199,v200,v201,v202,v203,v204,v205,v206,v207,v208,v209,v210,v211,v212,v213,v214,v215,v216,v217,v218,v219,v220,v221,v222,v223,v224,v225,v226,v227,v228,v229,v230,v231,v232,v233,v234,v235,v236,v237,v238,v239,v240,v241,v242,v243,v244,v245,v246,v247,v248,v249,v250,v251,v252,v253,v254,v255,
];

pub fn init_idt() {
    unsafe {
        for (vec, f) in ENTRIES.iter().enumerate() {
            let ist = if vec == 8 { DOUBLE_FAULT_IST } else { 0 };
            IDT[vec] = IdtEntry::new(*f as u64, ist);
        }
        let ptr = DescriptorTablePointer { limit: (size_of::<[IdtEntry; 256]>() - 1) as u16, base: &raw const IDT as u64 };
        asm!("lidt [{}]", in(reg) &ptr, options(readonly, nostack, preserves_flags));
    }
}

// ---------------------------------------------------------------- 振り分け

/// 登録されていないベクタに来た割り込みの数（情報として表示する）
pub static UNKNOWN_IRQS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// ハードウェア割り込みのハンドラ（vector → 関数）。EOI はハンドラ側で送る。
static HANDLERS: Mutex<[Option<fn(&mut InterruptFrame)>; 256]> = Mutex::new([None; 256]);

pub fn set_handler(vector: u8, f: fn(&mut InterruptFrame)) {
    without_interrupts(|| HANDLERS.lock()[vector as usize] = Some(f));
}

extern "C" fn dispatch(frame: &mut InterruptFrame) {
    let vec = frame.vector as usize;
    if vec < 32 {
        if vec == 3 {
            // ブレークポイントは表示だけして続行する（動作確認用）
            crate::serial_println!("breakpoint at {:#x}", frame.rip);
            return;
        }
        exception(frame);
    }
    let handler = HANDLERS.lock()[vec];
    match handler {
        Some(f) => f(frame),
        None => {
            // 知らない割り込み: 数えて EOI だけ送る（スプリアスには EOI を送らない）
            if vec != VEC_SPURIOUS as usize {
                UNKNOWN_IRQS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                crate::timer::eoi();
            }
        }
    }
}

const EXCEPTION_NAMES: [&str; 32] = [
    "Divide Error (#DE)", "Debug (#DB)", "NMI", "Breakpoint (#BP)", "Overflow (#OF)", "Bound Range (#BR)",
    "Invalid Opcode (#UD)", "Device Not Available (#NM)", "Double Fault (#DF)", "Coprocessor Segment Overrun",
    "Invalid TSS (#TS)", "Segment Not Present (#NP)", "Stack-Segment Fault (#SS)", "General Protection (#GP)",
    "Page Fault (#PF)", "Reserved", "x87 FPU Error (#MF)", "Alignment Check (#AC)", "Machine Check (#MC)",
    "SIMD Exception (#XM)", "Virtualization (#VE)", "Control Protection (#CP)", "Reserved", "Reserved", "Reserved",
    "Reserved", "Reserved", "Reserved", "Hypervisor Injection", "VMM Communication (#VC)", "Security (#SX)",
    "Reserved",
];

/// CPU 例外: panic と同じ赤い画面に内容を出して停止する
fn exception(f: &InterruptFrame) -> ! {
    let cr2: u64;
    unsafe { asm!("mov {}, cr2", out(reg) cr2, options(nomem, nostack, preserves_flags)) };
    let name = EXCEPTION_NAMES[f.vector as usize];
    crate::panic::fatal(format_args!(
        "CPU exception: {}\nvector {}  error code {:#x}\nRIP {:#018x}  CS {:#x}  RFLAGS {:#x}\nRSP {:#018x}  SS {:#x}  CR2 {:#018x}\nRAX {:#018x}  RBX {:#018x}  RCX {:#018x}\nRDX {:#018x}  RSI {:#018x}  RDI {:#018x}",
        name, f.vector, f.error_code, f.rip, f.cs, f.rflags, f.rsp, f.ss, cr2, f.rax, f.rbx, f.rcx, f.rdx, f.rsi, f.rdi
    ));
}
