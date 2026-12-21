//! Пиксельные элементы интерфейса. Отклик всего, на что можно нажать, рисуют две функции:
//! `key_frame` (клавиши, строки меню, кнопки, ссылки) и `cell` (квадратики палитры);
//! сами правила — в начале `theme.rs`.

use super::icons::Icon;
use super::theme::{ACCENT, BODY, CELL_HOVER, DESK, DISABLED_ALPHA, HOVER, OUTLINE, PAD, SELECTED, TEXT, WEAK};
use eframe::egui::{self, epaint::RectShape, Align2, Color32, CursorIcon, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Высота всех кнопок панели.
pub const KEY_H: f32 = 34.0;
/// Высота строки меню и кнопки с подписью.
pub const ROW_H: f32 = 26.0;
/// Квадратик палитры и высота двух рядов (по ней же большой квадрат).
pub const SWATCH: f32 = 16.0;
pub const PALETTE_H: f32 = SWATCH * 2.0 + 1.0;
/// Сторона ручки выделения. В физических пикселях — ближайшее нечётное число: так ручка стоит
/// точно посередине линии рамки.
pub const HANDLE: f32 = 9.0;
/// Ручку можно схватить на столько точек от угла рамки в каждую сторону (больше самой ручки).
pub const HANDLE_REACH: f32 = 6.5;
/// У пиксельного шрифта снизу место под выносные элементы, поэтому текст на кнопках поднят
/// на 1 px: так цифры стоят на одной линии с иконками.
const BASELINE_FIX: f32 = 1.0;

/// Привязка к физическим пикселям экрана, чтобы пиксели были ровными.
pub fn snap(v: f32, ppp: f32) -> f32 {
    (v * ppp).round() / ppp
}

pub fn snap_pos(p: Pos2, ppp: f32) -> Pos2 {
    Pos2::new(snap(p.x, ppp), snap(p.y, ppp))
}

fn snap_rect(r: Rect, ppp: f32) -> Rect {
    Rect::from_min_max(snap_pos(r.min, ppp), snap_pos(r.max, ppp))
}

/// Пиксель интерфейса: 1 точка, округлённая до целых физических пикселей (рамки, плюс в слоте,
/// цифры на значке).
pub fn pixel(ppp: f32) -> f32 {
    ppp.round().max(1.0) / ppp
}

/// Клетка иконки на кнопке: 2 точки, но целое число физических пикселей.
fn icon_cell(ppp: f32) -> f32 {
    (2.0 * ppp).round().max(1.0) / ppp
}

/// Подпись для экранного диктора и тестов (у кнопок-иконок нет текста).
/// Строка собирается, только если её спрашивают.
pub fn name(resp: &Response, label: impl Fn() -> String) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, resp.enabled(), label()));
}

/// Состояние того, на что можно нажать.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Rest,
    Hover,
    Selected,
}

impl Look {
    /// Выбранное выглядит выбранным и под курсором; недоступное не подсвечивается.
    pub fn new(hovered: bool, selected: bool, enabled: bool) -> Self {
        if selected {
            Self::Selected
        } else if hovered && enabled {
            Self::Hover
        } else {
            Self::Rest
        }
    }

    /// Для клавиши: под курсором (в том числе пока нажата) или открыто её меню.
    fn of(resp: &Response, selected: bool, enabled: bool) -> Self {
        let open = egui::Popup::is_id_open(&resp.ctx, egui::Popup::default_response_id(resp));
        Self::new(resp.hovered() || open, selected, enabled)
    }
}

/// Фон клавиши, строки меню, кнопки, ссылки: в покое нет; под курсором — `HOVER` с рамкой
/// `OUTLINE`; выбранное — `SELECTED` с рамкой `ACCENT`. Рамка в пиксель, внутри `rect`.
pub fn key_frame(rect: Rect, look: Look, ppp: f32) -> Option<RectShape> {
    let (fill, line) = match look {
        Look::Rest => return None,
        Look::Hover => (HOVER, OUTLINE),
        Look::Selected => (SELECTED, ACCENT),
    };
    Some(RectShape::new(snap_rect(rect, ppp), 0.0, fill, Stroke::new(pixel(ppp), line), StrokeKind::Inside))
}

