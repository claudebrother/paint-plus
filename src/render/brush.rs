//! Кисть: резкие пиксели без сглаживания.

use super::PixRect;
use crate::doc::P;
use eframe::egui::{Color32, ColorImage};

/// Форма кисти толщиной `n` пикселей: 1 → точка, 2 → квадрат 2×2, 3 → 3×3, дальше —
/// «пиксельный» круг. Хранится строками: у каждой строки сплошной отрезок пикселей.
#[derive(Clone, Debug)]
pub struct Brush {
    n: i32,
    /// (строка, первый столбец, столбец после последнего) от левого верхнего угла кисти.
    rows: Vec<(i32, i32, i32)>,
}

impl Brush {
    pub fn new(width: f32) -> Self {
        let n = width.round().max(1.0) as i32;
        let c = (n - 1) as f32 * 0.5;
        let r2 = (n as f32 * 0.5).powi(2) + 0.01;
        let rows = (0..n)
            .filter_map(|j| {
                let dy = j as f32 - c;
                let mut cols = (0..n).filter(|&i| (i as f32 - c).powi(2) + dy * dy <= r2);
                let first = cols.next()?;
                Some((j, first, cols.next_back().unwrap_or(first) + 1))
            })
            .collect();
        Self { n, rows }
    }

    /// Левый верхний угол отпечатка с центром в (x, y).
    fn origin(&self, x: f32, y: f32) -> (i32, i32) {
        // floor(v + 0.5), а не round(): одинаково по обе стороны от нуля, поэтому штрих,
        // сдвинутый на целое число пикселей, выглядит точно так же (перенос выделения).
        let half = self.n as f32 * 0.5;
        ((x - half + 0.5).floor() as i32, (y - half + 0.5).floor() as i32)
    }

    /// Отпечаток с центром в (x, y); пишутся только пиксели внутри `clip`.
    pub fn stamp(&self, img: &mut ColorImage, x: f32, y: f32, color: Color32, clip: PixRect) -> Option<PixRect> {
        let (ox, oy) = self.origin(x, y);
        self.stamp_at(img, ox, oy, color, clip)
    }

    fn stamp_at(&self, img: &mut ColorImage, ox: i32, oy: i32, color: Color32, clip: PixRect) -> Option<PixRect> {
        let area = clip_box(ox, oy, self.n, clip)?;
        let w = img.width();
        let px = img.pixels_mut();
        for &(j, i0, i1) in &self.rows {
            let y = oy + j;
            if y < area.y0 as i32 || y >= area.y1 as i32 {
                continue;
            }
            let (x0, x1) = ((ox + i0).max(area.x0 as i32), (ox + i1).min(area.x1 as i32));
            if x0 < x1 {
                let row = y as usize * w;
                px[row + x0 as usize..row + x1 as usize].fill(color);
            }
        }
        Some(area)
    }

    /// Отрезок a→b (координаты картинки), шаг — 1 пиксель.
    pub fn line(&self, img: &mut ColorImage, a: P, b: P, color: Color32, clip: PixRect) -> Option<PixRect> {
        self.line_after(img, a, b, color, clip, &mut None)
    }

    /// Отрезок, продолжающий штрих: `last` — угол последнего отпечатка. Отпечаток на том же
    /// месте тем же цветом ничего не меняет, поэтому повторы пропускаются (у плотного штриха
    /// это больше половины отпечатков).
    fn line_after(&self, img: &mut ColorImage, a: P, b: P, color: Color32, clip: PixRect, last: &mut Option<(i32, i32)>) -> Option<PixRect> {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        // Отрезок целиком мимо `clip`: пиксели не перебираем.
        let reach = self.n as f32;
        if a[0].max(b[0]) + reach < clip.x0 as f32
            || a[0].min(b[0]) - reach > clip.x1 as f32
            || a[1].max(b[1]) + reach < clip.y0 as f32
            || a[1].min(b[1]) - reach > clip.y1 as f32
        {
            return None;
        }
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
        let mut dirty = None;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let o = self.origin(a[0] + dx * t, a[1] + dy * t);
            if *last != Some(o) {
                *last = Some(o);
                dirty = PixRect::merge(dirty, self.stamp_at(img, o.0, o.1, color, clip));
            }
        }
        dirty
    }

    /// Штрих целиком. `origin` — мировые координаты левого верхнего пикселя картинки
    /// (у листа — `[0, верх листа]`).
    pub fn ink(&self, img: &mut ColorImage, pts: &[P], origin: P, color: Color32, clip: PixRect) {
        let local = |p: &P| [p[0] - origin[0], p[1] - origin[1]];
        match pts {
            [] => {}
            [p] => {
                let p = local(p);
                self.stamp(img, p[0], p[1], color, clip);
            }
            _ => {
                let mut last = None;
                for w in pts.windows(2) {
                    self.line_after(img, local(&w[0]), local(&w[1]), color, clip, &mut last);
                }
            }
        }
    }
}

