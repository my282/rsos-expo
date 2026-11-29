//! 放置して眺めるデモ。シーンを一定時間ごとに切り替え、下に情報バーを出す。
//! カーネルの浮動小数はソフトウェア計算で遅いので、ピクセルごとの処理は整数と表引きで行う。

use crate::boot_screen;
use crate::font::Font;
use crate::keyboard::{Key, Keyboard};
use crate::framebuffer::{self, Canvas, Color};
use crate::timer;
use alloc::string::String;
use alloc::vec::Vec;
use core::arch::x86_64::__cpuid;
use core::fmt::Write;

const SCENE_MS: u64 = 20_000;
const FRAME_MS: u64 = 33; // 約 30fps
const BAR_H: usize = 40;

/// xorshift 乱数
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn range(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

trait Scene {
    fn name(&self) -> &'static str;
    /// t: シーン開始からのミリ秒。画面の上側 (w, h) に描く
    fn draw(&mut self, s: &mut Canvas, w: usize, h: usize, t: u64);
}

// ---------------------------------------------------------------- シーン1: 星空とワイヤーフレーム

struct Star {
    x: i32,
    y: i32,
    z: i32,
}

struct Space {
    stars: Vec<Star>,
    rng: Rng,
}

impl Space {
    fn new(seed: u64) -> Self {
        let mut rng = Rng(seed);
        let stars = (0..400).map(|_| Self::new_star(&mut rng, true)).collect();
        Self { stars, rng }
    }
    fn new_star(rng: &mut Rng, any_z: bool) -> Star {
        Star {
            x: rng.range(4000) as i32 - 2000,
            y: rng.range(4000) as i32 - 2000,
            z: if any_z { rng.range(1000) as i32 + 1 } else { 1000 },
        }
    }
}

/// 立方体と正八面体の頂点・辺
const CUBE_V: [(f32, f32, f32); 8] = [
    (-1., -1., -1.), (1., -1., -1.), (1., 1., -1.), (-1., 1., -1.),
    (-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.),
];
const CUBE_E: [(usize, usize); 12] =
    [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
const OCTA_V: [(f32, f32, f32); 6] = [(1., 0., 0.), (-1., 0., 0.), (0., 1., 0.), (0., -1., 0.), (0., 0., 1.), (0., 0., -1.)];
const OCTA_E: [(usize, usize); 12] =
    [(0, 2), (0, 3), (0, 4), (0, 5), (1, 2), (1, 3), (1, 4), (1, 5), (2, 4), (4, 3), (3, 5), (5, 2)];

fn draw_wire(
    s: &mut Canvas,
    verts: &[(f32, f32, f32)],
    edges: &[(usize, usize)],
    (ax, ay): (f32, f32),
    scale: f32,
    (cx, cy): (f32, f32),
    color: Color,
) {
    let (sx, cxr) = (libm::sinf(ax), libm::cosf(ax));
    let (sy, cyr) = (libm::sinf(ay), libm::cosf(ay));
    let mut p = [(0isize, 0isize); 8];
    for (i, &(x, y, z)) in verts.iter().enumerate() {
        // Y 軸回転 → X 軸回転 → 透視投影
        let (x1, z1) = (x * cyr + z * sy, -x * sy + z * cyr);
        let (y2, z2) = (y * cxr - z1 * sx, y * sx + z1 * cxr);
        let d = 4.0 / (z2 + 5.0);
        p[i] = ((cx + x1 * scale * d) as isize, (cy + y2 * scale * d) as isize);
    }
    for &(a, b) in edges {
        s.draw_line_thick(p[a].0, p[a].1, p[b].0, p[b].1, color);
    }
}

impl Scene for Space {
    fn name(&self) -> &'static str {
        "Starfield & wireframes"
    }
    fn draw(&mut self, s: &mut Canvas, w: usize, h: usize, t: u64) {
        s.fill_rect(0, 0, w, h, Color::new(0x04, 0x06, 0x10));
        let (cx, cy) = (w as i32 / 2, h as i32 / 2);
        for st in self.stars.iter_mut() {
            st.z -= 8;
            if st.z <= 1 {
                *st = Space::new_star(&mut self.rng, false);
            }
            let px = cx + st.x * 256 / st.z;
            let py = cy + st.y * 256 / st.z;
            if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 {
                *st = Space::new_star(&mut self.rng, false);
                continue;
            }
            let b = (255 - st.z * 255 / 1000).clamp(40, 255) as u8;
            let size = if st.z < 300 { 2 } else { 1 };
            s.fill_rect(px as isize, py as isize, size, size, Color::new(b, b, b));
        }
        let a = t as f32 / 1000.0;
        let scale = (h as f32) * 0.32;
        let c = (w as f32 / 2.0, h as f32 / 2.0);
        draw_wire(s, &CUBE_V, &CUBE_E, (a * 0.7, a), scale, c, boot_screen::ACCENT);
        draw_wire(s, &OCTA_V, &OCTA_E, (-a * 0.9, a * 1.3), scale * 0.9, c, Color::new(0x59, 0xc8, 0xf0));
    }
}

// ---------------------------------------------------------------- シーン2: プラズマ

struct Plasma {
    sin: [i32; 256],
    palette: [Color; 256],
}

impl Plasma {
    fn new() -> Self {
        let mut sin = [0; 256];
        let mut palette = [Color::BLACK; 256];
        for i in 0..256 {
            let a = i as f32 * core::f32::consts::PI * 2.0 / 256.0;
            sin[i] = (libm::sinf(a) * 127.0) as i32;
            let c = |ph: f32| ((libm::sinf(a + ph) * 0.5 + 0.5) * 255.0) as u8;
            palette[i] = Color::new(c(0.0), c(2.1), c(4.2));
        }
        Self { sin, palette }
    }
}

impl Scene for Plasma {
    fn name(&self) -> &'static str {
        "Plasma"
    }
    fn draw(&mut self, s: &mut Canvas, w: usize, h: usize, t: u64) {
        const B: usize = 4;
        let t = (t / 16) as usize;
        let sin = &self.sin;
        for by in 0..h.div_ceil(B) {
            for bx in 0..w.div_ceil(B) {
                let v = sin[(bx * 3 + t) & 255]
                    + sin[(by * 4 + t * 2) & 255]
                    + sin[((bx + by) * 2 + t * 3) & 255]
                    + sin[((sin[(bx + t) & 255] + 128) as usize + by * 5) & 255];
                let idx = ((v / 4 + 128) as usize + t) & 255;
                s.fill_rect((bx * B) as isize, (by * B) as isize, B, B, self.palette[idx]);
            }
        }
    }
}

