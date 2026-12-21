//! Жесты мышью на доске: кисть, линия, ластик, перетаскивание листа. Выделение — в `selection`.

use super::selection::Transform;
use super::PaintPlus;
use crate::doc::ink::{area, dist};
use crate::doc::scribble::{is_scribble, scribble_targets};
use crate::doc::{Doc, Ink, P};
use crate::render::brush::Brush;
use crate::render::PageStyle;
use eframe::egui::{self, Color32, PointerButton, Pos2, Rect, Vec2};

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Tool {
    Brush,
    Eraser,
    Select,
}

/// Цвет и толщина на момент нажатия: если их переключат посреди штриха, штрих
/// после отпускания всё равно останется таким, каким его рисовали.
#[derive(Clone, Copy)]
pub struct Pen {
    pub color: Color32,
    pub width: f32,
}

impl Pen {
    /// Цвет на листе; бледный, пока штрих распознаётся как зачёркивание.
    pub fn screen(&self, style: &PageStyle, faded: bool) -> Color32 {
        let c = style.ink(self.color);
        if faded { style.faded(c) } else { c }
    }
}

pub enum Gesture {
    /// Кисть. `targets` — штрихи, которые сотрутся, если это зачёркивание (по возрастанию).
    /// `rest` и `since` — где и с какого момента мышь стоит на месте (для прямой).
    Draw { pts: Vec<P>, pen: Pen, brush: Brush, targets: Vec<usize>, rest: P, since: f64 },
    /// Прямая: получается из штриха кистью, если задержать мышь. Конец можно тянуть.
    Line { ends: [P; 2], pen: Pen },
    /// `before` — доска до первого стёртого штриха (один шаг отмены на весь жест).
    Erase { last: P, before: Doc, erased_any: bool },
    Pan,
    /// Лассо замыкается само.
    Lasso { pts: Vec<P> },
    Transform(Transform),
}

/// Мышь и модификаторы за кадр.
pub struct Input {
    pub pos: Option<Pos2>,
    pub primary: bool,
    pub secondary: bool,
    pub middle: bool,
    pub any_down: bool,
    /// В этом кадре нажали кнопку мыши.
    pub pressed: bool,
    pub right_click: bool,
    pub space: bool,
    pub shift: bool,
    pub delta: Vec2,
    pub scroll: Vec2,
    pub zoom: f32,
    pub time: f64,
}

impl Input {
    pub fn read(ui: &egui::Ui) -> Self {
        ui.input(|i| Self {
            pos: i.pointer.latest_pos(),
            primary: i.pointer.primary_down(),
            secondary: i.pointer.button_down(PointerButton::Secondary),
            middle: i.pointer.button_down(PointerButton::Middle),
            any_down: i.pointer.any_down(),
            pressed: i.pointer.any_pressed(),
            right_click: i.pointer.button_clicked(PointerButton::Secondary),
            space: i.key_down(egui::Key::Space),
            shift: i.modifiers.shift,
            delta: i.pointer.delta(),
            scroll: i.smooth_scroll_delta,
            zoom: i.zoom_delta(),
            time: i.time,
        })
    }
}

/// Двойной ПКМ. Пары считаем сами: у egui третий быстрый щелчок считается тройным,
/// и при частых двойных ПКМ каждый второй терялся бы.
#[derive(Default)]
pub struct PairClick {
    last: Option<(f64, Pos2)>,
}

impl PairClick {
    /// true, если щелчок второй в паре.
    pub fn feed(&mut self, now: f64, p: Pos2) -> bool {
        match self.last {
            Some((t, q)) if now - t < 0.35 && q.distance(p) < 8.0 => {
                self.last = None;
                true
            }
            _ => {
                self.last = Some((now, p));
                false
            }
        }
    }
}

impl PaintPlus {
    fn pen(&self) -> Pen {
        Pen { color: self.settings.color, width: self.settings.width }
    }