/// Часть квадрата n×n с углом (ox, oy) внутри `clip`.
fn clip_box(ox: i32, oy: i32, n: i32, clip: PixRect) -> Option<PixRect> {
    let lim = |v: i32, lo: usize, hi: usize| v.clamp(lo as i32, hi as i32) as usize;
    let r = PixRect {
        x0: lim(ox, clip.x0, clip.x1),
        y0: lim(oy, clip.y0, clip.y1),
        x1: lim(ox + n, clip.x0, clip.x1),
        y1: lim(oy + n, clip.y0, clip.y1),
    };
    (!r.is_empty()).then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(img: &ColorImage, c: Color32) -> usize {
        img.pixels().iter().filter(|&&p| p == c).count()
    }

    fn all(img: &ColorImage) -> PixRect {
        PixRect::full(img.resolution())
    }

    /// Прежняя кисть (пиксель за пикселем) — новая обязана рисовать ровно так же.
    fn old_stamp(img: &mut ColorImage, x: f32, y: f32, w: f32, color: Color32) {
        let n = w.round().max(1.0) as i32;
        let c = (n - 1) as f32 * 0.5;
        let r2 = (n as f32 * 0.5).powi(2) + 0.01;
        let [iw, ih] = img.resolution();
        let ox = (x - n as f32 * 0.5 + 0.5).floor() as i32;
        let oy = (y - n as f32 * 0.5 + 0.5).floor() as i32;
        for j in 0..n {
            for i in 0..n {
                let (dx, dy) = (i as f32 - c, j as f32 - c);
                let (px, py) = (ox + i, oy + j);
                if dx * dx + dy * dy <= r2 && px >= 0 && py >= 0 && (px as usize) < iw && (py as usize) < ih {
                    img.pixels_mut()[py as usize * iw + px as usize] = color;
                }
            }
        }
    }

    #[test]
    fn brush_shapes_are_the_same_as_before() {
        for w in [1.0, 2.0, 3.0, 5.0, 8.0, 14.0, 2.5, 33.0, 64.0] {
            for (x, y) in [(20.0, 20.0), (20.5, 19.5), (0.2, 39.7), (-3.0, 5.0)] {
                let mut a = ColorImage::filled([40, 40], Color32::WHITE);
                let mut b = a.clone();
                old_stamp(&mut a, x, y, w, Color32::BLACK);
                let clip = all(&b);
                Brush::new(w).stamp(&mut b, x, y, Color32::BLACK, clip);
                assert!(a.pixels() == b.pixels(), "толщина {w} в ({x}, {y})");
            }
        }
        let big = Brush::new(8.0).rows.iter().map(|r| r.2 - r.1).sum::<i32>();
        assert!(big < 64 && big > 40, "круглая кисть: {big}");
    }

    #[test]
    fn thin_line_is_hard_pixels() {
        let mut img = ColorImage::filled([20, 20], Color32::WHITE);
        let clip = all(&img);
        Brush::new(1.0).line(&mut img, [2.5, 5.5], [12.5, 5.5], Color32::BLACK, clip);
        // Ровно 11 чёрных пикселей, никаких полутонов.
        assert_eq!(count(&img, Color32::BLACK), 11);
        assert_eq!(count(&img, Color32::BLACK) + count(&img, Color32::WHITE), 400);
    }

    #[test]
    fn clip_limits_writes_and_dirty_area() {
        let mut img = ColorImage::filled([30, 30], Color32::WHITE);
        let clip = PixRect { x0: 10, y0: 10, x1: 20, y1: 20 };
        let dirty = Brush::new(5.0).line(&mut img, [0.0, 15.0], [29.0, 15.0], Color32::BLACK, clip);
        assert_eq!(dirty, Some(PixRect { x0: 10, y0: 13, x1: 20, y1: 18 }));
        for y in 0..30 {
            for x in 0..30 {
                let inside = (10..20).contains(&x) && (10..20).contains(&y);
                assert!(inside || img.pixels()[y * 30 + x] == Color32::WHITE, "({x}, {y}) за краем");
            }
        }
    }

    #[test]
    fn whole_pixel_shift_keeps_stroke_shape() {
        // Точки на ровных и «половинных» координатах — там, где round() у нуля ошибается.
        let pts = vec![[1.0, 1.0], [7.5, 3.0], [12.0, 9.5]];
        for w in [1.0, 2.0, 3.0, 5.0] {
            let brush = Brush::new(w);
            let mut a = ColorImage::filled([60, 60], Color32::WHITE);
            let clip = all(&a);
            brush.ink(&mut a, &pts, [0.0, 0.0], Color32::BLACK, clip);
            let mut b = ColorImage::filled([60, 60], Color32::WHITE);
            brush.ink(&mut b, &pts, [-7.0, -3.0], Color32::BLACK, clip);
            for y in 0..50 {
                for x in 0..50 {
                    assert_eq!(a.pixels()[y * 60 + x], b.pixels()[(y + 3) * 60 + x + 7], "w={w} ({x}, {y})");
                }
            }
        }
    }
}