/// Фон клавиши в `rect`; возвращает `rect` по сетке пикселей.
fn key_at(ui: &Ui, rect: Rect, resp: &Response, selected: bool, enabled: bool) -> Rect {
    let ppp = ui.ctx().pixels_per_point();
    if let Some(frame) = key_frame(rect, Look::of(resp, selected, enabled), ppp) {
        ui.painter().add(frame);
    }
    snap_rect(rect, ppp)
}

/// Место под клавишу и её фон. Недоступная только показывает подсказку.
fn key(ui: &mut Ui, size: Vec2, selected: bool, enabled: bool) -> (Response, Rect) {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let body = key_at(ui, rect, &resp, selected, enabled);
    (resp, body)
}

/// Текст на кнопке, привязанный к сетке пикселей.
fn label(painter: &Painter, at: Pos2, align: Align2, text: &str, color: Color32) {
    let ppp = painter.ctx().pixels_per_point();
    painter.text(snap_pos(at - Vec2::new(0.0, BASELINE_FIX), ppp), align, text, BODY, color);
}

/// Квадратная клавиша с иконкой (инструменты, отмена, настройки…).
pub fn icon_key(ui: &mut Ui, icon: &Icon, selected: bool, enabled: bool) -> Response {
    let (resp, body) = key(ui, Vec2::splat(KEY_H), selected, enabled);
    let ppp = ui.ctx().pixels_per_point();
    icon.paint(ui.painter(), body.center(), icon_cell(ppp), ppp, if enabled { 1.0 } else { DISABLED_ALPHA });
    resp
}

/// Клавиша с иконкой вне раскладки панели, например рядом с листом.
pub fn icon_key_at(ui: &Ui, rect: Rect, id: egui::Id, icon: &Icon) -> Response {
    let resp = ui.interact(rect, id, Sense::click());
    let body = key_at(ui, rect, &resp, false, true);
    let ppp = ui.ctx().pixels_per_point();
    icon.paint(ui.painter(), body.center(), icon_cell(ppp), ppp, 1.0);
    resp
}

/// Клавиша с текстом фиксированной ширины.
pub fn text_key(ui: &mut Ui, text: &str, width: f32) -> Response {
    let (resp, body) = key(ui, Vec2::new(width, KEY_H), false, true);
    label(ui.painter(), body.center(), Align2::CENTER_CENTER, text, TEXT);
    name(&resp, || text.to_owned());
    resp
}

/// Кнопка толщины: точка нужного размера (у ластика кружок).
pub fn size_key(ui: &mut Ui, dot: f32, ring: bool, selected: bool) -> Response {
    let (resp, body) = key(ui, Vec2::new(26.0, KEY_H), selected, true);
    let ppp = ui.ctx().pixels_per_point();
    let c = snap_pos(body.center(), ppp);
    let d = dot.min(18.0);
    let p = ui.painter();
    if ring {
        p.circle_stroke(c, d * 0.5, Stroke::new(1.5, TEXT));
    } else if d <= 3.0 {
        p.rect_filled(Rect::from_center_size(c, Vec2::splat(snap(d, ppp).max(1.0 / ppp))), 0.0, TEXT);
    } else {
        p.circle_filled(c, d * 0.5, TEXT);
    }
    resp
}

/// Строка меню во всю ширину: подпись слева, сочетание клавиш справа; `selected` — текущее значение.
pub fn menu_row(ui: &mut Ui, text: &str, keys: &str, selected: bool) -> Response {
    let (resp, body) = key(ui, Vec2::new(ui.available_width(), ROW_H), selected, true);
    let p = ui.painter();
    label(p, Pos2::new(body.left() + PAD, body.center().y), Align2::LEFT_CENTER, text, TEXT);
    if !keys.is_empty() {
        label(p, Pos2::new(body.right() - PAD, body.center().y), Align2::RIGHT_CENTER, keys, WEAK);
    }
    name(&resp, || text.to_owned());
    resp
}