// ---------------------------------------------------------------- シーン3: ライフゲーム

struct Life {
    cols: usize,
    rows: usize,
    cells: Vec<u8>,
    next: Vec<u8>,
    age: Vec<u8>,
    rng: Rng,
    last_step: u64,
    stale: u32,
}

const CELL: usize = 8;

impl Life {
    fn new(seed: u64) -> Self {
        Self { cols: 0, rows: 0, cells: Vec::new(), next: Vec::new(), age: Vec::new(), rng: Rng(seed), last_step: 0, stale: 0 }
    }
    fn seed(&mut self) {
        for c in self.cells.iter_mut() {
            *c = (self.rng.range(100) < 30) as u8;
        }
        self.age.fill(0);
        self.stale = 0;
    }
    fn step(&mut self) {
        let (cw, ch) = (self.cols, self.rows);
        let mut alive = 0;
        let mut changed = 0;
        for y in 0..ch {
            for x in 0..cw {
                let mut n = 0;
                for dy in [ch - 1, 0, 1] {
                    for dx in [cw - 1, 0, 1] {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        n += self.cells[((y + dy) % ch) * cw + (x + dx) % cw];
                    }
                }
                let i = y * cw + x;
                let live = matches!((self.cells[i], n), (1, 2) | (1, 3) | (0, 3));
                self.next[i] = live as u8;
                alive += live as u32;
                changed += (self.next[i] != self.cells[i]) as u32;
                self.age[i] = if live { self.age[i].saturating_add(1) } else { 0 };
            }
        }
        core::mem::swap(&mut self.cells, &mut self.next);
        // 動きがほとんどなくなったら種をまき直す
        if changed < (cw * ch / 400) as u32 || alive == 0 {
            self.stale += 1;
            if self.stale > 30 {
                self.seed();
            }
        }
    }
}

