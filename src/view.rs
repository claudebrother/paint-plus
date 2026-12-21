//! Камера: где на экране листы. Экран = origin + pan + мир · (zoom / ppp).

use crate::doc::P;
use crate::render::Sheet;
use crate::ui::widgets::{snap, snap_pos};
use eframe::egui::{Pos2, Rect, Vec2};

/// Ступени масштаба: на целых значениях пиксели листа ровные, как в Paint.
pub const ZOOMS: [f32; 10] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
/// Подписи ступеней (без форматирования в каждом кадре).
pub const ZOOM_LABELS: [&str; 10] = ["25%", "50%", "75%", "100%", "150%", "200%", "300%", "400%", "600%", "800%"];
pub const ZOOM_100: usize = 3;
/// Отступ над первым листом, экранные px.
pub const MARGIN: f32 = 16.0;

pub struct Camera {
    /// Левый верхний угол области листов на экране.
    pub origin: Pos2,
    pub size: Vec2,
    /// Физических пикселей на точку экрана.
    pub ppp: f32,
    pub pan: Vec2,
    pub zoom_idx: usize,
    /// Накопленный Ctrl+колёсико до следующей ступени.
    zoom_accum: f32,
    /// Ширина листа (мировые px): по ней лист встаёт по центру.
    pub page_w: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { origin: Pos2::ZERO, size: Vec2::new(1280.0, 720.0), ppp: 1.0, pan: Vec2::new(0.0, MARGIN), zoom_idx: ZOOM_100, zoom_accum: 1.0, page_w: Sheet::Portrait.w() }
    }
}

impl Camera {
    pub fn zoom(&self) -> f32 {
        ZOOMS[self.zoom_idx]
    }

    /// Экранных точек на один пиксель листа (при 100% — ровно один физический пиксель).
    pub fn scale(&self) -> f32 {
        self.zoom() / self.ppp
    }

    pub fn to_screen(&self, p: P) -> Pos2 {
        self.origin + self.pan + Vec2::new(p[0], p[1]) * self.scale()
    }

    pub fn to_world(&self, s: Pos2) -> P {
        let v = (s - self.origin - self.pan) / self.scale();
        [v.x, v.y]
    }

    pub fn world_pos(&self, s: Pos2) -> Pos2 {
        let [x, y] = self.to_world(s);
        Pos2::new(x, y)
    }

    /// Мировой прямоугольник на экране, по физическим пикселям.
    pub fn rect_to_screen(&self, r: Rect) -> Rect {
        let a = snap_pos(self.to_screen([r.min.x, r.min.y]), self.ppp);
        let b = snap_pos(self.to_screen([r.max.x, r.max.y]), self.ppp);
        Rect::from_min_max(a, b)
    }

    pub fn screen(&self) -> Rect {
        Rect::from_min_size(self.origin, self.size)
    }

    /// Видимая часть доски (мировые координаты).
    pub fn visible(&self) -> Rect {
        Rect::from_two_pos(self.world_pos(self.origin), self.world_pos(self.origin + self.size))
    }

    pub fn center(&self) -> Pos2 {
        self.origin + self.size * 0.5
    }

    /// Лист по центру, если влезает по ширине; листать только вниз от первого листа.
    /// `height` — высота всех листов (мировые px).
    pub fn clamp(&mut self, height: f32) {
        let s = self.scale();
        let (vw, vh) = (self.size.x, self.size.y);
        let page_w = self.page_w * s;
        self.pan.x = if page_w + 2.0 * MARGIN <= vw { (vw - page_w) * 0.5 } else { self.pan.x.clamp(vw - page_w - MARGIN, MARGIN) };
        let min_y = (vh - height * s - MARGIN).min(MARGIN);
        self.pan.y = self.pan.y.clamp(min_y, MARGIN);
        self.pan = Vec2::new(snap(self.pan.x, self.ppp), snap(self.pan.y, self.ppp));
    }

    /// Ступень `idx`; точка `anchor` на экране остаётся над тем же местом листа.
    pub fn set_zoom(&mut self, idx: usize, anchor: Pos2, height: f32) {
        let world = self.to_world(anchor);
        self.zoom_idx = idx.min(ZOOMS.len() - 1);
        self.pan = anchor - self.origin - Vec2::new(world[0], world[1]) * self.scale();
        self.clamp(height);
    }

    /// Ctrl+колёсико: копит множитель и переключает ступень, когда набралось на шаг.
    pub fn pinch(&mut self, factor: f32, anchor: Pos2, height: f32) {
        self.zoom_accum *= factor;
        if self.zoom_accum > 1.15 && self.zoom_idx + 1 < ZOOMS.len() {
            self.set_zoom(self.zoom_idx + 1, anchor, height);
            self.zoom_accum = 1.0;
        } else if self.zoom_accum < 1.0 / 1.15 && self.zoom_idx > 0 {
            self.set_zoom(self.zoom_idx - 1, anchor, height);
            self.zoom_accum = 1.0;
        }
    }
}

/// Ближайшая ступень к масштабу `z` (из файла доски).
pub fn nearest_zoom(z: f32) -> usize {
    (0..ZOOMS.len()).min_by(|&a, &b| (ZOOMS[a] - z).abs().total_cmp(&(ZOOMS[b] - z).abs())).unwrap_or(ZOOM_100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_zooms() {
        for (z, label) in ZOOMS.iter().zip(ZOOM_LABELS) {
            assert_eq!(format!("{:.0}%", z * 100.0), label);
        }
        assert_eq!(ZOOMS[ZOOM_100], 1.0);
        assert_eq!(nearest_zoom(1.4), 4);
    }

    #[test]
    fn zoom_keeps_the_anchor_in_place() {
        let mut cam = Camera { size: Vec2::new(400.0, 300.0), ..Camera::default() };
        cam.clamp(5000.0);
        let anchor = Pos2::new(200.0, 150.0);
        let before = cam.to_world(anchor);
        cam.set_zoom(ZOOM_100 + 2, anchor, 5000.0);
        let after = cam.to_world(anchor);
        assert!((before[1] - after[1]).abs() < 1.0, "{before:?} → {after:?}");
    }
}
