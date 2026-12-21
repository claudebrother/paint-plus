//! Выделение: что попало в лассо, что под курсором, перенос и растяжение выделенного.

use super::ink::{pos, Ink, P};
use super::picture::{Picture, MAX_SIDE};
use super::scribble::resample;
use super::{Doc, Items};
use eframe::egui::{Pos2, Rect};
use std::sync::Arc;

/// Какая доля штриха (по длине) или картинки (по площади) должна попасть в лассо.
const MOSTLY: f32 = 0.5;
/// Самое большое выделение после растяжения (по длинной стороне, мировые px).
const MAX_LONG: f32 = 10_000.0;
/// Самое маленькое (по длинной стороне).
const MIN_LONG: f32 = 8.0;

/// Общая рамка выделенного (None — ничего не выделено).
pub fn bounds(doc: &Doc, items: &Items) -> Option<Rect> {
    let strokes = items.strokes.iter().filter_map(|&i| doc.strokes.get(i)).map(|s| s.rect());
    let pictures = items.pictures.iter().filter_map(|&i| doc.pictures.get(i)).map(Picture::rect);
    strokes.chain(pictures).reduce(|a, b| a.union(b))
}

/// Внутри ли точка `p` замкнутой ломаной `poly` (правило чётности).
pub fn inside(poly: &[P], p: P) -> bool {
    let mut odd = false;
    let mut j = poly.len().wrapping_sub(1);
    for (i, a) in poly.iter().enumerate() {
        let b = poly[j];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// Что выделяет лассо `poly` (замыкается само): штрихи, у которых внутри хотя бы половина
/// длины (небрежное лассо вокруг формулы захватывает её, даже если хвостик торчит),
/// и картинки, у которых внутри хотя бы половина площади.
pub fn pick(doc: &Doc, poly: &[P]) -> Items {
    if poly.len() < 3 {
        return Items::default();
    }
    let area = poly.iter().map(|&p| Rect::from_min_max(pos(p), pos(p))).fold(Rect::NOTHING, |a, b| a.union(b));
    let strokes = doc
        .strokes
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            if !area.intersects(s.rect()) {
                return false;
            }
            // Точки через равные промежутки: доля точек внутри равна доле длины.
            let mut pts = resample(&s.points, 3.0);
            if s.points.len() > 1 {
                pts.extend(s.points.last());
            }
            let n = pts.iter().filter(|&&p| inside(poly, p)).count();
            n as f32 >= MOSTLY * pts.len() as f32
        })
        .map(|(i, _)| i)
        .collect();
    // Площадь картинки внутри лассо — по сетке 16×16 точек.
    const GRID: usize = 16;
    let pictures = doc
        .pictures
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            if !area.intersects(p.rect()) {
                return false;
            }
            let at = |i: usize, axis: usize| p.pos[axis] + (i as f32 + 0.5) / GRID as f32 * p.size[axis];
            let n = (0..GRID * GRID).filter(|k| inside(poly, [at(k % GRID, 0), at(k / GRID, 1)])).count();
            n as f32 >= MOSTLY * (GRID * GRID) as f32
        })
        .map(|(i, _)| i)
        .collect();
    Items { strokes, pictures }
}

/// Что под курсором `p` (`tol` — допуск в мировых px): штрих (они лежат поверх картинок),
/// иначе самая верхняя картинка.
pub fn hit(doc: &Doc, p: P, tol: f32) -> Option<Items> {
    if let Some(i) = doc.strokes.iter().rposition(|s| s.hit_by(p, p, tol)) {
        return Some(Items { strokes: vec![i], pictures: Vec::new() });
    }
    let i = doc.pictures.iter().rposition(|pic| pic.contains(p))?;
    Some(Items { strokes: Vec::new(), pictures: vec![i] })
}

/// Перенос и растяжение: точка p → anchor + (p − anchor)·k + offset, `k` — по каждой оси.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xform {
    pub anchor: P,
    pub k: [f32; 2],
    pub offset: P,
}

impl Xform {
    pub const IDENTITY: Self = Self { anchor: [0.0; 2], k: [1.0; 2], offset: [0.0; 2] };

    pub fn translate(d: P) -> Self {
        Self { offset: d, ..Self::IDENTITY }
    }

    pub fn scale(anchor: P, k: [f32; 2]) -> Self {
        Self { anchor, k, offset: [0.0; 2] }
    }

    pub fn is_identity(&self) -> bool {
        self.k == [1.0; 2] && self.offset == [0.0; 2]
    }

    pub fn apply(&self, p: P) -> P {
        let f = |i: usize| self.anchor[i] + (p[i] - self.anchor[i]) * self.k[i] + self.offset[i];
        [f(0), f(1)]
    }

    pub fn apply_rect(&self, r: Rect) -> Rect {
        Rect::from_two_pos(pos(self.apply([r.min.x, r.min.y])), pos(self.apply([r.max.x, r.max.y])))
    }
}

/// Углы рамки по часовой стрелке, начиная с левого верхнего.
pub fn corners(r: Rect) -> [Pos2; 4] {
    [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]
}

