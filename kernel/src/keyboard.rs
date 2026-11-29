//! PS/2 キーボード（ポーリング）。
//!
//! 8259 PIC を止めているので IRQ1 は使わず、メインループから 1ms ごとに PS/2 コントローラを読む。
//! スキャンコードはセット1（コントローラの変換が有効な既定の状態）を前提にする。
//! 実機の USB キーボードは、ファームウェアの「レガシー USB サポート」が PS/2 として見せてくれる場合だけ使える。

use crate::port::inb;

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
}

impl Keyboard {
    pub fn new() -> Self {
        // コントローラがない機械では 0xff が返る
        let present = unsafe { inb(STATUS) } != 0xff;
        let mut kb = Self { extended: false, present };
        // 起動中に溜まったデータを捨てる
        if present {
            for _ in 0..32 {
                if unsafe { inb(STATUS) } & 1 == 0 {
                    break;
                }
                let _ = unsafe { inb(DATA) };
            }
        }
        kb.extended = false;
        kb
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
