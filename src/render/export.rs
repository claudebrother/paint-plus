//! Экспорт доски в JPG.

use super::page::{render_page, Scene};
use super::{Background, PageStyle, Sheet};
use crate::doc::file::io_text;
use crate::doc::Doc;
use std::path::Path;

/// Серый промежуток между листами, px.
const GAP: usize = 16;
/// Сколько листов помещается в одну картинку: JPEG бывает не выше 65535 px.
pub fn max_pages(sheet: Sheet) -> usize {
    (u16::MAX as usize + GAP) / (sheet.size()[1] + GAP)
}

/// Текст на языке интерфейса подставляет приложение.
#[derive(Debug)]
pub enum ExportError {
    /// Листов больше, чем влезает в одну картинку (здесь — сколько влезает).
    TooManyPages(usize),
    Io(String),
}

/// Листы `0..pages` друг под другом в одну JPG-картинку. Лист всегда светлый, для печати.
/// Качество 95 без цветовой субдискретизации, чтобы пиксельные линии не размывались.
pub fn export_jpg(path: &Path, doc: &Doc, bg: Background, pages: usize) -> Result<(), ExportError> {
    let pages = pages.max(1);
    let max = max_pages(doc.sheet);
    if pages > max {
        return Err(ExportError::TooManyPages(max));
    }
    let [page_w, page_h] = doc.sheet.size();
    let h = pages * page_h + (pages - 1) * GAP;
    let scene = Scene::plain(doc, PageStyle::new(false, bg));
    let mut rgb = vec![150u8; page_w * h * 3];
    for i in 0..pages {
        let img = render_page(i, &scene);
        let start = i * (page_h + GAP) * page_w * 3;
        for (out, c) in rgb[start..start + page_w * page_h * 3].as_chunks_mut::<3>().0.iter_mut().zip(img.pixels()) {
            *out = [c.r(), c.g(), c.b()];
        }
    }
    let file = std::fs::File::create(path).map_err(|e| ExportError::Io(io_text(&e)))?;
    let mut enc = jpeg_encoder::Encoder::new(std::io::BufWriter::new(file), 95);
    enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    enc.encode(&rgb, page_w as u16, h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| ExportError::Io(e.to_string()))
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
        export_jpg(&path, &Doc { strokes: vec![ink], ..Default::default() }, Background::Grid, 2).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "это JPEG");
        assert!(bytes.len() > 10_000);
        assert!(matches!(export_jpg(&path, &Doc::default(), Background::Grid, max_pages(Sheet::Portrait) + 1), Err(ExportError::TooManyPages(_))));
        let landscape = Doc { sheet: Sheet::Landscape, ..Default::default() };
        export_jpg(&path, &landscape, Background::Grid, 3).unwrap();
        assert!(max_pages(Sheet::Landscape) > max_pages(Sheet::Portrait), "лёжа листы ниже, их влезает больше");
    }
}