/// Кнопка с подписью по её ширине.
pub fn text_button(ui: &mut Ui, text: &str) -> Response {
    let width = ui.painter().layout_no_wrap(text.to_owned(), BODY, TEXT).size().x;
    let (resp, body) = key(ui, Vec2::new(width + 2.0 * PAD, ROW_H), false, true);
    label(ui.painter(), body.center(), Align2::CENTER_CENTER, text, TEXT);
    name(&resp, || text.to_owned());
    resp
}

/// Ссылка: иконка и цветной текст без подчёркивания, курсор «рука». true — нажали.
pub fn icon_link(ui: &mut Ui, icon: &Icon, text: &str, color: Color32, tip: &str) -> bool {
    let ppp = ui.ctx().pixels_per_point();
    let cell = (1.5 * ppp).round().max(1.0) / ppp;
    let icon_w = cell * 12.0;
    let galley = ui.painter().layout_no_wrap(text.to_owned(), BODY, color);
    let size = Vec2::new(PAD + icon_w + PAD + galley.size().x + PAD, KEY_H);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    name(&resp, || text.to_owned());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip);
    let body = key_at(ui, rect, &resp, false, true);
    icon.paint(ui.painter(), Pos2::new(body.left() + PAD + icon_w * 0.5, body.center().y), cell, ppp, 1.0);
    let at = Pos2::new(body.left() + PAD + icon_w + PAD, body.center().y - galley.size().y * 0.5 - BASELINE_FIX);
    ui.painter().galley(snap_pos(at, ppp), galley, color);
    resp.clicked()
}

/// Обводка квадратика палитры по состоянию: пиксель вокруг его рамки, `CELL_HOVER` под курсором
/// и `ACCENT` у выбранного. Заливка у квадратика — сам цвет, поэтому меняется только обводка.
pub fn cell_ring(rect: Rect, look: Look, ppp: f32) -> Option<RectShape> {
    let color = match look {
        Look::Rest => return None,
        Look::Hover => CELL_HOVER,
        Look::Selected => ACCENT,
    };
    let one = pixel(ppp);
    Some(RectShape::stroke(snap_rect(rect, ppp).expand(one), 0.0, Stroke::new(one, color), StrokeKind::Inside))
}

/// Квадратик цвета в рамке `OUTLINE` и обводка по состоянию. Возвращает его место по сетке пикселей.
pub fn cell(painter: &Painter, rect: Rect, fill: Color32, look: Look, ppp: f32) -> Rect {
    let r = snap_rect(rect, ppp);
    painter.rect(r, 0.0, fill, Stroke::new(pixel(ppp), OUTLINE), StrokeKind::Inside);
    if let Some(ring) = cell_ring(r, look, ppp) {
        painter.add(ring);
    }
    r
}

/// Квадратик палитры в `rect`. `queued` — номер цвета в очереди (значок в углу).
pub fn swatch(painter: &Painter, rect: Rect, color: Color32, look: Look, queued: Option<usize>, ppp: f32) {
    let r = cell(painter, rect, color, look, ppp);
    if let Some(n) = queued {
        number_badge(painter, r.max, n + 1, ppp);
    }
}

/// Пустой слот для своего цвета: тёмный квадратик с маленьким плюсом.
pub fn empty_slot(painter: &Painter, rect: Rect, look: Look, ppp: f32) {
    let r = cell(painter, rect, DESK, look, ppp);
    let c = snap_pos(r.center(), ppp);
    let one = pixel(ppp);
    let arm = snap(3.0, ppp);
    painter.rect_filled(Rect::from_min_size(Pos2::new(c.x - arm, c.y), Vec2::new(arm * 2.0 + one, one)), 0.0, OUTLINE);
    painter.rect_filled(Rect::from_min_size(Pos2::new(c.x, c.y - arm), Vec2::new(one, arm * 2.0 + one)), 0.0, OUTLINE);
}

