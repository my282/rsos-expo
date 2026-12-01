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

/// 頂点と辺の線画を回転・透視投影して描く。色は手前ほど明るくする。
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
    let p: Vec<(isize, isize, f32)> = verts
        .iter()
        .map(|&(x, y, z)| {
            // Y 軸回転 → X 軸回転 → 透視投影
            let (x1, z1) = (x * cyr + z * sy, -x * sy + z * cyr);
            let (y2, z2) = (y * cxr - z1 * sx, y * sx + z1 * cxr);
            let d = 4.0 / (z2 + 5.0);
            ((cx + x1 * scale * d) as isize, (cy + y2 * scale * d) as isize, z2)
        })
        .collect();
    let dark = Color::new(0x04, 0x06, 0x10);
    for &(a, b) in edges {
        // 奥（z が大きい）ほど背景に近い色にする
        let z = (p[a].2 + p[b].2) * 0.5;
        let t = ((z + 1.2) / 2.4 * 170.0).clamp(0.0, 170.0) as u8;
        s.draw_line_thick(p[a].0, p[a].1, p[b].0, p[b].1, color.lerp(dark, t));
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

// ---------------------------------------------------------------- シーン2: 幾何学模様

/// スピログラフ（内サイクロイド）とリサージュ曲線を、少しずつ描いていく
struct Curves {
    pattern: usize,
    points: Vec<(f32, f32)>,
    started: u64,
}

const DRAW_MS: u64 = 9_000; // 1枚を描き終えるまで
const HOLD_MS: u64 = 3_000; // 描き終えてから次の模様まで
const CURVE_POINTS: usize = 2400;

impl Curves {
    fn new() -> Self {
        let mut c = Self { pattern: 0, points: Vec::new(), started: 0 };
        c.build();
        c
    }

    /// 模様の点列を作る（-1〜1 の範囲）
    fn build(&mut self) {
        use core::f32::consts::PI;
        // (種類, a, b, c): スピログラフは R=a, r=b, d=c、リサージュは周波数 a:b と位相 c
        const PATTERNS: [(u8, f32, f32, f32); 6] = [
            (0, 5.0, 3.0, 2.2),
            (1, 3.0, 4.0, 0.5),
            (0, 7.0, 4.0, 3.0),
            (1, 5.0, 6.0, 0.25),
            (0, 9.0, 5.0, 2.0),
            (1, 7.0, 8.0, 0.75),
        ];
        let (kind, a, b, c) = PATTERNS[self.pattern % PATTERNS.len()];
        self.points.clear();
        for i in 0..=CURVE_POINTS {
            let u = i as f32 / CURVE_POINTS as f32;
            let p = if kind == 0 {
                // 内サイクロイド: 閉じるまでに b 周（a, b は互いに素）
                let t = u * 2.0 * PI * b;
                let k = (a - b) / b;
                let x = (a - b) * libm::cosf(t) + c * libm::cosf(k * t);
                let y = (a - b) * libm::sinf(t) - c * libm::sinf(k * t);
                let m = a - b + c;
                (x / m, y / m)
            } else {
                let t = u * 2.0 * PI;
                (libm::sinf(a * t + c * PI), libm::sinf(b * t))
            };
            self.points.push(p);
        }
    }
}

impl Scene for Curves {
    fn name(&self) -> &'static str {
        "Spirograph & Lissajous curves"
    }
    fn draw(&mut self, s: &mut Canvas, w: usize, h: usize, t: u64) {
        if t < self.started || t >= self.started + DRAW_MS + HOLD_MS {
            if t >= self.started + DRAW_MS + HOLD_MS {
                self.pattern += 1;
                self.build();
            }
            self.started = t;
        }
        let local = t - self.started;
        s.fill_rect(0, 0, w, h, Color::new(0x04, 0x06, 0x10));
        let n = self.points.len();
        let shown = ((n as u64 * local.min(DRAW_MS)) / DRAW_MS) as usize;
        let r = (h.min(w) as f32) * 0.42;
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let to_screen = |p: (f32, f32)| ((cx + p.0 * r) as isize, (cy + p.1 * r) as isize);
        // オレンジ → 明るいクリーム色 → 水色（2色を直接混ぜると途中がくすむので、明るい色を経由する）
        let c0 = boot_screen::ACCENT;
        let mid = Color::new(0xf4, 0xe8, 0xc8);
        let c1 = Color::new(0x59, 0xc8, 0xf0);
        for i in 1..shown.min(n) {
            let (x0, y0) = to_screen(self.points[i - 1]);
            let (x1, y1) = to_screen(self.points[i]);
            let u = i * 510 / n;
            let c = if u < 255 { c0.lerp(mid, u as u8) } else { mid.lerp(c1, (u - 255).min(255) as u8) };
            s.draw_line_thick(x0, y0, x1, y1, c);
        }
        // 描いている先端に小さな光の点
        if shown > 0 && shown < n {
            let (x, y) = to_screen(self.points[shown]);
            s.fill_circle(x as f32, y as f32, 4.0, Color::WHITE);
        }
    }
}

// ---------------------------------------------------------------- シーン3: いろいろな立体

