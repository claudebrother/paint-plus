//! Экспорт доски в JPG.

use super::page::{render_page, Scene};
use super::{Background, PageStyle, PAGE_H, PAGE_W};
use crate::doc::file::io_text;
use crate::doc::Doc;
use std::path::Path;

/// Серый промежуток между листами, px.
const GAP: usize = 16;
/// Сколько листов помещается в одну картинку: JPEG бывает не выше 65535 px.
pub const MAX_PAGES: usize = (u16::MAX as usize + GAP) / (PAGE_H + GAP);

/// Текст на языке интерфейса подставляет приложение.
#[derive(Debug)]
pub enum ExportError {
    /// Листов больше `MAX_PAGES`.
    TooManyPages,
    Io(String),
}

/// Листы `0..pages` друг под другом в одну JPG-картинку. Лист всегда светлый, для печати.
/// Качество 95 без цветовой субдискретизации, чтобы пиксельные линии не размывались.
pub fn export_jpg(path: &Path, doc: &Doc, bg: Background, pages: usize) -> Result<(), ExportError> {
    let pages = pages.max(1);
    if pages > MAX_PAGES {
        return Err(ExportError::TooManyPages);
    }
    let h = pages * PAGE_H + (pages - 1) * GAP;
    let scene = Scene::plain(doc, PageStyle::new(false, bg));
    let mut rgb = vec![150u8; PAGE_W * h * 3];
    for i in 0..pages {
        let img = render_page(i, &scene);
        let start = i * (PAGE_H + GAP) * PAGE_W * 3;
        for (out, c) in rgb[start..start + PAGE_W * PAGE_H * 3].as_chunks_mut::<3>().0.iter_mut().zip(img.pixels()) {
            *out = [c.r(), c.g(), c.b()];
        }
    }
    let file = std::fs::File::create(path).map_err(|e| ExportError::Io(io_text(&e)))?;
    let mut enc = jpeg_encoder::Encoder::new(std::io::BufWriter::new(file), 95);
    enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    enc.encode(&rgb, PAGE_W as u16, h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| ExportError::Io(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Ink;
    use crate::testkit::TempDir;
    use eframe::egui::Color32;
    use std::sync::Arc;

    #[test]
    fn export_jpg_writes_real_jpeg() {
        let dir = TempDir::new("export");
        let ink = Arc::new(Ink::new(vec![[100.0, 100.0], [300.0, 140.0]], Color32::from_rgb(237, 28, 36), 3.0));
        let path = dir.join("board.jpg");
        export_jpg(&path, &Doc { strokes: vec![ink], pictures: Vec::new() }, Background::Grid, 2).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "это JPEG");
        assert!(bytes.len() > 10_000);
        assert!(matches!(export_jpg(&path, &Doc::default(), Background::Grid, MAX_PAGES + 1), Err(ExportError::TooManyPages)));
    }
}