/// Цифры 3×5 для значков на палитре.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Плашка с номером (пиксельные цифры), правым нижним углом в `corner`.
fn number_badge(painter: &Painter, corner: Pos2, n: usize, ppp: f32) {
    let cell = pixel(ppp);
    let mut digits = [0usize; 20];
    let mut len = 0;
    let mut rest = n;
    loop {
        digits[len] = rest % 10;
        len += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let w = (len * 4 + 1) as f32 * cell;
    let h = 7.0 * cell;
    let min = snap_pos(corner - Vec2::new(w, h), ppp);
    painter.rect_filled(Rect::from_min_size(min, Vec2::new(w, h)), 0.0, OUTLINE);
    for (k, &d) in digits[..len].iter().rev().enumerate() {
        for (row, bits) in DIGITS[d].iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) != 0 {
                    let x = min.x + (1 + k * 4 + col) as f32 * cell;
                    let y = min.y + (1 + row) as f32 * cell;
                    painter.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::splat(cell)), 0.0, Color32::WHITE);
                }
            }
        }
    }
}

/// Пунктир разделителя: клетки 2 px через 2 px цвета `WEAK` от `from` на длину `len`.
fn dashes(painter: &Painter, from: Pos2, len: f32, horizontal: bool, ppp: f32) {
    let dash = snap(2.0, ppp).max(1.0 / ppp);
    let step = if horizontal { Vec2::new(dash * 2.0, 0.0) } else { Vec2::new(0.0, dash * 2.0) };
    let mut at = snap_pos(from, ppp);
    let mut t = 0.0;
    while t < len {
        painter.rect_filled(Rect::from_min_size(at, Vec2::splat(dash)), 0.0, WEAK);
        at += step;
        t += dash * 2.0;
    }
}

/// Вертикальный разделитель в панели высотой с кнопку.
pub fn separator(ui: &mut Ui) {
    let ppp = ui.ctx().pixels_per_point();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(6.0, KEY_H), Sense::hover());
    dashes(ui.painter(), Pos2::new(rect.center().x, rect.top() + 4.0), KEY_H - 8.0, false, ppp);
}

/// Горизонтальный разделитель в меню, тем же пунктиром.
pub fn menu_separator(ui: &mut Ui) {
    let ppp = ui.ctx().pixels_per_point();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    dashes(ui.painter(), Pos2::new(rect.left(), rect.center().y - 1.0), rect.width(), true, ppp);
}

/// Заголовок внутри всплывающего окна: обычный шрифт, бледный цвет.
pub fn header(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(WEAK));
}

/// Уведомление: та же рамка, что у всплывающих окон (`Frame::popup`), и обычный шрифт.
/// `swatch_color` — образец цвета перед текстом.
pub fn toast(painter: &Painter, center_bottom: Pos2, text: &str, swatch_color: Option<Color32>, ppp: f32) {
    let frame = egui::Frame::popup(&painter.ctx().global_style());
    let galley = painter.layout_no_wrap(text.to_owned(), BODY, TEXT);
    let sw = if swatch_color.is_some() { SWATCH + PAD } else { 0.0 };
    let margin = frame.total_margin();
    let size = Vec2::new(sw + galley.size().x, galley.size().y.max(SWATCH)) + margin.sum();
    let outer = Rect::from_min_size(snap_pos(center_bottom - Vec2::new(size.x * 0.5, size.y), ppp), size);
    let inner = outer - margin;
    painter.add(frame.paint(inner));
    let mut x = inner.left();
    if let Some(c) = swatch_color {
        cell(painter, Rect::from_min_size(Pos2::new(x, inner.center().y - SWATCH * 0.5), Vec2::splat(SWATCH)), c, Look::Rest, ppp);
        x += sw;
    }
    painter.galley(snap_pos(Pos2::new(x, inner.center().y - galley.size().y * 0.5), ppp), galley, TEXT);
}

