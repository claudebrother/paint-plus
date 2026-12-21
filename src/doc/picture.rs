//! Картинки на доске: чтение, хранение, пересчёт под размер на листе.

use super::ink::{pos, P};
use eframe::egui::{Color32, ColorImage, Rect};
use image::{ExtendedColorType, ImageEncoder, ImageFormat};
use std::sync::{Arc, Mutex};

/// Предел длинной стороны: лист шириной 794 px, а больше только тратит память.
pub const MAX_SIDE: usize = 4096;

/// Чем рисуется картинка, которую не удалось прочитать из файла доски: серая шахматка 2×2.
pub const PLACEHOLDER: [Color32; 4] =
    [Color32::from_gray(200), Color32::from_gray(160), Color32::from_gray(160), Color32::from_gray(200)];

/// Содержимое картинки: пиксели для отрисовки и закодированный файл для доски.
pub struct Source {
    /// Пиксели (с умноженной альфой, как везде в egui), не больше `MAX_SIDE` по длинной стороне.
    pub pixels: ColorImage,
    /// Закодированная картинка (исходный файл или PNG) в base64: ровно то, что пишется в файл
    /// доски, поэтому автосохранение ничего не перекодирует.
    pub data: String,
    /// Последний пересчёт под размер на листе: листы перерисовываются часто, а размер меняется редко.
    scaled: Mutex<Option<Arc<ColorImage>>>,
}

impl Source {
    fn new(pixels: ColorImage, data: String) -> Self {
        Self { pixels, data, scaled: Mutex::new(None) }
    }

    /// Картинка из файла (PNG, JPEG, BMP, GIF — первый кадр, WebP).
    pub fn decode(bytes: Vec<u8>) -> Result<Self, String> {
        let (pixels, format) = decode_pixels(&bytes)?;
        // BMP не сжат, поэтому в файл доски идёт PNG; остальные форматы пишутся как есть.
        let encoded = if format == ImageFormat::Bmp { encode_png(&pixels)? } else { bytes };
        Ok(Self::new(pixels, base64_encode(&encoded)))
    }

    /// Картинка из буфера обмена: для файла доски кодируется в PNG один раз.
    pub fn from_pixels(img: &ColorImage) -> Result<Self, String> {
        let pixels = cap(img.clone());
        let data = base64_encode(&encode_png(&pixels)?);
        Ok(Self::new(pixels, data))
    }

    /// Картинка из файла доски. Если она не читается, рисуется заглушка, а данные сохраняются
    /// обратно как были: картинка не теряется, даже если эта версия её не понимает.
    pub fn from_board(data: String) -> Self {
        match base64_decode(&data).ok_or_else(String::new).and_then(|bytes| decode_pixels(&bytes)) {
            Ok((pixels, _)) => Self::new(pixels, data),
            Err(_) => Self::new(ColorImage::new([2, 2], PLACEHOLDER.to_vec()), data),
        }
    }

    /// Картинка размером `size` (кэшируется последний размер).
    pub fn scaled(&self, size: [usize; 2]) -> Arc<ColorImage> {
        let mut cache = self.scaled.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(img) = cache.as_ref().filter(|img| img.resolution() == size) {
            return img.clone();
        }
        let img = Arc::new(resize(&self.pixels, size));
        *cache = Some(img.clone());
        img
    }
}

/// Картинка на доске: где лежит и какого размера (мировые px, всегда целые числа).
/// Клонируется дёшево — пиксели общие.
#[derive(Clone)]
pub struct Picture {
    pub pos: P,
    pub size: [f32; 2],
    pub src: Arc<Source>,
}

impl Picture {
    pub fn new(pos: P, size: [f32; 2], src: Arc<Source>) -> Self {
        Self { pos: [pos[0].round(), pos[1].round()], size: [size[0].round().max(1.0), size[1].round().max(1.0)], src }
    }

    pub fn max(&self) -> P {
        [self.pos[0] + self.size[0], self.pos[1] + self.size[1]]
    }

    pub fn rect(&self) -> Rect {
        Rect::from_min_max(pos(self.pos), pos(self.max()))
    }

    pub fn contains(&self, p: P) -> bool {
        let max = self.max();
        p[0] >= self.pos[0] && p[0] < max[0] && p[1] >= self.pos[1] && p[1] < max[1]
    }
}

