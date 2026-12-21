//! Пиксельная отрисовка: каждый лист — картинка, кисть ставит пиксели без сглаживания.
//! «На ходу» и при перерисовке рисуют одни и те же функции, поэтому после отпускания мыши
//! штрих не меняется ни на пиксель. Слои листа снизу вверх: бумага с разлиновкой, картинки, штрихи.

pub mod brush;
pub mod cache;
pub mod export;
pub mod page;

use crate::doc::{INK_BW, P};
use eframe::egui::{Color32, Rect};
use serde::{Deserialize, Serialize};

/// Промежуток между листами (в пикселях листа).
pub const PAGE_GAP: f32 = 32.0;
/// Больше листов не бывает (см. `doc::LIMIT`).
pub const MAX_PAGES: usize = 1000;
/// Размер листа A4 стоя — для тестов, где формат не важен.
#[cfg(test)]
pub const PAGE_W: usize = 794;
#[cfg(test)]
pub const PAGE_H: usize = 1123;

/// Формат листов доски, в порядке переключения. Все листы доски одного формата.
#[derive(PartialEq, Eq, Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub enum Sheet {
    /// A4 стоя (при 96 точках на дюйм, как страница в Word).
    #[default]
    Portrait,
    /// A4 лёжа: доска.
    Landscape,
    /// Квадрат шириной A4.
    Square,
}

impl Sheet {
    pub const ALL: [Self; 3] = [Self::Portrait, Self::Landscape, Self::Square];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    /// Ширина и высота в пикселях листа.
    pub const fn size(self) -> [usize; 2] {
        match self {
            Self::Portrait => [794, 1123],
            Self::Landscape => [1123, 794],
            Self::Square => [794, 794],
        }
    }

    pub fn w(self) -> f32 {
        self.size()[0] as f32
    }

    pub fn h(self) -> f32 {
        self.size()[1] as f32
    }

    /// От верха листа до верха следующего.
    pub fn stride(self) -> f32 {
        self.h() + PAGE_GAP
    }

    pub fn top(self, i: usize) -> f32 {
        i as f32 * self.stride()
    }

    /// На каком листе точка (None — мимо листов: поля или промежуток).
    pub fn at(self, p: P) -> Option<usize> {
        if p[0] < 0.0 || p[0] >= self.w() || p[1] < 0.0 {
            return None;
        }
        let i = self.index_at(p[1]);
        (p[1] - self.top(i) < self.h()).then_some(i)
    }

    /// Номер листа по высоте (промежуток относится к листу выше).
    pub fn index_at(self, y: f32) -> usize {
        ((y.max(0.0) / self.stride()) as usize).min(MAX_PAGES - 1)
    }

    /// Высота всех `pages` листов с промежутками.
    pub fn height(self, pages: usize) -> f32 {
        pages as f32 * self.stride() - PAGE_GAP
    }

    /// Мировой прямоугольник листа `i`.
    pub fn rect(self, i: usize) -> Rect {
        Rect::from_min_size(eframe::egui::Pos2::new(0.0, self.top(i)), eframe::egui::Vec2::new(self.w(), self.h()))
    }
}

/// Разлиновка листа, в порядке переключения.
#[derive(PartialEq, Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Background {
    Grid,
    Lines,
    Dots,
    Plain,
}

impl Background {
    pub const ALL: [Self; 4] = [Self::Grid, Self::Lines, Self::Dots, Self::Plain];

    pub fn index(self) -> usize {
        self as usize
    }

    /// Следующая по кругу.
    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }
}

/// Как выглядит лист: бумага, разлиновка и цвет листа.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageStyle {
    pub paper: Color32,
    pub grid: Color32,
    pub bg: Background,
    pub dark: bool,
}

impl PageStyle {
    pub fn new(dark: bool, bg: Background) -> Self {
        let (paper, grid) = if dark {
            (Color32::from_rgb(18, 18, 18), Color32::from_rgb(46, 46, 46))
        } else {
            (Color32::WHITE, Color32::from_rgb(214, 224, 236))
        };
        Self { paper, grid, bg, dark }
    }

    /// Цвет чернил на листе. С цветом листа меняется только обратный (`INK_BW`):
    /// чёрный на светлом, белый на тёмном. Остальные цвета не меняются.
    pub fn ink(&self, c: Color32) -> Color32 {
        if c == INK_BW {
            if self.dark { Color32::WHITE } else { Color32::BLACK }
        } else {
            Color32::from_rgb(c.r(), c.g(), c.b())
        }
    }