/// Пунктирная замкнутая ломаная (лассо): чёрные и белые штрихи по 4 px, пиксель в пиксель
/// по сетке экрана. Последняя точка соединяется с первой.
pub fn dashed_path(painter: &Painter, pts: &[Pos2], ppp: f32) {
    if pts.len() < 2 {
        return;
    }
    let one = 1.0 / ppp;
    let dash = (4.0 * ppp).round().max(1.0) as i64;
    let clip = painter.clip_rect().expand(one);
    let cell = |p: Pos2| ((p.x * ppp).floor() as i64, (p.y * ppp).floor() as i64);
    // Шаги считаются по всему контуру, а не по видимой части, поэтому штрихи не бегут при прокрутке.
    let mut walked = 0i64;
    let mut prev = None;
    for (&a, &b) in pts.iter().zip(pts.iter().skip(1).chain(std::iter::once(&pts[0]))) {
        let (x0, y0) = cell(a);
        let length = {
            let (x1, y1) = cell(b);
            (x1 - x0).abs().max((y1 - y0).abs())
        };
        if let Some((ca, cb)) = clip_segment(a, b, clip) {
            let (mut x, mut y) = cell(ca);
            let (x1, y1) = cell(cb);
            let mut step = walked + (x - x0).abs().max((y - y0).abs());
            let (dx, dy) = ((x1 - x).abs(), -(y1 - y).abs());
            let (sx, sy) = ((x1 - x).signum(), (y1 - y).signum());
            let mut err = dx + dy;
            loop {
                if prev != Some((x, y)) {
                    let c = if (step / dash) % 2 == 0 { Color32::BLACK } else { Color32::WHITE };
                    painter.rect_filled(Rect::from_min_size(Pos2::new(x as f32 * one, y as f32 * one), Vec2::splat(one)), 0.0, c);
                    prev = Some((x, y));
                }
                if (x, y) == (x1, y1) {
                    break;
                }
                let e2 = 2 * err;
                if e2 >= dy {
                    err += dy;
                    x += sx;
                }
                if e2 <= dx {
                    err += dx;
                    y += sy;
                }
                step += 1;
            }
        }
        walked += length;
    }
}

/// Часть отрезка `a`–`b` внутри прямоугольника `r` (алгоритм Лианга — Барски).
fn clip_segment(a: Pos2, b: Pos2, r: Rect) -> Option<(Pos2, Pos2)> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d.x, a.x - r.min.x), (d.x, r.max.x - a.x), (-d.y, a.y - r.min.y), (d.y, r.max.y - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then(|| (a + d * t0, a + d * t1))
}

/// Пиксели, по которым идёт рамка `r`: её края на сетке экрана, не меньше пикселя.
fn frame_pixels(r: Rect, ppp: f32) -> Rect {
    let min = snap_pos(r.min, ppp);
    Rect::from_min_max(min, snap_pos(r.max, ppp).max(min + Vec2::splat(1.0 / ppp)))
}