/// Растяжение за угол `corner` рамки `r` (выделения `items`) к точке `to`; противоположный
/// угол стоит на месте. Без `keep_aspect` (Shift) каждая ось тянется свободно. Стороны
/// результата — целые пиксели; картинки не вырастают больше `MAX_SIDE`.
pub fn scale_by_corner(doc: &Doc, items: &Items, r: Rect, corner: usize, to: P, keep_aspect: bool) -> Xform {
    let c = corners(r);
    let (anchor, from) = (c[(corner + 2) % 4], c[corner]);
    let d = from - anchor;
    let size = [r.width(), r.height()];
    let long = size[0].max(size[1]).max(1.0);
    let biggest =
        |axis: usize| items.pictures.iter().filter_map(|&i| doc.pictures.get(i)).map(|p| p.size[axis]).fold(1.0, f32::max);
    let min_k = (MIN_LONG / long).min(1.0);
    let max_k = |axis: usize| (MAX_LONG / size[axis].max(1.0)).min(MAX_SIDE as f32 / biggest(axis)).max(1.0);
    let k = if keep_aspect {
        let k = (pos(to) - anchor).dot(d) / d.length_sq().max(1e-6);
        let k = k.clamp(min_k, max_k(0).min(max_k(1)));
        [(long * k).round() / long; 2]
    } else {
        let axis = |i: usize| {
            // Ось без размера (прямая черта) не растягивается.
            if size[i] < 1.0 {
                return 1.0;
            }
            let k = ((to[i] - [anchor.x, anchor.y][i]) / d[i]).clamp(min_k, max_k(i));
            (size[i] * k).round().max(1.0) / size[i]
        };
        [axis(0), axis(1)]
    };
    Xform::scale([anchor.x, anchor.y], k)
}

/// Доска, где выделенное перенесено/растянуто; порядок и всё остальное — как было.
/// Толщина штрихов при растяжении не меняется.
pub fn transform(doc: &Doc, items: &Items, xf: Xform) -> Doc {
    let mut out = doc.clone();
    for &i in &items.strokes {
        if let Some(s) = out.strokes.get_mut(i) {
            *s = Arc::new(Ink::new(s.points.iter().map(|&p| xf.apply(p)).collect(), s.color, s.width));
        }
    }
    for &i in &items.pictures {
        if let Some(p) = out.pictures.get_mut(i) {
            *p = Picture::new(xf.apply(p.pos), [p.size[0] * xf.k[0], p.size[1] * xf.k[1]], p.src.clone());
        }
    }
    out
}

