//! Сборка: рисует значок из логотипа (src/logo.rs) и вшивает его в Paint+.exe. Для Mac и Linux
//! кладёт рядом (в OUT_DIR) paint_plus.icns и paint_plus.png — их забирает сборка на GitHub.

#[path = "src/logo.rs"]
mod logo;

use std::path::{Path, PathBuf};

const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

fn main() {
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = out.join("paint_plus.ico");
    write_ico(&ico);
    write_icns(&out.join("paint_plus.icns"));
    std::fs::write(out.join("paint_plus.png"), png(256)).unwrap();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico.to_str().unwrap());
        res.set("ProductName", "Paint+");
        res.set("FileDescription", "Paint+");
        res.compile().expect("не удалось вшить значок в .exe");
    }
}

fn png(size: u32) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut enc = png::Encoder::new(&mut buf, size, size);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().unwrap();
    w.write_image_data(&logo::icon_rgba(size)).unwrap();
    w.finish().unwrap();
    buf
}

/// Классическая BMP-картинка для .ico (32 бита с прозрачностью) — её понимают все части
/// Windows, включая Проводник и старые диалоги.
fn bmp(size: u32) -> Vec<u8> {
    let rgba = logo::icon_rgba(size);
    let mask_row = size.div_ceil(32) * 4; // маска AND: 1 бит на пиксель, строки по 4 байта
    let mut out = Vec::new();
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    le32(&mut out, 40); // BITMAPINFOHEADER
    le32(&mut out, size);
    le32(&mut out, size * 2); // высота ×2: картинка + маска
    le16(&mut out, 1);
    le16(&mut out, 32);
    le32(&mut out, 0); // без сжатия
    le32(&mut out, size * size * 4 + mask_row * size);
    for _ in 0..4 {
        le32(&mut out, 0);
    }
    for y in (0..size).rev() {
        // строки снизу вверх, порядок BGRA
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    for y in (0..size).rev() {
        let mut row = vec![0u8; mask_row as usize];
        for x in 0..size {
            if rgba[((y * size + x) * 4 + 3) as usize] == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&row);
    }
    out
}

/// Файл .ico: маленькие размеры — BMP, 256 px — PNG (так делает сама Windows).
fn write_ico(path: &Path) {
    let images: Vec<(u32, Vec<u8>)> = SIZES.iter().map(|&s| (s, if s >= 256 { png(s) } else { bmp(s) })).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in &images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in &images {
        out.extend_from_slice(data);
    }
    std::fs::write(path, out).unwrap();
}

/// Значок Mac (.icns): PNG 16…1024 px в типах, которые понимает macOS 11+.
fn write_icns(path: &Path) {
    let entries: [(&[u8; 4], u32); 10] = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
    ];
    let mut body = Vec::new();
    for (kind, size) in entries {
        let data = png(size);
        body.extend_from_slice(kind);
        body.extend_from_slice(&(data.len() as u32 + 8).to_be_bytes());
        body.extend_from_slice(&data);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&body);
    std::fs::write(path, out).unwrap();
}