/// Пунктирная рамка выделения толщиной в один физический пиксель: чёрные штрихи по белому,
/// видна на любом листе. Рисуется только то, что попадает в область `painter`.
pub fn dashed_rect(painter: &Painter, r: Rect, ppp: f32) {
    let one = 1.0 / ppp;
    let r = frame_pixels(r, ppp);
    let dash = snap(4.0, ppp).max(one);
    let clip = painter.clip_rect();
    let edges = [
        (Rect::from_min_max(r.left_top(), Pos2::new(r.right(), r.top() + one)), true),
        (Rect::from_min_max(Pos2::new(r.left(), r.bottom() - one), r.right_bottom()), true),
        (Rect::from_min_max(r.left_top(), Pos2::new(r.left() + one, r.bottom())), false),
        (Rect::from_min_max(Pos2::new(r.right() - one, r.top()), r.right_bottom()), false),
    ];
    for (edge, horizontal) in edges {
        let e = edge.intersect(clip);
        if !e.is_positive() {
            continue;
        }
        painter.rect_filled(e, 0.0, Color32::WHITE);
        // Штрихи отсчитываются от угла рамки и не бегут при прокрутке.
        let (from, to, base) = if horizontal { (e.left(), e.right(), r.left()) } else { (e.top(), e.bottom(), r.top()) };
        let mut t = base + ((from - base) / (2.0 * dash)).floor() * 2.0 * dash;
        while t < to {
            let (a, b) = (t.max(from), (t + dash).min(to));
            if b > a {
                let d = if horizontal {
                    Rect::from_min_max(Pos2::new(a, e.top()), Pos2::new(b, e.bottom()))
                } else {
                    Rect::from_min_max(Pos2::new(e.left(), a), Pos2::new(e.right(), b))
                };
                painter.rect_filled(d, 0.0, Color32::BLACK);
            }
            t += 2.0 * dash;
        }
    }
}

/// Ручки по углам рамки `r` (по часовой с левого верхнего): квадраты стороной `HANDLE`
/// по сетке экрана, каждый точно по центру углового пикселя пунктира.
pub fn handle_rects(r: Rect, ppp: f32) -> [Rect; 4] {
    let one = 1.0 / ppp;
    let line = frame_pixels(r, ppp);
    let n = ((HANDLE * ppp).round() as i32 | 1).max(3) as f32;
    let half = Vec2::splat((n - 1.0) * 0.5 * one);
    let side = Vec2::splat(n * one);
    [line.left_top(), Pos2::new(line.right() - one, line.top()), line.right_bottom() - Vec2::splat(one), Pos2::new(line.left(), line.bottom() - one)]
        .map(|px| Rect::from_min_size(px - half, side))
}