impl Scene for Life {
    fn name(&self) -> &'static str {
        "Conway's Game of Life"
    }
    fn draw(&mut self, s: &mut Canvas, w: usize, h: usize, t: u64) {
        let (cw, ch) = (w / CELL, h / CELL);
        if cw != self.cols || ch != self.rows || t < self.last_step {
            self.cols = cw;
            self.rows = ch;
            self.cells = alloc::vec![0; cw * ch];
            self.next = alloc::vec![0; cw * ch];
            self.age = alloc::vec![0; cw * ch];
            self.seed();
            self.last_step = t;
        }
        if t >= self.last_step + 80 {
            self.step();
            self.last_step = t;
        }
        s.fill_rect(0, 0, w, h, Color::new(0x08, 0x0c, 0x18));
        let young = Color::new(0xff, 0xd0, 0x60);
        let old = Color::new(0x40, 0x90, 0xf0);
        for y in 0..ch {
            for x in 0..cw {
                let i = y * cw + x;
                if self.cells[i] != 0 {
                    let c = young.lerp(old, self.age[i].min(60) * 4);
                    s.fill_rect((x * CELL) as isize, (y * CELL) as isize, CELL - 1, CELL - 1, c);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 情報バーとループ

fn cpu_brand() -> String {
    let mut s = String::new();
    if __cpuid(0x8000_0000).eax >= 0x8000_0004 {
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            let r = __cpuid(leaf);
            for v in [r.eax, r.ebx, r.ecx, r.edx] {
                for b in v.to_le_bytes() {
                    if b != 0 {
                        s.push(b as char);
                    }
                }
            }
        }
    }
    let t = s.trim();
    if t.is_empty() { String::from("unknown CPU") } else { String::from(t) }
}

const HELP: [&str; 5] = [
    "Keyboard",
    "Left / Right   previous / next scene",
    "1 - 3          select scene",
    "Space          pause / resume auto switching",
    "H              show / hide this help",
];

fn draw_help(s: &mut Canvas, w: usize) {
    let f = Font::NORMAL;
    let bw = 40 * f.width() + 40;
    let bh = HELP.len() * (f.height() + 6) + 28;
    let x = (w - bw.min(w)) as isize / 2;
    let y = 40;
    s.fill_rect(x, y, bw, bh, Color::new(0x0c, 0x10, 0x22));
    s.fill_rect(x, y, bw, 2, boot_screen::ACCENT);
    for (i, line) in HELP.iter().enumerate() {
        let c = if i == 0 { boot_screen::ACCENT } else { Color::WHITE };
        f.draw_str(s, x + 20, y + 16 + (i * (f.height() + 6)) as isize, line, c);
    }
}

fn draw_bar(s: &mut Canvas, w: usize, h: usize, scene: &str, fps: u64, cpu: &str, paused: bool, kb: bool) {
    let y = (h - BAR_H) as isize;
    s.fill_rect(0, y, w, BAR_H, Color::new(0x0c, 0x10, 0x22));
    s.fill_rect(0, y, w, 2, boot_screen::ACCENT);
    let ty = y + 12;
    let mut x = Font::NORMAL.draw_str(s, 16, ty, "rsos", boot_screen::ACCENT) + 12;
    x = Font::NORMAL.draw_str(s, x, ty, scene, Color::WHITE);
    if paused {
        x = Font::NORMAL.draw_str(s, x + 12, ty, "(paused)", boot_screen::DIM);
    }
    if kb {
        x = Font::NORMAL.draw_str(s, x + 24, ty, "press H for help", boot_screen::DIM);
    }

    let up = timer::ms() / 1000;
    let mut right = String::new();
    let _ = write!(
        right,
        "{}  |  {}x{}  |  {} fps  |  uptime {:02}:{:02}:{:02}",
        cpu,
        w,
        h,
        fps,
        up / 3600,
        up / 60 % 60,
        up % 60
    );
    let rw = Font::NORMAL.text_width(&right) as isize;
    let rx = (w as isize - rw - 16).max(x + 24);
    Font::NORMAL.draw_str(s, rx, ty, &right, boot_screen::DIM);
}

pub fn run() -> ! {
    let (w, h) = (framebuffer::width(), framebuffer::height());
    let cpu = cpu_brand();
    let seed = timer::ms() ^ 0x9e37_79b9_7f4a_7c15;
    let mut scenes: [&mut dyn Scene; 3] =
        [&mut Space::new(seed), &mut Plasma::new(), &mut Life::new(seed.rotate_left(17))];

    let mut kb = Keyboard::new();
    let n = scenes.len();
    let mut cur = 0usize;
    let mut scene_start = timer::ms();
    let mut paused = false;
    let mut help = false;

    let mut frames = 0u64;
    let mut fps = 0u64;
    let mut fps_start = timer::ms();
    loop {
        let now = timer::ms();
        if !paused && now - scene_start >= SCENE_MS {
            cur = (cur + 1) % n;
            scene_start = now;
        }
        let idx = cur;
        let t = now - scene_start;
        {
            let mut guard = framebuffer::SCREEN.lock();
            let s = guard.as_mut().unwrap();
            let scene = &mut scenes[idx];
            scene.draw(s, w, h - BAR_H, t);
            let name = scene.name();
            if help {
                draw_help(s, w);
            }
            draw_bar(s, w, h, name, fps, &cpu, paused, kb.present());
            s.present();
        }
        frames += 1;
        if now - fps_start >= 1000 {
            fps = frames * 1000 / (now - fps_start);
            frames = 0;
            fps_start = now;
        }
        // 次のフレームまで待つ（描画に時間がかかったら待たない）
        // 待っている間（1ms ごと）にキーボードを見る
        let next = now + FRAME_MS;
        while timer::ms() < next {
            unsafe { core::arch::asm!("hlt", options(nomem, nostack)) };
            while let Some(key) = kb.poll() {
                let select = |i: usize, cur: &mut usize, st: &mut u64| {
                    *cur = i % n;
                    *st = timer::ms();
                };
                match key {
                    Key::Right | Key::Char('n') => select(cur + 1, &mut cur, &mut scene_start),
                    Key::Left | Key::Char('p') => select(cur + n - 1, &mut cur, &mut scene_start),
                    Key::Char(c @ '1'..='9') => {
                        let i = c as usize - '1' as usize;
                        if i < n {
                            select(i, &mut cur, &mut scene_start);
                        }
                    }
                    Key::Space => {
                        paused = !paused;
                        scene_start = timer::ms();
                    }
                    Key::Char('h') => help = !help,
                    Key::Esc => help = false,
                    _ => {}
                }
            }
        }
    }
}