fn decode_pixels(bytes: &[u8]) -> Result<(ColorImage, ImageFormat), String> {
    let format = image::guess_format(bytes).map_err(|e| e.to_string())?;
    let rgba = image::load_from_memory_with_format(bytes, format).map_err(|e| e.to_string())?.into_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((cap(ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw())), format))
}

/// Уменьшает до `MAX_SIDE` по длинной стороне (меньшие не трогает).
fn cap(img: ColorImage) -> ColorImage {
    let [w, h] = img.resolution();
    let long = w.max(h);
    if long <= MAX_SIDE {
        return img;
    }
    let k = MAX_SIDE as f64 / long as f64;
    let size = [((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1)];
    resize(&img, size)
}

/// PNG без потерь (быстрое сжатие); у непрозрачных картинок — без альфа-канала.
pub(crate) fn encode_png(img: &ColorImage) -> Result<Vec<u8>, String> {
    let opaque = img.pixels().iter().all(|c| c.a() == 255);
    let (bytes, color): (Vec<u8>, _) = if opaque {
        (img.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect(), ExtendedColorType::Rgb8)
    } else {
        (img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect(), ExtendedColorType::Rgba8)
    };
    let mut out = Vec::new();
    let [w, h] = img.resolution();
    image::codecs::png::PngEncoder::new(&mut out).write_image(&bytes, w as u32, h as u32, color).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Пересчёт картинки в размер `[w, h]`, по осям отдельно: уменьшение — усреднением
/// (каждый пиксель — среднее своего прямоугольника исходника), увеличение — ближайшим
/// пикселем, как в Paint: крупные чёткие пиксели без размытия.
pub fn resize(src: &ColorImage, size: [usize; 2]) -> ColorImage {
    let [sw, sh] = src.resolution();
    let [dw, dh] = [size[0].max(1), size[1].max(1)];
    if [sw, sh] == [dw, dh] {
        return src.clone();
    }
    if sw == 0 || sh == 0 {
        return ColorImage::filled([dw, dh], Color32::TRANSPARENT);
    }
    let xs = spans(sw, dw);
    let ys = spans(sh, dh);
    let px = src.pixels();
    // Сначала по ширине (dw × sh), потом по высоте.
    let mut rows = Vec::with_capacity(dw * sh);
    for y in 0..sh {
        let line = &px[y * sw..(y + 1) * sw];
        rows.extend(xs.iter().map(|&(a, b)| average(line[a..b].iter())));
    }
    let mut out = Vec::with_capacity(dw * dh);
    for &(a, b) in &ys {
        for x in 0..dw {
            out.push(average((a..b).map(|y| &rows[y * dw + x])));
        }
    }
    ColorImage::new([dw, dh], out)
}

/// Какие пиксели исходника (с `a` по `b`, не включая) идут в каждый пиксель результата.
fn spans(src: usize, dst: usize) -> Vec<(usize, usize)> {
    (0..dst)
        .map(|u| {
            if dst >= src {
                let i = ((2 * u + 1) * src / (2 * dst)).min(src - 1); // ближайший
                (i, i + 1)
            } else {
                (u * src / dst, (u + 1) * src / dst) // свой кусок, без перекрытий
            }
        })
        .collect()
}

/// Среднее цветов (альфа уже умножена — так прозрачные края не темнеют).
fn average<'a>(colors: impl Iterator<Item = &'a Color32>) -> Color32 {
    let (mut sum, mut n) = ([0u32; 4], 0u32);
    for c in colors {
        for (s, v) in sum.iter_mut().zip(c.to_array()) {
            *s += v as u32;
        }
        n += 1;
    }
    let avg = |s: u32| ((s + n / 2) / n.max(1)) as u8;
    Color32::from_rgba_premultiplied(avg(sum[0]), avg(sum[1]), avg(sum[2]), avg(sum[3]))
}

// ---------------------------------------------------------------------------
// base64 (стандартный алфавит, с `=` в конце) — картинки внутри JSON.

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for k in 0..4 {
            out.push(if k <= chunk.len() { B64[(n >> (18 - 6 * k)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Обратная таблица: символ → 6 бит (255 — не символ base64).
const B64_INV: [u8; 256] = {
    let mut t = [255u8; 256];
    let mut i = 0;
    while i < 64 {
        t[B64[i] as usize] = i as u8;
        i += 1;
    }
    t
};

/// None — испорченная строка.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for &ch in text {
        let v = B64_INV[ch as usize];
        if v == 255 {
            return None;
        }
        acc = (acc << 6 | v as u32) & 0xFF_FFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::sample;

    fn encode(img: &ColorImage, format: ImageFormat) -> Vec<u8> {
        let rgba: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
        let buf = image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, rgba).unwrap();
        let mut out = std::io::Cursor::new(Vec::new());
        let dynamic = image::DynamicImage::ImageRgba8(buf);
        // JPEG без альфы.
        let dynamic = if format == ImageFormat::Jpeg { image::DynamicImage::ImageRgb8(dynamic.to_rgb8()) } else { dynamic };
        dynamic.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn every_supported_format_decodes() {
        let img = sample(40, 20);
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Bmp, ImageFormat::Gif, ImageFormat::WebP] {
            let src = Source::decode(encode(&img, format)).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert_eq!(src.pixels.resolution(), [40, 20], "{format:?}");
            let left = src.pixels.pixels()[5 * 40 + 3];
            assert!(left.r() > 200 && left.b() < 60, "{format:?}: слева красный, а не {left:?}");
        }
        // BMP в файл доски уходит PNG-ом, остальное — исходными байтами.
        let bmp = Source::decode(encode(&img, ImageFormat::Bmp)).unwrap();
        assert_eq!(image::guess_format(&base64_decode(&bmp.data).unwrap()).unwrap(), ImageFormat::Png);
        let jpg = encode(&img, ImageFormat::Jpeg);
        assert_eq!(base64_decode(&Source::decode(jpg.clone()).unwrap().data), Some(jpg));
    }

    #[test]
    fn not_an_image_is_an_error() {
        assert!(Source::decode(b"hello".to_vec()).is_err());
        assert!(Source::decode(Vec::new()).is_err());
        assert!(Source::from_pixels(&ColorImage::filled([0, 0], Color32::RED)).is_err());
    }

    #[test]
    fn broken_board_picture_keeps_its_data_and_shows_a_placeholder() {
        for data in ["bm90IGFuIGltYWdl", "**not base64**", ""] {
            let src = Source::from_board(data.to_owned());
            assert_eq!(src.data, data, "данные не тронуты");
            assert_eq!(src.pixels.pixels(), &PLACEHOLDER[..]);
        }
        let good = Source::from_pixels(&sample(6, 4)).unwrap();
        let again = Source::from_board(good.data.clone());
        assert_eq!(again.pixels.pixels(), good.pixels.pixels());
    }

    #[test]
    fn pasted_pixels_survive_png_round_trip() {
        let img = sample(30, 10);
        let src = Source::from_pixels(&img).unwrap();
        assert_eq!(Source::from_board(src.data.clone()).pixels.pixels(), img.pixels());
    }

    #[test]
    fn huge_images_are_capped() {
        let src = Source::from_pixels(&sample(MAX_SIDE * 2, 10)).unwrap();
        assert_eq!(src.pixels.resolution(), [MAX_SIDE, 5]);
    }

    #[test]
    fn downscale_averages_and_upscale_keeps_hard_pixels() {
        // 4×1: чёрный, белый, чёрный, белый → 2×1: два серых.
        let img = ColorImage::new([4, 1], vec![Color32::BLACK, Color32::WHITE, Color32::BLACK, Color32::WHITE]);
        let half = resize(&img, [2, 1]);
        assert!(half.pixels().iter().all(|c| (126..=128).contains(&c.r())), "{:?}", half.pixels());
        // 2×1 → 6×1: только исходные цвета, по три пикселя каждого.
        let img = ColorImage::new([2, 1], vec![Color32::BLACK, Color32::WHITE]);
        let big = resize(&img, [6, 1]);
        assert_eq!(big.pixels(), &[Color32::BLACK; 3].into_iter().chain([Color32::WHITE; 3]).collect::<Vec<_>>()[..]);
    }

    #[test]
    fn scaled_copy_is_cached_per_size() {
        let src = Source::from_pixels(&sample(20, 20)).unwrap();
        let a = src.scaled([10, 10]);
        assert!(Arc::ptr_eq(&a, &src.scaled([10, 10])));
        assert_eq!(src.scaled([5, 5]).resolution(), [5, 5]);
    }

    #[test]
    fn base64_round_trip() {
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0, 255, 128, 7, 250]] {
            let text = base64_encode(bytes);
            assert_eq!(base64_decode(&text).as_deref(), Some(bytes), "{text}");
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_decode("Zm9v!"), None, "чужой символ");
    }
}