/// Доска без выделенного.
pub fn remove(doc: &Doc, items: &Items) -> Doc {
    let strokes = doc.strokes.iter().enumerate().filter(|(i, _)| !items.has_stroke(*i));
    let pictures = doc.pictures.iter().enumerate().filter(|(i, _)| !items.has_picture(*i));
    Doc { strokes: strokes.map(|(_, s)| s.clone()).collect(), pictures: pictures.map(|(_, p)| p.clone()).collect(), sheet: doc.sheet }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::picture::Source;
    use crate::testkit::sample;
    use eframe::egui::Color32;

    fn ink(pts: &[P]) -> Arc<Ink> {
        Arc::new(Ink::new(pts.to_vec(), Color32::BLACK, 3.0))
    }

    fn picture(pos: P, size: [f32; 2]) -> Picture {
        Picture::new(pos, size, Arc::new(Source::from_pixels(&sample(10, 10)).unwrap()))
    }

    /// Лассо-прямоугольник (обход по углам).
    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    #[test]
    fn box_takes_strokes_that_are_mostly_inside() {
        let doc = Doc {
            strokes: vec![
                ink(&[[10.0, 10.0], [90.0, 10.0]]),  // целиком внутри
                ink(&[[40.0, 50.0], [140.0, 50.0]]), // торчит хвост 40 из 100
                ink(&[[80.0, 80.0], [200.0, 80.0]]), // внутри только 20 из 120
                ink(&[[300.0, 300.0]]),              // точка снаружи
                ink(&[[20.0, 90.0]]),                // точка внутри
            ],
            pictures: Vec::new(), ..Default::default()
        };
        assert_eq!(pick(&doc, &rect(0.0, 0.0, 100.0, 100.0)).strokes, vec![0, 1, 4]);
    }

    #[test]
    fn box_takes_pictures_with_half_the_area_inside() {
        let doc = Doc {
            strokes: Vec::new(),
            pictures: vec![picture([0.0, 0.0], [40.0, 40.0]), picture([80.0, 0.0], [40.0, 40.0]), picture([90.0, 0.0], [40.0, 40.0])], ..Default::default()
        };
        // Вторая внутри наполовину (x 80..100), третья — на четверть.
        assert_eq!(pick(&doc, &rect(-5.0, -5.0, 100.0, 50.0)).pictures, vec![0, 1]);
    }

    #[test]
    fn click_finds_stroke_first_then_top_picture() {
        let doc = Doc {
            strokes: vec![ink(&[[0.0, 20.0], [100.0, 20.0]])],
            pictures: vec![picture([0.0, 0.0], [50.0, 50.0]), picture([30.0, 0.0], [50.0, 50.0])], ..Default::default()
        };
        assert_eq!(hit(&doc, [40.0, 21.0], 2.0).unwrap().strokes, vec![0], "штрих поверх картинок");
        assert_eq!(hit(&doc, [40.0, 40.0], 2.0).unwrap().pictures, vec![1], "верхняя из двух");
        assert_eq!(hit(&doc, [10.0, 40.0], 2.0).unwrap().pictures, vec![0]);
        assert!(hit(&doc, [200.0, 200.0], 2.0).is_none());
    }

    #[test]
    fn move_and_scale_change_only_the_selection() {
        let doc = Doc {
            strokes: vec![ink(&[[10.0, 10.0], [20.0, 20.0]]), ink(&[[500.0, 500.0], [510.0, 510.0]])],
            pictures: vec![picture([0.0, 0.0], [40.0, 20.0])], ..Default::default()
        };
        let sel = Items { strokes: vec![0], pictures: vec![0] };
        let moved = transform(&doc, &sel, Xform::translate([5.0, -3.0]));
        assert_eq!(moved.strokes[0].points, vec![[15.0, 7.0], [25.0, 17.0]]);
        assert_eq!(moved.strokes[1].points, doc.strokes[1].points, "невыделенное на месте");
        assert_eq!(moved.pictures[0].pos, [5.0, -3.0]);

        let scaled = transform(&doc, &sel, Xform::scale([0.0, 0.0], [2.0, 2.0]));
        assert_eq!(scaled.strokes[0].points, vec![[20.0, 20.0], [40.0, 40.0]]);
        assert_eq!(scaled.strokes[0].width, 3.0, "толщина та же");
        assert_eq!(scaled.pictures[0].size, [80.0, 40.0]);
    }

    #[test]
    fn corner_drag_is_free_and_shift_keeps_proportions() {
        let doc = Doc { strokes: Vec::new(), pictures: vec![picture([100.0, 100.0], [200.0, 100.0])], ..Default::default() };
        let sel = Items { strokes: Vec::new(), pictures: vec![0] };
        let r = bounds(&doc, &sel).unwrap();
        // Правый нижний угол (300, 200) тянем к (500, 210).
        let drag = |shift| transform(&doc, &sel, scale_by_corner(&doc, &sel, r, 2, [500.0, 210.0], shift)).pictures[0].clone();
        let free = drag(false);
        assert_eq!(free.pos, [100.0, 100.0], "левый верхний угол на месте");
        assert_eq!(free.size, [400.0, 110.0], "без Shift — куда тянули");
        let kept = drag(true);
        assert_eq!(kept.pos, [100.0, 100.0]);
        assert!((kept.size[0] / kept.size[1] - 2.0).abs() < 0.02, "с Shift — пропорции: {:?}", kept.size);
        assert!(kept.size[0] > 350.0);
        // Слишком далеко внутрь — не меньше 8 px и не наизнанку.
        for shift in [false, true] {
            let tiny = scale_by_corner(&doc, &sel, r, 2, [0.0, 0.0], shift);
            assert!(tiny.k.iter().all(|&k| k > 0.0) && 200.0 * tiny.k[0] >= 8.0, "{tiny:?}");
        }
    }

    #[test]
    fn lasso_can_be_any_closed_shape() {
        // Г-образное лассо: верхняя полоса и левая колонка.
        let l = vec![[0.0, 0.0], [300.0, 0.0], [300.0, 50.0], [50.0, 50.0], [50.0, 300.0], [0.0, 300.0]];
        let doc = Doc {
            strokes: vec![
                ink(&[[100.0, 20.0], [250.0, 20.0]]),   // в полосе
                ink(&[[20.0, 100.0], [20.0, 250.0]]),   // в колонке
                ink(&[[150.0, 150.0], [250.0, 250.0]]), // в вырезе: внутри рамки, но не лассо
            ],
            pictures: vec![picture([100.0, 100.0], [100.0, 100.0])], ..Default::default()
        };
        let got = pick(&doc, &l);
        assert_eq!(got.strokes, vec![0, 1]);
        assert!(got.pictures.is_empty(), "картинка в вырезе");
        assert!(inside(&l, [10.0, 10.0]) && !inside(&l, [200.0, 200.0]));
        assert!(pick(&doc, &l[..2]).is_empty(), "из двух точек лассо не бывает");
    }

    #[test]
    fn remove_keeps_the_rest_in_order() {
        let doc = Doc {
            strokes: vec![ink(&[[1.0, 1.0]]), ink(&[[2.0, 2.0]]), ink(&[[3.0, 3.0]])],
            pictures: vec![picture([0.0, 0.0], [5.0, 5.0])], ..Default::default()
        };
        let left = remove(&doc, &Items { strokes: vec![1], pictures: vec![0] });
        assert_eq!(left.strokes.iter().map(|s| s.points[0][0]).collect::<Vec<_>>(), vec![1.0, 3.0]);
        assert!(left.pictures.is_empty());
    }
}