    pub(super) fn begin_gesture(&mut self, p: Pos2, input: &Input) -> Option<Gesture> {
        let w = self.cam.to_world(p);
        let on_page = self.doc.sheet.at(w).is_some();
        if input.secondary || input.middle || (input.primary && input.space) {
            return Some(Gesture::Pan);
        }
        if !input.primary {
            return None;
        }
        match self.tool {
            Tool::Brush if on_page => {
                let pen = self.pen();
                let brush = Brush::new(pen.width);
                self.pages.stamp(w, w, &brush, pen.screen(&self.page_style(), false));
                Some(Gesture::Draw { pts: vec![w], pen, brush, targets: Vec::new(), rest: w, since: input.time })
            }
            Tool::Eraser => {
                let before = self.doc.clone();
                let erased_any = self.erase_segment(w, w);
                Some(Gesture::Erase { last: w, before, erased_any })
            }
            Tool::Select => Some(self.start_select(p, w)),
            _ => None,
        }
    }

    /// None — жест закончен (кнопку отпустили).
    pub(super) fn update_gesture(&mut self, ctx: &egui::Context, gesture: Gesture, input: &Input) -> Option<Gesture> {
        let w = input.pos.map(|p| self.cam.to_world(p));
        match gesture {
            Gesture::Pan => (input.primary || input.secondary || input.middle).then(|| {
                self.cam.pan += input.delta;
                Gesture::Pan
            }),
            Gesture::Draw { pts, pen, brush, targets, rest, since } => self.update_draw(ctx, pts, pen, brush, targets, (rest, since), w, input),
            Gesture::Line { ends: [start, mut end], pen } => {
                if let Some(w) = w {
                    let new_end = if input.shift { snap_angle(start, w) } else { w };
                    if new_end != end {
                        self.pages.invalidate(area(&[start, end], pen.width).union(area(&[start, new_end], pen.width)));
                        end = new_end;
                    }
                }
                if input.primary {
                    return Some(Gesture::Line { ends: [start, end], pen });
                }
                // Линия уже нарисована на листе поверх всего, перерисовка не нужна.
                let pts = if start == end { vec![start] } else { vec![start, end] };
                self.add_ink(Ink::new(pts, pen.color, pen.width));
                None
            }
            Gesture::Erase { mut last, before, mut erased_any } => {
                if let Some(w) = w {
                    erased_any |= self.erase_segment(last, w);
                    last = w;
                }
                if input.primary {
                    return Some(Gesture::Erase { last, before, erased_any });
                }
                if erased_any {
                    self.commit(before);
                }
                None
            }
            Gesture::Lasso { pts } => self.update_lasso(pts, w, input.primary),
            Gesture::Transform(t) => self.update_transform(ctx, t, w, input),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn update_draw(
        &mut self,
        ctx: &egui::Context,
        mut pts: Vec<P>,
        pen: Pen,
        brush: Brush,
        mut targets: Vec<usize>,
        (mut rest, mut since): (P, f64),
        w: Option<P>,
        input: &Input,
    ) -> Option<Gesture> {
        let scale = self.cam.scale();
        let down = input.primary;
        let mut added = false;
        if let Some(w) = w {
            let last = *pts.last().unwrap();
            // Не копим точки ближе 1.5 px на экране.
            if dist(w, last) >= 1.5 / scale {
                pts.push(w);
                added = true;
                self.pages.stamp(last, w, &brush, pen.screen(&self.page_style(), !targets.is_empty()));
            }
            if dist(w, rest) > STILL_PX / scale {
                rest = w;
                since = input.time;
            }
        }
        // Мышь задержали в конце почти прямого штриха — он становится прямой.
        if down && targets.is_empty() && nearly_straight(&pts, rest, scale) {
            let left = HOLD_SECS - (input.time - since);
            if left <= 0.0 {
                let start = pts[0];
                let end = if input.shift { snap_angle(start, rest) } else { rest };
                self.pages.invalidate(area(&pts, pen.width).union(area(&[start, end], pen.width)));
                return Some(Gesture::Line { ends: [start, end], pen });
            }
            // Без движения мыши кадров нет: попросить кадр к нужному моменту.
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        // Если это зачёркивание, штрихи под ним рисуются бледными.
        if self.settings.scribble_erase && (added || !down) && pts.len() >= 8 {
            let found = if is_scribble(&pts, 6.0 / scale) { scribble_targets(&pts, pen.width, &self.doc.strokes) } else { Vec::new() };
            if found != targets {
                // Перерисовать штрихи, которые стали или перестали быть бледными, и сам штрих,
                // если он сменил цвет.
                let mut changed = targets.iter().chain(&found).map(|&k| self.doc.strokes[k].rect()).fold(Rect::NOTHING, Rect::union);
                if found.is_empty() != targets.is_empty() {
                    changed = changed.union(area(&pts, pen.width));
                }
                self.pages.invalidate(changed);
                targets = found;
            }
        }
        if down {
            return Some(Gesture::Draw { pts, pen, brush, targets, rest, since });
        }
        if targets.is_empty() {
            // Штрих уже на листах таким, каким нарисован.
            self.add_ink(Ink::new(pts, pen.color, pen.width));
        } else {
            self.pages.invalidate(area(&pts, pen.width));
            self.remove_strokes(&targets);
        }
        None
    }

    /// Стирает штрихи (не картинки), которых касается отрезок ластика; true — что-то стёрто.
    fn erase_segment(&mut self, a: P, b: P) -> bool {
        let r = self.settings.eraser_radius / self.cam.scale();
        let count = self.doc.strokes.len();
        self.doc.strokes.retain(|s| {
            let hit = s.hit_by(a, b, r);
            if hit {
                self.pages.invalidate(s.rect());
            }
            !hit
        });
        let erased = count != self.doc.strokes.len();
        if erased {
            self.bottom = self.doc.bottom();
        }
        erased
    }
}

/// Сколько держать мышь неподвижно, чтобы штрих стал прямой, и что считается «неподвижно».
const HOLD_SECS: f64 = 0.5;
const STILL_PX: f32 = 3.0;

/// Штрих от начала до `end` похож на прямую: длиннее 20 px на экране, ни одна точка не
/// отходит от отрезка дальше 15 % его длины (не меньше 6 px) и путь не сильно длиннее
/// отрезка. Буквы и закорючки, на которых задумались посреди письма, не выпрямляются.
fn nearly_straight(pts: &[P], end: P, scale: f32) -> bool {
    let start = pts[0];
    let chord = dist(start, end);
    if chord * scale < 20.0 {
        return false;
    }
    let path: f32 = pts.windows(2).map(|w| dist(w[0], w[1])).sum::<f32>() + dist(*pts.last().unwrap(), end);
    let (dx, dy) = ((end[0] - start[0]) / chord, (end[1] - start[1]) / chord);
    let off = |p: &P| ((p[0] - start[0]) * dy - (p[1] - start[1]) * dx).abs();
    let limit = (chord * 0.15).max(6.0 / scale);
    path <= chord * 1.3 && pts.iter().all(|p| off(p) <= limit)
}

/// Направление линии с шагом 15°.
fn snap_angle(start: P, end: P) -> P {
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let len = dx.hypot(dy);
    let step = 15f32.to_radians();
    let a = (dy.atan2(dx) / step).round() * step;
    [start[0] + a.cos() * len, start[1] + a.sin() * len]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::INK_BW;
    use crate::render::PAGE_W;
    use crate::settings::MAIN;
    use crate::testkit::*;

    #[test]
    fn page_is_centered_and_drawing_starts_only_on_page() {
        let mut h = harness();
        let page_left = h.state().cam.to_screen([0.0, 0.0]).x;
        assert!((page_left - (1200.0 - PAGE_W as f32) / 2.0).abs() < 1.0, "лист по центру: {page_left}");
        drag(&mut h, &word(20.0, 300.0));
        assert_eq!(h.state().doc.strokes.len(), 0, "мимо листа (на «столе») — не рисуется");
        drag(&mut h, &word(300.0, 300.0));
        assert_eq!(h.state().doc.strokes.len(), 1);
    }

    fn ink_pixels(h: &App) -> usize {
        let ink = PageStyle::new(false, crate::render::Background::Grid).ink(INK_BW);
        h.state().pages.image(0).unwrap().pixels().iter().filter(|&&p| p == ink).count()
    }

    #[test]
    fn stroke_does_not_change_after_release() {
        let mut h = harness();
        let pts = word(300.0, 300.0);
        press_and_move(&mut h, &pts);
        let during = h.state().pages.image(0).unwrap().clone();
        let rendered = h.state().pages.rendered;
        release(&mut h, *pts.last().unwrap());
        assert_eq!(h.state().doc.strokes.len(), 1);
        let after = h.state().pages.image(0).unwrap();
        let changed = during.pixels().iter().zip(after.pixels()).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 0, "после отпускания изменилось пикселей: {changed}");
        assert_eq!(h.state().pages.rendered, rendered, "и ничего не перерисовывалось");
        assert!(ink_pixels(&h) > 100, "штрих действительно нарисован");
        h.state().assert_pages_match_document();
    }

    #[test]
    fn side_button_mid_stroke_does_not_change_the_stroke() {
        let mut h = harness();
        let pts = word(300.0, 300.0);
        press_and_move(&mut h, &pts[..20]);
        // Посреди штриха: «вперёд» — другой цвет, `]` — толще.
        tap(&mut h, pts[20], PointerButton::Extra2);
        key(&mut h, egui::Modifiers::NONE, egui::Key::CloseBracket);
        assert_eq!(h.state().settings.color, MAIN[0], "цвет для следующего штриха сменился");
        for p in &pts[20..] {
            h.hover_at(*p);
        }
        h.step();
        let during = h.state().pages.image(0).unwrap().clone();
        release(&mut h, *pts.last().unwrap());
        let after = h.state().pages.image(0).unwrap();
        let changed = during.pixels().iter().zip(after.pixels()).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 0, "после отпускания изменилось пикселей: {changed}");
        let s = &h.state().doc.strokes[0];
        assert_eq!((s.color, s.width), (INK_BW, 3.0), "штрих — тем цветом и толщиной, что были при нажатии");
        h.state().assert_pages_match_document();
    }

    #[test]
    fn brush_draws_and_scribble_erases() {
        let mut h = harness();
        drag(&mut h, &word(300.0, 300.0));
        drag(&mut h, &word(300.0, 500.0));
        assert_eq!(h.state().doc.strokes.len(), 2, "два слова нарисованы");

        // Пока зачёркиваем, слово бледнеет; листы совпадают с полной перерисовкой.
        let s = scribble(290.0, 450.0, 280.0, 320.0);
        press_and_move(&mut h, &s);
        assert!(matches!(&h.state().gesture, Some(Gesture::Draw { targets, .. }) if targets == &[0]));
        h.state().assert_pages_match_document();
        release(&mut h, *s.last().unwrap());
        assert_eq!(h.state().doc.strokes.len(), 1, "первое слово стёрто зачёркиванием");
        h.state().assert_pages_match_document();

        h.state_mut().undo();
        assert_eq!(h.state().doc.strokes.len(), 2);
        h.run_steps(2);
        h.state().assert_pages_match_document();

        drag(&mut h, &scribble(700.0, 860.0, 280.0, 320.0));
        assert_eq!(h.state().doc.strokes.len(), 3, "зигзаг по пустому месту остаётся");
    }

    #[test]
    fn scribble_erase_can_be_turned_off() {
        let mut h = harness();
        h.state_mut().settings.scribble_erase = false;
        drag(&mut h, &word(300.0, 300.0));
        drag(&mut h, &scribble(290.0, 450.0, 280.0, 320.0));
        assert_eq!(h.state().doc.strokes.len(), 2);
    }

    #[test]
    fn line_and_eraser_redraw_only_what_they_touch() {
        let mut h = harness();
        for y in [200.0, 300.0, 400.0] {
            drag(&mut h, &word(300.0, y));
        }
        let page = 794 * 1123;
        let before = h.state().pages.rendered;
        let pts: Vec<Pos2> = (0..10).map(|i| Pos2::new(300.0 + i as f32 * 10.0, 600.0 + i as f32 * 3.0)).collect();
        press_and_move(&mut h, &pts);
        hold_until_line(&mut h);
        release(&mut h, *pts.last().unwrap());
        let line = h.state().pages.rendered - before;
        assert!(line > 0 && line < page / 4, "линия перерисовала {line} пикселей (лист — {page})");
        h.state().assert_pages_match_document();

        key(&mut h, egui::Modifiers::NONE, egui::Key::E);
        let before = h.state().pages.rendered;
        drag(&mut h, &[Pos2::new(250.0, 300.0), Pos2::new(500.0, 300.0)]);
        assert_eq!(h.state().doc.strokes.len(), 3, "стёрто среднее слово");
        let erased = h.state().pages.rendered - before;
        assert!(erased > 0 && erased < page / 4, "ластик перерисовал {erased} пикселей");
        h.state().assert_pages_match_document();
    }

    /// Держать мышь на месте, пока штрих не станет прямой (не дольше пары секунд).
    fn hold_until_line(h: &mut App) {
        let t0 = h.ctx.input(|i| i.time);
        while !matches!(h.state().gesture, Some(Gesture::Line { .. })) {
            assert!(h.ctx.input(|i| i.time) - t0 < 2.0, "штрих так и не стал прямой");
            h.step();
        }
        let held = h.ctx.input(|i| i.time) - t0;
        assert!(held >= HOLD_SECS - 0.05, "прямая появилась раньше времени: через {held} с");
    }

    #[test]
    fn holding_still_turns_a_straight_stroke_into_a_line() {
        let mut h = harness();
        let pts: Vec<Pos2> = (0..=20).map(|i| Pos2::new(300.0 + i as f32 * 10.0, 600.0 + (i as f32 * 1.3).sin() * 2.0)).collect();
        press_and_move(&mut h, &pts);
        assert!(matches!(h.state().gesture, Some(Gesture::Draw { .. })), "сразу — обычный штрих");
        hold_until_line(&mut h);
        h.state().assert_pages_match_document();

        // Конец прямой можно дотянуть, пока кнопка не отпущена.
        let end = Pos2::new(560.0, 640.0);
        h.hover_at(end);
        h.step();
        release(&mut h, end);
        let s = &h.state().doc.strokes[0];
        assert_eq!(s.points.len(), 2, "в доске — отрезок, а не дрожащий штрих");
        let w = |p: Pos2| h.state().cam.to_world(p);
        assert!(dist(s.points[0], w(pts[0])) < 0.01 && dist(s.points[1], w(end)) < 0.01, "{:?}", s.points);
        h.state().assert_pages_match_document();

        h.state_mut().undo();
        assert!(h.state().doc.strokes.is_empty(), "отменяется одним шагом");
    }

    #[test]
    fn holding_still_on_a_word_keeps_it() {
        let mut h = harness();
        let pts = word(300.0, 300.0);
        press_and_move(&mut h, &pts);
        h.run_steps(20);
        assert!(matches!(h.state().gesture, Some(Gesture::Draw { .. })), "задумались посреди слова — слово остаётся");
        release(&mut h, *pts.last().unwrap());
        assert!(h.state().doc.strokes[0].points.len() > 10);
    }

    #[test]
    fn what_counts_as_nearly_straight() {
        let line: Vec<P> = (0..=10).map(|i| [i as f32 * 10.0, (i as f32).sin()]).collect();
        assert!(nearly_straight(&line, [100.0, 0.0], 1.0));
        assert!(!nearly_straight(&line[..2], [10.0, 0.0], 1.0), "короткий штрих — не прямая");
        let hook: Vec<P> = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 40.0]];
        assert!(!nearly_straight(&hook, [100.0, 40.0], 1.0), "уголок — не прямая");
        let back: Vec<P> = vec![[0.0, 0.0], [100.0, 0.0], [40.0, 0.0], [100.0, 0.0]];
        assert!(!nearly_straight(&back, [100.0, 0.0], 1.0), "туда-обратно по одной линии — не прямая");
    }

    #[test]
    fn shift_snaps_line_to_15_degrees() {
        let snapped = snap_angle([0.0, 0.0], [100.0, 3.0]);
        assert!((snapped[1]).abs() < 1e-3 && (snapped[0] - 100.04).abs() < 0.1, "{snapped:?}");
        let diag = snap_angle([0.0, 0.0], [50.0, 52.0]);
        assert!((diag[0] - diag[1]).abs() < 1e-3, "45°: {diag:?}");
    }

    #[test]
    fn pair_click_counts_every_two_quick_clicks() {
        let mut pc = PairClick::default();
        let p = Pos2::new(10.0, 10.0);
        let got: Vec<bool> = [0.0, 0.1, 0.2, 0.3].into_iter().map(|t| pc.feed(t, p)).collect();
        assert_eq!(got, [false, true, false, true], "четыре быстрых щелчка — два переключения");
        assert!(!pc.feed(1.0, p) && !pc.feed(2.0, p), "медленно — не пара");
        assert!(!pc.feed(2.1, Pos2::new(40.0, 10.0)), "далеко — не пара");
    }
}