/// Рамка выделенного: пунктир в один физический пиксель и белые ручки с тёмной рамкой по углам.
pub fn selection_frame(painter: &Painter, r: Rect, ppp: f32) {
    dashed_rect(painter, r, ppp);
    for h in handle_rects(r, ppp) {
        painter.rect(h, 0.0, Color32::WHITE, Stroke::new(1.0 / ppp, Color32::BLACK), StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::icons;
    use crate::ui::theme::PANEL;
    use egui::epaint::Shape;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    const PPPS: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

    fn on_grid(v: f32, ppp: f32) -> bool {
        ((v * ppp) - (v * ppp).round()).abs() < 1e-3
    }

    #[test]
    fn one_key_look_per_state() {
        let r = Rect::from_min_size(Pos2::new(10.3, 20.6), Vec2::splat(KEY_H));
        for ppp in PPPS {
            assert!(key_frame(r, Look::Rest, ppp).is_none(), "в покое кнопка плоская");
            let hover = key_frame(r, Look::Hover, ppp).unwrap();
            assert_eq!((hover.fill, hover.stroke.color), (HOVER, OUTLINE));
            let selected = key_frame(r, Look::Selected, ppp).unwrap();
            assert_eq!((selected.fill, selected.stroke.color), (SELECTED, ACCENT));
            for s in [&hover, &selected] {
                assert_eq!(s.stroke.width * ppp, ppp.round(), "рамка в целый пиксель (×{ppp})");
                assert_eq!(s.stroke_kind, StrokeKind::Inside);
                assert_eq!(s.corner_radius, egui::CornerRadius::ZERO);
                assert!([s.rect.min.x, s.rect.min.y, s.rect.max.x, s.rect.max.y].iter().all(|&v| on_grid(v, ppp)));
            }
        }
        assert_eq!(Look::new(true, true, true), Look::Selected, "выбранное и под курсором — выбранное");
        assert_eq!(Look::new(true, false, false), Look::Rest, "недоступное не подсвечивается");
        assert_eq!(Look::new(true, false, true), Look::Hover);
    }

    #[test]
    fn color_cells_light_only_their_outline() {
        let r = Rect::from_min_size(Pos2::new(5.0, 5.0), Vec2::splat(SWATCH));
        for ppp in PPPS {
            assert!(cell_ring(r, Look::Rest, ppp).is_none());
            for (look, color) in [(Look::Hover, CELL_HOVER), (Look::Selected, ACCENT)] {
                let ring = cell_ring(r, look, ppp).unwrap();
                assert_eq!(ring.fill, Color32::TRANSPARENT, "цвет квадратика не закрываем");
                assert_eq!(ring.stroke, Stroke::new(pixel(ppp), color));
                assert_eq!(ring.rect, snap_rect(r, ppp).expand(pixel(ppp)), "пиксель вокруг рамки");
            }
        }
    }

    /// Все прямоугольники кадра (вложенные тоже).
    fn rects(h: &Harness<'_>) -> Vec<RectShape> {
        fn walk(shape: &Shape, out: &mut Vec<RectShape>) {
            match shape {
                Shape::Rect(r) => out.push(r.clone()),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in &h.output().shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    /// Подложки кнопок: всё с заливкой наведения или выбора.
    fn key_frames(h: &Harness<'_>) -> Vec<RectShape> {
        rects(h).into_iter().filter(|r| r.fill == HOVER || r.fill == SELECTED).collect()
    }

    #[test]
    fn every_clickable_shows_the_same_single_hover() {
        let mut h = Harness::builder().with_size(Vec2::new(500.0, 400.0)).with_context_setup(crate::ui::theme::install).build_ui(|ui| {
            name(&icon_key(ui, &icons::PENCIL, false, true), || "icon".into());
            name(&size_key(ui, 4.0, false, false), || "size".into());
            text_key(ui, "100%", 62.0);
            ui.scope(|ui| {
                ui.set_width(200.0);
                menu_row(ui, "row", "Ctrl+O", false);
            });
            text_button(ui, "button");
            icon_link(ui, &icons::CLAUDE, "link", TEXT, "tip");
            let at = Rect::from_min_size(Pos2::new(400.0, 300.0), Vec2::splat(KEY_H));
            name(&icon_key_at(ui, at, ui.scope_id().with("copy"), &icons::COPY), || "copy".into());
        });
        h.run_steps(2);
        assert!(key_frames(&h).is_empty(), "в покое ни одной подложки");
        for label in ["icon", "size", "100%", "row", "button", "link", "copy"] {
            let at = h.get_by_label(label).rect().center();
            h.hover_at(at);
            h.run_steps(2);
            let frames = key_frames(&h);
            assert_eq!(frames.len(), 1, "«{label}»: одна подсветка");
            assert_eq!((frames[0].fill, frames[0].stroke), (HOVER, Stroke::new(1.0, OUTLINE)), "«{label}»");
            // Нажатие выглядит так же, как наведение.
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
            h.run_steps(2);
            let pressed = key_frames(&h);
            assert_eq!(pressed.len(), 1, "«{label}» нажата");
            assert_eq!((pressed[0].fill, pressed[0].stroke), (frames[0].fill, frames[0].stroke), "«{label}»: нажатие = наведение");
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
            h.run_steps(2);
        }
    }

    #[test]
    fn selected_and_disabled_keys() {
        let mut h = Harness::builder().with_size(Vec2::new(300.0, 100.0)).with_context_setup(crate::ui::theme::install).build_ui(|ui| {
            ui.horizontal(|ui| {
                name(&icon_key(ui, &icons::PENCIL, true, true), || "selected".into());
                name(&size_key(ui, 4.0, false, false), || "size".into());
                name(&icon_key(ui, &icons::UNDO, false, false), || "disabled".into());
            });
        });
        h.run_steps(2);
        let frames = key_frames(&h);
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].fill, frames[0].stroke), (SELECTED, Stroke::new(1.0, ACCENT)), "у выбранной голубая рамка");
        let selected_rect = frames[0].rect;
        // Под курсором выбранная не меняется, недоступная не подсвечивается.
        for label in ["selected", "disabled"] {
            h.hover_at(h.get_by_label(label).rect().center());
            h.run_steps(2);
            let frames = key_frames(&h);
            assert_eq!(frames.len(), 1, "{label}");
            assert_eq!((frames[0].fill, frames[0].rect), (SELECTED, selected_rect), "{label}");
        }
    }

    #[test]
    fn key_with_an_open_menu_looks_hovered() {
        let mut h = Harness::builder().with_size(Vec2::new(400.0, 300.0)).with_context_setup(crate::ui::theme::install).build_ui(|ui| {
            let resp = icon_key(ui, &icons::GEAR, false, true);
            name(&resp, || "gear".into());
            egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(100.0);
                menu_row(ui, "item", "", false);
            });
        });
        h.run_steps(2);
        h.get_by_label("gear").click();
        h.run_steps(2);
        h.hover_at(Pos2::new(390.0, 290.0)); // мышь ушла с кнопки, меню открыто
        h.run_steps(2);
        let frames = key_frames(&h);
        assert_eq!(frames.len(), 1, "подсвечена только кнопка меню");
        assert_eq!((frames[0].fill, frames[0].stroke), (HOVER, Stroke::new(1.0, OUTLINE)));
    }

    #[test]
    fn toast_has_the_popup_frame() {
        let mut h = Harness::builder().with_size(Vec2::new(400.0, 200.0)).with_context_setup(crate::ui::theme::install).build_ui(|ui| {
            toast(ui.painter(), Pos2::new(200.0, 180.0), "Сохранено", Some(Color32::RED), 1.0);
        });
        h.run_steps(2);
        let style = h.ctx.global_style();
        let popup = egui::Frame::popup(&style);
        let frames: Vec<_> = rects(&h).into_iter().filter(|r| r.fill == PANEL && r.stroke != Stroke::NONE).collect();
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].stroke, frames[0].corner_radius), (popup.stroke, popup.corner_radius));
        let swatch = rects(&h).into_iter().find(|r| r.fill == Color32::RED).unwrap();
        assert_eq!(swatch.rect.left() - frames[0].rect.left(), popup.total_margin().left, "образец — на отступе окна");
        assert_eq!(swatch.stroke, Stroke::new(1.0, OUTLINE), "рамка образца как у палитры");
    }

    #[test]
    fn handles_sit_on_the_frame_corners_pixel_exact() {
        let r = Rect::from_min_max(Pos2::new(100.3, 200.7), Pos2::new(180.2, 260.9));
        for ppp in PPPS {
            let line = frame_pixels(r, ppp);
            let one = 1.0 / ppp;
            let corners = [line.left_top(), Pos2::new(line.right() - one, line.top()), line.right_bottom() - Vec2::splat(one), Pos2::new(line.left(), line.bottom() - one)];
            for (h, px) in handle_rects(r, ppp).into_iter().zip(corners) {
                let n = h.width() * ppp;
                assert!(on_grid(h.min.x, ppp) && on_grid(h.min.y, ppp) && on_grid(h.width(), ppp), "по сетке (×{ppp})");
                assert!(n >= HANDLE * ppp - 0.5 && (n.round() as i32) % 2 == 1, "нечётная сторона не меньше {HANDLE}: {n} (×{ppp})");
                assert!((h.width() - h.height()).abs() < 1e-3, "квадрат");
                assert!((h.center() - (px + Vec2::splat(one * 0.5))).length() < 1e-3, "по центру углового пикселя (×{ppp})");
            }
        }
    }
}