struct Mesh {
    name: &'static str,
    verts: Vec<(f32, f32, f32)>,
    edges: Vec<(usize, usize)>,
    color: Color,
}

/// 正二十面体
fn icosahedron() -> Mesh {
    let g = (1.0 + libm::sqrtf(5.0)) / 2.0;
    let n = libm::sqrtf(1.0 + g * g);
    let raw = [
        (-1., g, 0.), (1., g, 0.), (-1., -g, 0.), (1., -g, 0.),
        (0., -1., g), (0., 1., g), (0., -1., -g), (0., 1., -g),
        (g, 0., -1.), (g, 0., 1.), (-g, 0., -1.), (-g, 0., 1.),
    ];
    let verts: Vec<_> = raw.iter().map(|&(x, y, z): &(f32, f32, f32)| (x / n * 1.3, y / n * 1.3, z / n * 1.3)).collect();
    // 辺の長さが 2 の組を辺にする
    let mut edges = Vec::new();
    for i in 0..12 {
        for j in i + 1..12 {
            let (a, b) = (raw[i], raw[j]);
            let d = (a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1) + (a.2 - b.2) * (a.2 - b.2);
            if libm::fabsf(d - 4.0) < 0.01 {
                edges.push((i, j));
            }
        }
    }
    Mesh { name: "icosahedron", verts, edges, color: Color::new(0x59, 0xc8, 0xf0) }
}

/// トーラス（ドーナツ形）
fn torus() -> Mesh {
    use core::f32::consts::PI;
    let (nu, nv) = (24, 12);
    let (big, small) = (1.0, 0.42);
    let mut verts = Vec::new();
    let mut edges = Vec::new();
    for i in 0..nu {
        let u = i as f32 * 2.0 * PI / nu as f32;
        for j in 0..nv {
            let v = j as f32 * 2.0 * PI / nv as f32;
            let r = big + small * libm::cosf(v);
            verts.push((r * libm::cosf(u), small * libm::sinf(v), r * libm::sinf(u)));
            let k = i * nv + j;
            edges.push((k, i * nv + (j + 1) % nv));
            edges.push((k, ((i + 1) % nu) * nv + j));
        }
    }
    Mesh { name: "torus", verts, edges, color: boot_screen::ACCENT }
}

/// 地球儀のような球（緯線と経線）
fn globe() -> Mesh {
    use core::f32::consts::PI;
    let (nlat, nlon) = (8, 18);
    let mut verts = Vec::new();
    let mut edges = Vec::new();
    for i in 1..nlat {
        let lat = PI * i as f32 / nlat as f32 - PI / 2.0;
        for j in 0..nlon {
            let lon = j as f32 * 2.0 * PI / nlon as f32;
            verts.push((libm::cosf(lat) * libm::cosf(lon) * 1.2, libm::sinf(lat) * 1.2, libm::cosf(lat) * libm::sinf(lon) * 1.2));
            let k = (i - 1) * nlon + j;
            edges.push((k, (i - 1) * nlon + (j + 1) % nlon));
            if i + 1 < nlat {
                edges.push((k, i * nlon + j));
            }
        }
    }
    // 北極・南極
    let north = verts.len();
    verts.push((0.0, 1.2, 0.0));
    let south = verts.len();
    verts.push((0.0, -1.2, 0.0));
    for j in 0..nlon {
        edges.push((south, j));
        edges.push((north, (nlat - 2) * nlon + j));
    }
    Mesh { name: "globe", verts, edges, color: Color::new(0x7c, 0xe0, 0x9a) }
}

struct Solids {
    meshes: Vec<Mesh>,
}

const SOLID_MS: u64 = 6_700;