    /// Бледный вариант: так показаны штрихи, которые сотрутся зачёркиванием.
    pub fn faded(&self, c: Color32) -> Color32 {
        let p = self.paper;
        let mix = |a: u8, b: u8| (a as f32 * 0.25 + b as f32 * 0.75) as u8;
        Color32::from_rgb(mix(c.r(), p.r()), mix(c.g(), p.g()), mix(c.b(), p.b()))
    }
}

/// Прямоугольник пикселей картинки: `x0..x1` × `y0..y1` (правый и нижний край не включены).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixRect {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

impl PixRect {
    pub fn full([w, h]: [usize; 2]) -> Self {
        Self { x0: 0, y0: 0, x1: w, y1: h }
    }

    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub fn union(self, o: Self) -> Self {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Self { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    pub fn merge(a: Option<Self>, b: Option<Self>) -> Option<Self> {
        match (a, b) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, None) => a,
            (None, b) => b,
        }
    }

    /// Пиксели, которых касается мировой прямоугольник `r` на картинке размером `size`
    /// с левым верхним пикселем в мировой точке `origin`. None — не касается.
    pub fn covering(r: Rect, origin: P, size: [usize; 2]) -> Option<Self> {
        let clamp = |v: f32, max: usize| v.clamp(0.0, max as f32) as usize;
        let p = Self {
            x0: clamp((r.min.x - origin[0]).floor(), size[0]),
            y0: clamp((r.min.y - origin[1]).floor(), size[1]),
            x1: clamp((r.max.x - origin[0]).ceil(), size[0]),
            y1: clamp((r.max.y - origin[1]).ceil(), size[1]),
        };
        (!p.is_empty()).then_some(p)
    }

    pub fn size(&self) -> [usize; 2] {
        [self.x1 - self.x0, self.y1 - self.y0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_lookup() {
        for sheet in Sheet::ALL {
            let [w, h] = sheet.size().map(|v| v as f32);
            assert_eq!(sheet.at([10.0, 10.0]), Some(0));
            assert_eq!(sheet.at([10.0, h + 5.0]), None, "промежуток");
            assert_eq!(sheet.at([10.0, sheet.stride() + 5.0]), Some(1));
            assert_eq!(sheet.at([-1.0, 10.0]), None);
            assert_eq!(sheet.at([w + 1.0, 10.0]), None);
            assert_eq!(sheet.index_at(f32::MAX), MAX_PAGES - 1, "не переполняется");
        }
        assert_eq!(Sheet::Portrait.size(), [PAGE_W, PAGE_H]);
        assert_eq!(Sheet::Portrait.next().next().next(), Sheet::Portrait);
    }

    #[test]
    fn ruling_cycles_in_order() {
        let mut bg = Background::Grid;
        for expected in [Background::Lines, Background::Dots, Background::Plain, Background::Grid] {
            bg = bg.next();
            assert_eq!(bg, expected);
        }
    }

    #[test]
    fn only_the_inverse_color_follows_the_page_theme() {
        let colors = [Color32::BLACK, Color32::WHITE, Color32::from_gray(20), Color32::from_rgb(237, 28, 36), Color32::from_gray(127)];
        for dark in [false, true] {
            let style = PageStyle::new(dark, Background::Grid);
            assert_eq!(style.ink(INK_BW), if dark { Color32::WHITE } else { Color32::BLACK });
            for c in colors {
                assert_eq!(style.ink(c), c, "{c:?} не меняется (тёмный лист: {dark})");
            }
        }
        assert_ne!(PageStyle::new(false, Background::Grid).paper, PageStyle::new(true, Background::Grid).paper);
    }

    #[test]
    fn world_rect_to_pixels() {
        let r = Rect::from_min_max(eframe::egui::pos2(10.5, 1150.2), eframe::egui::pos2(20.1, 1160.0));
        assert_eq!(PixRect::covering(r, [0.0, 1155.0], [100, 100]), Some(PixRect { x0: 10, y0: 0, x1: 21, y1: 5 }));
        assert_eq!(PixRect::covering(r, [0.0, 0.0], [100, 100]), None, "ниже картинки");
    }
}
