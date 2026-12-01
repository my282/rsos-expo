//! ビルドスクリプト: 団体ロゴ（../images/rist.png、gitignore で非公開）があれば、
//! 濃さ (0〜255) の配列に変換してカーネルに埋め込む。なければロゴなしでビルドする。
//! 変換には ImageMagick (`magick`) を使う。

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const SRC: &str = "../images/rist.png";
/// 埋め込む高さ（ピクセル）。起動画面用と情報バー用
const SIZES: [(&str, u32); 2] = [("LOGO_LARGE", 96), ("LOGO_SMALL", 22)];

fn main() {
    println!("cargo:rerun-if-changed={SRC}");
    // ファイルを置き直しても更新日時が古いと検知されないので、ディレクトリも見る
    println!("cargo:rerun-if-changed=../images");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut code = String::new();
    for (name, h) in SIZES {
        match convert(&out, name, h) {
            Some((w, h, file)) => code += &format!(
                "pub const {name}: Option<crate::logo::Logo> = Some(crate::logo::Logo {{ width: {w}, height: {h}, alpha: include_bytes!({file:?}) }});\n"
            ),
            None => code += &format!("pub const {name}: Option<crate::logo::Logo> = None;\n"),
        }
    }
    fs::write(out.join("logo_data.rs"), code).unwrap();
}

/// 白背景に黒の線 → 線の濃さ (0〜255) のグレースケールに変換し、PGM から生データを取り出す
fn convert(out: &PathBuf, name: &str, height: u32) -> Option<(u32, u32, PathBuf)> {
    if !PathBuf::from(SRC).exists() {
        return None;
    }
    let pgm = out.join(format!("{name}.pgm"));
    let ok = Command::new("magick")
        .args([SRC, "-background", "white", "-alpha", "remove", "-colorspace", "gray", "-negate"])
        .args(["-trim", "+repage", "-resize", &format!("x{height}"), "-depth", "8"])
        .arg(&pgm)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        println!("cargo:warning=logo conversion failed (is ImageMagick installed?); building without logo");
        return None;
    }
    let data = fs::read(&pgm).ok()?;
    // PGM (P5) のヘッダ: "P5\n<w> <h>\n<max>\n" に続いて w*h バイト
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 {
        while data[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while !data[i].is_ascii_whitespace() {
            i += 1;
        }
        fields.push(String::from_utf8_lossy(&data[start..i]).to_string());
    }
    i += 1;
    let (w, h): (u32, u32) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
    let raw = out.join(format!("{name}.raw"));
    fs::write(&raw, &data[i..i + (w * h) as usize]).ok()?;
    Some((w, h, raw))
}
