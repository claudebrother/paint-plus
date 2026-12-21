//! Пиксельная пипетка: квадрат насыщенности/яркости и полоса оттенка из клеточек.

use super::theme::{CHANNELS, OUTLINE, SMALL, TEXT};
use super::widgets::{cell, snap, snap_pos, Look};
use eframe::egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Ширина постоянная и не зависит от цифр в R/G/B.
pub const PICKER_W: f32 = 216.0;
const SQUARE_H: f32 = 136.0;
const BAR_H: f32 = 14.0;
/// Клеточка квадрата и полосы.
const CELL: f32 = 4.0;

/// HSV (все компоненты 0..1) → цвет.
pub fn hsv_to_rgb([h, s, v]: [f32; 3]) -> Color32 {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let to = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(to(r), to(g), to(b))
}

/// Цвет → HSV (все компоненты 0..1).
pub fn rgb_to_hsv(c: Color32) -> [f32; 3] {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    [h, s, max]
}

/// Пипетка фиксированного размера: образец, #RRGGBB и R/G/B в ячейках постоянной ширины,
/// квадрат насыщенности/яркости и полоса оттенка. Возвращает true, если цвет изменили.
pub fn color_picker(ui: &mut Ui, hsv: &mut [f32; 3]) -> bool {
    let ppp = ui.ctx().pixels_per_point();
    let mut changed = false;
    let color = hsv_to_rgb(*hsv);

    // Верхняя строка: образец, #RRGGBB, R, G, B; у каждой ячейки постоянная ширина.
    let (row, _) = ui.allocate_exact_size(Vec2::new(PICKER_W, 22.0), Sense::hover());
    let p = ui.painter();
    let preview = Rect::from_min_size(snap_pos(row.min, ppp), Vec2::new(40.0, 22.0));
    cell(p, preview, color, Look::Rest, ppp);
    let cells: [(f32, String, Color32); 4] = [
        (76.0, format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b()), TEXT),
        (33.0, color.r().to_string(), CHANNELS[0]),
        (33.0, color.g().to_string(), CHANNELS[1]),
        (34.0, color.b().to_string(), CHANNELS[2]),
    ];
    let mut x = preview.right();
    for (w, text, col) in cells {
        let at = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(w, 22.0));
        p.text(snap_pos(at.center(), ppp), Align2::CENTER_CENTER, text, SMALL, col);
        x += w;
    }
    ui.add_space(6.0);

    // Квадрат: по горизонтали насыщенность, по вертикали яркость.
    let (sq, resp) = ui.allocate_exact_size(Vec2::new(PICKER_W, SQUARE_H), Sense::click_and_drag());
    if resp.is_pointer_button_down_on()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        hsv[1] = ((pos.x - sq.left()) / sq.width()).clamp(0.0, 1.0);
        hsv[2] = (1.0 - (pos.y - sq.top()) / sq.height()).clamp(0.0, 1.0);
        changed = true;
    }
    let (cols, rows) = ((PICKER_W / CELL) as usize, (SQUARE_H / CELL) as usize);
    let p = ui.painter();
    let origin = snap_pos(sq.min, ppp);
    for j in 0..rows {
        for i in 0..cols {
            let s = (i as f32 + 0.5) / cols as f32;
            let v = 1.0 - (j as f32 + 0.5) / rows as f32;
            let r = Rect::from_min_size(origin + Vec2::new(i as f32 * CELL, j as f32 * CELL), Vec2::splat(CELL));
            p.rect_filled(r, 0.0, hsv_to_rgb([hsv[0], s, v]));
        }
    }
    p.rect_stroke(Rect::from_min_size(origin, Vec2::new(PICKER_W, SQUARE_H)), 0.0, Stroke::new(1.0, OUTLINE), StrokeKind::Outside);
    let mark = snap_pos(Pos2::new(sq.left() + hsv[1] * sq.width(), sq.top() + (1.0 - hsv[2]) * sq.height()), ppp);
    let mr = Rect::from_center_size(mark, Vec2::splat(snap(9.0, ppp)));
    p.rect_stroke(mr, 0.0, Stroke::new(3.0, Color32::BLACK), StrokeKind::Middle);
    p.rect_stroke(mr, 0.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Middle);
    ui.add_space(6.0);

    let (bar, resp) = ui.allocate_exact_size(Vec2::new(PICKER_W, BAR_H), Sense::click_and_drag());
    if resp.is_pointer_button_down_on()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        hsv[0] = ((pos.x - bar.left()) / bar.width()).clamp(0.0, 0.999);
        changed = true;
    }
    let p = ui.painter();
    let origin = snap_pos(bar.min, ppp);
    for i in 0..cols {
        let h = (i as f32 + 0.5) / cols as f32;
        let r = Rect::from_min_size(origin + Vec2::new(i as f32 * CELL, 0.0), Vec2::new(CELL, BAR_H));
        p.rect_filled(r, 0.0, hsv_to_rgb([h, 1.0, 1.0]));
    }
    p.rect_stroke(Rect::from_min_size(origin, Vec2::new(PICKER_W, BAR_H)), 0.0, Stroke::new(1.0, OUTLINE), StrokeKind::Outside);
    let hx = snap(bar.left() + hsv[0] * bar.width(), ppp);
    let hm = Rect::from_min_max(Pos2::new(hx - 2.0, bar.top() - 2.0), Pos2::new(hx + 2.0, bar.bottom() + 2.0));
    p.rect(hm, 0.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK), StrokeKind::Outside);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn hsv_round_trip() {
        for c in [Color32::BLACK, Color32::WHITE, Color32::from_rgb(237, 28, 36), Color32::from_rgb(63, 72, 204), Color32::from_rgb(140, 74, 74)] {
            assert_eq!(hsv_to_rgb(rgb_to_hsv(c)), c);
        }
    }

    #[test]
    fn picker_has_fixed_size_for_any_color() {
        let mut sizes = Vec::new();
        for color in [Color32::BLACK, Color32::WHITE, Color32::from_rgb(140, 74, 74), Color32::from_rgb(7, 100, 255)] {
            let size = Rc::new(Cell::new(Vec2::ZERO));
            let out = size.clone();
            let mut hsv = rgb_to_hsv(color);
            let mut h = Harness::builder()
                .with_size(Vec2::new(400.0, 400.0))
                .with_context_setup(crate::ui::theme::install)
                .build_ui(move |ui| out.set(ui.scope(|ui| color_picker(ui, &mut hsv)).response.rect.size()));
            h.run_steps(2);
            sizes.push(size.get());
        }
        assert!(sizes.windows(2).all(|w| w[0] == w[1]), "размер пипетки не зависит от цифр: {sizes:?}");
        assert_eq!(sizes[0].x, PICKER_W);
    }
}
