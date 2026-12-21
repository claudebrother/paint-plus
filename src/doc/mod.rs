//! Документ: штрихи и картинки, выделение, история отмены, файл доски.

pub mod file;
pub mod history;
pub mod ink;
pub mod picture;
pub mod scribble;
pub mod select;

pub use ink::{Ink, P};
pub use picture::{Picture, Source};

use eframe::egui::{Color32, Rect};
use crate::render::Sheet;
use std::collections::HashMap;
use std::sync::Arc;

/// Обратный цвет (большой квадрат палитры): чёрный на светлом листе, белый на тёмном.
/// Это метка, а не чёрный: хранится как `[0, 0, 0, 0]`, у обычных цветов альфа 255.
/// См. `PageStyle::ink`.
pub const INK_BW: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 0);

/// Дальше этого (мировые px, по модулю) записей не бывает: ≈ 860 листов вниз. Координаты
/// из испорченного файла прижимаются сюда, чтобы счёт листов не переполнялся.
pub const LIMIT: f32 = 1_000_000.0;

/// Хранимый цвет: обратный или непрозрачный (полупрозрачных чернил не бывает).
pub fn normalize_color(c: Color32) -> Color32 {
    if c == INK_BW { c } else { Color32::from_rgb(c.r(), c.g(), c.b()) }
}

/// Точка из файла: без бесконечностей и не дальше `LIMIT`.
pub fn sane_point(p: P) -> Option<P> {
    (p[0].is_finite() && p[1].is_finite()).then(|| [p[0].clamp(-LIMIT, LIMIT), p[1].clamp(-LIMIT, LIMIT)])
}

/// Всё содержимое доски. Клонируется дёшево (общие `Arc`), на этом держится история отмены.
/// Картинки лежат под штрихами; чем дальше в списке, тем выше.
#[derive(Clone, Default)]
pub struct Doc {
    pub strokes: Vec<Arc<Ink>>,
    pub pictures: Vec<Picture>,
    /// Формат листов. Меняется вместе с записями, поэтому тоже в истории отмены.
    pub sheet: Sheet,
}

impl Doc {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.pictures.is_empty()
    }

    /// Нижний край записей и картинок (в мировых координатах).
    pub fn bottom(&self) -> f32 {
        let strokes = self.strokes.iter().map(|s| s.max[1]);
        let pictures = self.pictures.iter().map(|p| p.max()[1]);
        strokes.chain(pictures).fold(0.0, f32::max)
    }
}

/// Где две версии доски выглядят по-разному: общая рамка штрихов и картинок, которые есть
/// только в одной из них. Порядок не сравнивается: в программе он никогда не меняется
/// (новое добавляется наверх, удаление и перенос сохраняют порядок).
pub fn changed_area(a: &Doc, b: &Doc) -> Option<Rect> {
    let mut area: Option<Rect> = None;
    let mut add = |r: Rect| area = Some(area.map_or(r, |a| a.union(r)));

    let mut strokes: HashMap<*const Ink, i32> = HashMap::new();
    for s in &a.strokes {
        *strokes.entry(Arc::as_ptr(s)).or_default() += 1;
    }
    for s in &b.strokes {
        *strokes.entry(Arc::as_ptr(s)).or_default() -= 1;
    }
    for s in a.strokes.iter().chain(&b.strokes) {
        if strokes[&Arc::as_ptr(s)] != 0 {
            add(s.rect());
        }
    }

    let key = |p: &Picture| (Arc::as_ptr(&p.src), p.pos.map(f32::to_bits), p.size.map(f32::to_bits));
    let mut pictures: HashMap<_, i32> = HashMap::new();
    for p in &a.pictures {
        *pictures.entry(key(p)).or_default() += 1;
    }
    for p in &b.pictures {
        *pictures.entry(key(p)).or_default() -= 1;
    }
    for p in a.pictures.iter().chain(&b.pictures) {
        if pictures[&key(p)] != 0 {
            add(p.rect());
        }
    }
    area
}

/// Часть доски (например, выделение): номера штрихов и картинок по возрастанию.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Items {
    pub strokes: Vec<usize>,
    pub pictures: Vec<usize>,
}

impl Items {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty() && self.pictures.is_empty()
    }

    pub fn has_stroke(&self, i: usize) -> bool {
        self.strokes.binary_search(&i).is_ok()
    }

    pub fn has_picture(&self, i: usize) -> bool {
        self.pictures.binary_search(&i).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::sample;

    #[test]
    fn changed_area_covers_only_what_differs() {
        let ink = |x: f32| Arc::new(Ink::new(vec![[x, 10.0], [x + 10.0, 20.0]], Color32::BLACK, 2.0));
        let (a, b, c) = (ink(0.0), ink(100.0), ink(300.0));
        let src = Arc::new(Source::from_pixels(&sample(4, 4)).unwrap());
        let pic = Picture::new([500.0, 0.0], [4.0, 4.0], src.clone());
        let old = Doc { strokes: vec![a.clone(), b.clone()], pictures: vec![pic.clone()], ..Default::default() };
        assert_eq!(changed_area(&old, &old.clone()), None);
        // Убрали b, добавили c: меняется рамка b ∪ c, но не a.
        let new = Doc { strokes: vec![a.clone(), c.clone()], pictures: vec![pic.clone()], ..Default::default() };
        assert_eq!(changed_area(&old, &new), Some(b.rect().union(c.rect())));
        // Та же картинка, сдвинутая на пиксель, — это изменение.
        let moved = Doc { pictures: vec![Picture::new([501.0, 0.0], [4.0, 4.0], src)], ..old.clone() };
        assert_eq!(changed_area(&old, &moved), Some(pic.rect().union(moved.pictures[0].rect())));
        // Копия того же штриха поверх — тоже (считаются повторы).
        let twice = Doc { strokes: vec![a.clone(), b.clone(), a.clone()], ..old.clone() };
        assert_eq!(changed_area(&old, &twice), Some(a.rect()));
    }

    #[test]
    fn colors_and_points_from_files_are_tamed() {
        assert_eq!(normalize_color(INK_BW), INK_BW);
        assert_eq!(normalize_color(Color32::from_rgba_premultiplied(10, 20, 30, 40)), Color32::from_rgb(10, 20, 30));
        assert_eq!(sane_point([f32::NAN, 1.0]), None);
        assert_eq!(sane_point([f32::INFINITY, 1.0]), None);
        assert_eq!(sane_point([1e30, -1e30]), Some([LIMIT, -LIMIT]));
        assert_eq!(sane_point([3.5, 4.0]), Some([3.5, 4.0]));
    }
}
