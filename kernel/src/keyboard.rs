//! PS/2 キーボード（ポーリング）。
//!
//! 8259 PIC を止めているので IRQ1 は使わず、メインループから 1ms ごとに PS/2 コントローラを読む。
//! スキャンコードはセット1（コントローラの変換が有効な既定の状態）を前提にする。
//! 実機の USB キーボードは、ファームウェアの「レガシー USB サポート」が PS/2 として見せてくれる場合だけ使える。

use crate::port::{inb, outb};

const DATA: u16 = 0x60;
const STATUS: u16 = 0x64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Space,
    Enter,
    Esc,
    Char(char),
}

pub struct Keyboard {
    extended: bool,
    present: bool,
    /// 診断用: 初期化前後のコントローラ設定バイト、受け取ったバイト数、最後に受け取ったバイト
    pub config_before: Option<u8>,
    pub config_after: Option<u8>,
    pub bytes: u64,
    pub last: [u8; 4],
    /// 診断用（RSOS_KBD_DEBUG のときだけ試す）: コントローラのテスト、ポートのテスト、リセットの応答、送信開始の応答
    pub self_test: Option<u8>,
    pub port_test: Option<u8>,
    pub reset_resp: [Option<u8>; 2],
    pub enable_ack: Option<u8>,
}

/// read_wait より長く待つ版（キーボードのリセットは最大 0.5 秒ほどかかる）
fn read_wait_long() -> Option<u8> {
    for _ in 0..5_000_000 {
        if unsafe { inb(STATUS) } & 0x01 != 0 {
            return Some(unsafe { inb(DATA) });
        }
    }
    None
}

/// コントローラの入力バッファが空くのを待つ（回数に上限）
fn wait_write() -> bool {
    for _ in 0..100_000 {
        if unsafe { inb(STATUS) } & 0x02 == 0 {
            return true;
        }
    }
    false
}

/// 出力バッファにデータが来るのを待って読む（回数に上限）
fn read_wait() -> Option<u8> {
    for _ in 0..100_000 {
        if unsafe { inb(STATUS) } & 0x01 != 0 {
            return Some(unsafe { inb(DATA) });
        }
    }
    None
}

fn command(cmd: u8) -> bool {
    wait_write() && {
        unsafe { outb(STATUS, cmd) };
        true
    }
}

fn write_data(v: u8) -> bool {
    wait_write() && {
        unsafe { outb(DATA, v) };
        true
    }
}

fn flush() {
    for _ in 0..64 {
        if unsafe { inb(STATUS) } & 1 == 0 {
            break;
        }
        let _ = unsafe { inb(DATA) };
    }
}

impl Keyboard {
    pub fn new() -> Self {
        // コントローラがない機械では 0xff が返る
        let present = unsafe { inb(STATUS) } != 0xff;
        let mut kb = Self {
            extended: false,
            present,
            config_before: None,
            config_after: None,
            bytes: 0,
            last: [0; 4],
            self_test: None,
            port_test: None,
            reset_resp: [None; 2],
            enable_ack: None,
        };
        if present {
            kb.init_controller();
        }
        kb
    }

    /// PS/2 コントローラを初期化し直す。ファームウェアがキーボードを止めたまま・変換なしのまま渡すことがあるため。
    /// - 両ポートを止めて溜まったデータを捨てる
    /// - 設定バイト: キーボードのクロック有効、スキャンコード変換（セット1）有効（割り込みビットはファームウェアのまま。読むのはポーリング）
    /// - キーボードのポートを有効にして、キーボードに「送信開始 (0xF4)」を送る
    fn init_controller(&mut self) {
        command(0xad); // キーボードのポートを止める
        command(0xa7); // マウスのポートを止める
        flush();
        if command(0x20) {
            self.config_before = read_wait();
        }
        let debug = option_env!("RSOS_KBD_DEBUG").is_some();
        if debug {
            // コントローラのテスト（0x55 なら正常）。設定バイトが初期化される機種があるので、この後で書き直す
            if command(0xaa) {
                self.self_test = read_wait_long();
            }
            // キーボード側ポートのテスト（0x00 なら正常）
            if command(0xab) {
                self.port_test = read_wait_long();
            }
        }
        if let Some(cfg) = self.config_before {
            // bit0（キーボード割り込み）はファームウェアの設定のまま残す。CPU 側（8259 / I/O APIC）では止めているので割り込みは来ないが、
            // ファームウェアがキーボードを再現している機種では、このビットが立っていないとデータを流さないことがあるため。
            // bit1（マウス割り込み）は消す、bit4（キーボードのクロック停止）は消す、bit6（変換）は立てる
            let new = (cfg & !0x02 & !0x10) | 0x40;
            if command(0x60) && write_data(new) {
                self.config_after = Some(new);
            }
        }
        command(0xae); // キーボードのポートを有効に
        flush();
        if debug {
            // キーボードのリセット（0xFA の後に自己診断の結果 0xAA が返れば、キーボードがつながっている）
            if write_data(0xff) {
                self.reset_resp[0] = read_wait_long();
                self.reset_resp[1] = read_wait_long();
            }
            flush();
        }
        write_data(0xf4); // キーボードに送信開始を指示（応答 0xFA）
        self.enable_ack = if debug { read_wait_long() } else { read_wait() };
        flush();
    }

    pub fn present(&self) -> bool {
        self.present
    }

    /// 押されたキーを1つ返す（なければ None）。離した時のコードやマウスのデータは捨てる。
    pub fn poll(&mut self) -> Option<Key> {
        if !self.present {
            return None;
        }
        for _ in 0..16 {
            let status = unsafe { inb(STATUS) };
            if status & 1 == 0 {
                return None;
            }
            let code = unsafe { inb(DATA) };
            self.bytes += 1;
            self.last.rotate_left(1);
            self.last[3] = code;
            if status & 0x20 != 0 {
                continue; // マウス（AUX）のデータ
            }
            if code == 0xe0 {
                self.extended = true;
                continue;
            }
            let ext = core::mem::replace(&mut self.extended, false);
            if code & 0x80 != 0 {
                continue; // 離した
            }
            if let Some(k) = decode(code, ext) {
                return Some(k);
            }
        }
        None
    }
}

fn decode(code: u8, ext: bool) -> Option<Key> {
    if ext {
        return match code {
            0x4b => Some(Key::Left),
            0x4d => Some(Key::Right),
            0x48 => Some(Key::Up),
            0x50 => Some(Key::Down),
            0x1c => Some(Key::Enter),
            _ => None,
        };
    }
    const ROW1: &[u8] = b"1234567890";
    const ROW_Q: &[u8] = b"qwertyuiop";
    const ROW_A: &[u8] = b"asdfghjkl";
    const ROW_Z: &[u8] = b"zxcvbnm";
    Some(match code {
        0x01 => Key::Esc,
        0x1c => Key::Enter,
        0x39 => Key::Space,
        0x02..=0x0b => Key::Char(ROW1[(code - 0x02) as usize] as char),
        0x10..=0x19 => Key::Char(ROW_Q[(code - 0x10) as usize] as char),
        0x1e..=0x26 => Key::Char(ROW_A[(code - 0x1e) as usize] as char),
        0x2c..=0x32 => Key::Char(ROW_Z[(code - 0x2c) as usize] as char),
        _ => return None,
    })
}