impl Scene for Solids {
    fn name(&self) -> &'static str {
        "Rotating solids"
    }
    fn draw(&mut self, s: &mut Canvas, w: usize, h: usize, t: u64) {
        s.fill_rect(0, 0, w, h, Color::new(0x04, 0x06, 0x10));
        let m = &self.meshes[((t / SOLID_MS) as usize) % self.meshes.len()];
        let local = t % SOLID_MS;
        // 切り替わりの前後 0.5 秒で拡大・縮小する
        let grow = (local.min(SOLID_MS - local).min(500) as f32) / 500.0;
        let a = t as f32 / 1000.0;
        let scale = (h as f32) * 0.36 * grow;
        let c = (w as f32 / 2.0, h as f32 / 2.0);
        draw_wire(s, &m.verts, &m.edges, (0.35 + libm::sinf(a * 0.3) * 0.25, a * 0.6), scale, c, m.color);
        let f = Font::LARGE;
        let tw = f.text_width(m.name) as isize;
        f.draw_str(s, (w as isize - tw) / 2, h as isize - 48, m.name, boot_screen::DIM);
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

const HELP: [&str; 6] = [
    "Keyboard",
    "Left / Right   previous / next scene",
    "1 - 3          select scene",
    "Space          pause / resume auto switching",
    "R              reboot now",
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

fn draw_bar(s: &mut Canvas, w: usize, h: usize, scene: &str, fps: u64, cpu: &str, paused: bool, kb: &Keyboard, reboot_in: Option<u64>) {
    let y = (h - BAR_H) as isize;
    s.fill_rect(0, y, w, BAR_H, Color::new(0x0c, 0x10, 0x22));
    s.fill_rect(0, y, w, 2, boot_screen::ACCENT);
    let ty = y + 12;
    let mut x = 16;
    // 団体ロゴ（あれば）を左端に
    if let Some(l) = crate::logo::LOGO_SMALL {
        l.draw(s, x, y + 2 + (BAR_H as isize - 2 - l.height as isize) / 2, Color::new(0xe8, 0xec, 0xf4));
        x += l.width as isize + 16;
        s.fill_rect(x, y + 10, 1, BAR_H - 18, Color::new(0x30, 0x3c, 0x60));
        x += 16;
    }
    x = Font::NORMAL.draw_str(s, x, ty, "rsos", boot_screen::ACCENT) + 12;
    x = Font::NORMAL.draw_str(s, x, ty, scene, Color::WHITE);
    if paused {
        x = Font::NORMAL.draw_str(s, x + 12, ty, "(paused)", boot_screen::DIM);
    }
    // キーを一度でも受け取ったときだけ操作のヒントを出す（展示機ではキーボードが効かないので、押しても反応しない案内を出さない）
    if kb.bytes > 0 {
        x = Font::NORMAL.draw_str(s, x + 24, ty, "press H for help", boot_screen::DIM);
    }
    // キーボードの診断（実機確認用）: 受け取ったバイト数と最後のバイト
    if option_env!("RSOS_KBD_DEBUG").is_some() {
        let mut d = String::new();
        let _ = write!(
            d,
            "kbd {} cfg {:02x?}->{:02x?} n={} last {:02x?}",
            if kb.present() { "ok" } else { "none" },
            kb.config_before,
            kb.config_after,
            kb.bytes,
            kb.last
        );
        x = Font::NORMAL.draw_str(s, x + 24, ty, &d, boot_screen::OK);
        // 2行目（バーの上）: コントローラ・ポートのテスト結果とキーボードの応答
        let mut d2 = String::new();
        let _ = write!(
            d2,
            "ctrl test {:02x?} (55=ok)  port test {:02x?} (00=ok)  kbd reset {:02x?} (fa,aa=ok)  enable ack {:02x?} (fa=ok)",
            kb.self_test, kb.port_test, kb.reset_resp, kb.enable_ack
        );
        let fh = Font::NORMAL.height() as isize;
        s.fill_rect(0, y - fh - 8, w, fh as usize + 8, Color::new(0x0c, 0x10, 0x22));
        Font::NORMAL.draw_str(s, 16, y - fh - 4, &d2, boot_screen::OK);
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
    if let Some(r) = reboot_in {
        let _ = write!(right, "  |  reboot in {}:{:02}", r / 60, r % 60);
    }
    let rw = Font::NORMAL.text_width(&right) as isize;
    let rx = (w as isize - rw - 16).max(x + 24);
    Font::NORMAL.draw_str(s, rx, ty, &right, boot_screen::DIM);
}

/// 「Restarting...」と出してから再起動する
fn restart_screen(w: usize, h: usize) -> ! {
    {
        let mut guard = framebuffer::SCREEN.lock();
        let s = guard.as_mut().unwrap();
        s.fill_rect(0, 0, w, h, Color::new(0x04, 0x06, 0x10));
        let f = Font::LARGE;
        let msg = "Restarting...";
        f.draw_str(s, (w - f.text_width(msg)) as isize / 2, (h / 2) as isize - 12, msg, Color::WHITE);
        s.present();
    }
    timer::sleep_ms(1500);
    crate::reboot::reboot();
}

pub fn run() -> ! {
    let (w, h) = (framebuffer::width(), framebuffer::height());
    let cpu = cpu_brand();
    let seed = timer::ms() ^ 0x9e37_79b9_7f4a_7c15;
    let mut scenes: [&mut dyn Scene; 3] =
        [&mut Space::new(seed), &mut Curves::new(), &mut Solids { meshes: alloc::vec![icosahedron(), torus(), globe()] }];

    let mut kb = Keyboard::new();
    let n = scenes.len();
    let mut cur = 0usize;
    let mut scene_start = timer::ms();
    let mut paused = false;
    let mut help = false;

    // 自動再起動の時刻（起動からのミリ秒）
    let reboot_at = match crate::reboot::interval_secs() {
        0 => None,
        s => Some(s * 1000),
    };

    let mut frames = 0u64;
    let mut fps = 0u64;
    let mut fps_start = timer::ms();
    loop {
        let now = timer::ms();
        if reboot_at.is_some_and(|at| now >= at) {
            restart_screen(w, h);
        }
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
            let reboot_in = reboot_at.map(|at| at.saturating_sub(now).div_ceil(1000));
            draw_bar(s, w, h, name, fps, &cpu, paused, &kb, reboot_in);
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
                    Key::Char('r') => restart_screen(w, h),
                    Key::Esc => help = false,
                    _ => {}
                }
            }
        }
    }
}
