//! Штрих и геометрия на плоскости.

use eframe::egui::{Color32, Pos2, Rect};

pub type P = [f32; 2];

/// Один штрих (линия кистью или прямая). Координаты — мировые.
#[derive(Clone, Debug)]
pub struct Ink {
    pub points: Vec<P>,
    /// Хранимый цвет (`INK_BW` — обратный), см. `PageStyle::ink`.
    pub color: Color32,
    pub width: f32,
    /// Габариты с учётом толщины, для быстрого отсечения.
    pub min: P,
    pub max: P,
}

impl Ink {
    pub fn new(points: Vec<P>, color: Color32, width: f32) -> Self {
        let r = area(&points, width);
        Self { points, color, width, min: [r.min.x, r.min.y], max: [r.max.x, r.max.y] }
    }

    pub fn rect(&self) -> Rect {
        Rect::from_min_max(pos(self.min), pos(self.max))
    }

    /// Пересекает ли отрезок ластика a→b (с радиусом r) этот штрих.
    pub fn hit_by(&self, a: P, b: P, r: f32) -> bool {
        let reach = r + self.width * 0.5;
        if a[0].max(b[0]) < self.min[0] - r
            || a[0].min(b[0]) > self.max[0] + r
            || a[1].max(b[1]) < self.min[1] - r
            || a[1].min(b[1]) > self.max[1] + r
        {
            return false;
        }
        match self.points.len() {
            0 => false,
            1 => dist_point_seg(self.points[0], a, b) <= reach,
            _ => self.points.windows(2).any(|w| dist_seg_seg(w[0], w[1], a, b) <= reach),
        }
    }
}

/// Область штриха из точек `points` толщиной `width` (габариты точек плюс полтолщины).
pub fn area(points: &[P], width: f32) -> Rect {
    let (min, max) = bounds(points);
    Rect::from_min_max(pos(min), pos(max)).expand(width * 0.5)
}

pub fn pos(p: P) -> Pos2 {
    Pos2::new(p[0], p[1])
}

pub fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

pub fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

pub fn cross(a: P, b: P) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

pub fn dist(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn dist_point_seg(p: P, a: P, b: P) -> f32 {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    let t = if len2 <= f32::EPSILON { 0.0 } else { (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0) };
    dist(p, [a[0] + ab[0] * t, a[1] + ab[1] * t])
}

fn segments_intersect(a: P, b: P, c: P, d: P) -> bool {
    let d1 = cross(sub(b, a), sub(c, a));
    let d2 = cross(sub(b, a), sub(d, a));
    let d3 = cross(sub(d, c), sub(a, c));
    let d4 = cross(sub(d, c), sub(b, c));
    (d1 * d2 < 0.0) && (d3 * d4 < 0.0)
}

fn dist_seg_seg(a: P, b: P, c: P, d: P) -> f32 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    dist_point_seg(a, c, d).min(dist_point_seg(b, c, d)).min(dist_point_seg(c, a, b)).min(dist_point_seg(d, a, b))
}

/// Габариты точек (min, max).
pub fn bounds(points: &[P]) -> (P, P) {
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for p in points {
        min = [min[0].min(p[0]), min[1].min(p[1])];
        max = [max[0].max(p[0]), max[1].max(p[1])];
    }
    (min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(points: Vec<P>, width: f32) -> Ink {
        Ink::new(points, Color32::BLACK, width)
    }

    #[test]
    fn eraser_hits_crossing_stroke() {
        let ink = ink(vec![[0.0, 0.0], [100.0, 0.0]], 2.0);
        assert!(ink.hit_by([50.0, -20.0], [50.0, 20.0], 1.0), "поперёк");
        assert!(!ink.hit_by([50.0, 10.0], [60.0, 10.0], 3.0), "рядом, но не касается");
        assert!(ink.hit_by([50.0, 5.0], [60.0, 5.0], 5.0), "касается радиусом");
    }

    #[test]
    fn eraser_hits_dot() {
        let dot = ink(vec![[10.0, 10.0]], 4.0);
        assert!(dot.hit_by([12.0, 12.0], [12.0, 12.0], 2.0));
        assert!(!dot.hit_by([30.0, 30.0], [40.0, 40.0], 2.0));
    }

    #[test]
    fn bounds_include_half_the_width() {
        let s = ink(vec![[10.0, 20.0], [30.0, 5.0]], 4.0);
        assert_eq!((s.min, s.max), ([8.0, 3.0], [32.0, 22.0]));
    }
}
