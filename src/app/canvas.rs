//! Доска на экране: прокрутка и масштаб, жест мыши, листы, рамка выделения, кнопки
//! «скопировать лист», полоса прокрутки, уведомление и курсор.

use super::draw::{Gesture, Input};
use super::{PaintPlus, Tool, TOAST_TIME};
use crate::doc::{Items, P};
use crate::i18n::fill;
use crate::render::page::{render_page, Live, Scene};
use crate::render::{PageStyle, PAGE_GAP};
use crate::ui::icons;
use crate::ui::theme::{page_edge, DESK, ERASER_RING, PAGE_SHADOW, PANEL, SMALL, TEXT, THUMB, THUMB_ACTIVE, WEAK};
use crate::ui::widgets::{self, snap, snap_pos, KEY_H};
use crate::view::MARGIN;
use eframe::egui::{self, Align2, Color32, CursorIcon, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2};
use std::ops::RangeInclusive;

/// Кнопка «скопировать лист»: отступ от листа, от края окна и от верха при прокрутке.
const COPY_GAP: f32 = 12.0;
const COPY_EDGE: f32 = 24.0;
const COPY_TOP: f32 = 10.0;
const FULL_UV: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

/// Что текущий жест меняет на листах: бледные штрихи (зачёркивание), спрятанное выделение
/// (его тащат слоем) и рисуемый штрих.
pub(super) fn overlay<'a>(gesture: &'a Option<Gesture>, selected: &'a Items, style: &PageStyle) -> (&'a [usize], &'a Items, Option<Live<'a>>) {
    const NOTHING: &Items = &Items { strokes: Vec::new(), pictures: Vec::new() };
    match gesture {
        Some(Gesture::Draw { pts, pen, targets, .. }) => {
            (targets, NOTHING, Some(Live { pts, width: pen.width, color: pen.screen(style, !targets.is_empty()) }))
        }
        Some(Gesture::Line { ends, pen }) => (&[], NOTHING, Some(Live { pts: ends, width: pen.width, color: pen.screen(style, false) })),
        Some(Gesture::Transform(t)) if t.is_lifted() => (&[], selected, None),
        _ => (&[], NOTHING, None),
    }
}

impl PaintPlus {
    /// `overlay_open` — меню или пипетка были открыты в начале кадра.
    pub(super) fn canvas(&mut self, ui: &mut egui::Ui, overlay_open: bool) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::drag());
        self.cam.origin = rect.min;
        self.cam.size = rect.size();
        self.cam.ppp = ui.ctx().pixels_per_point();
        let input = Input::read(ui);

        // При открытом меню или пипетке нажатие только закрывает их и до отпускания ничего не рисует.
        if input.pressed && overlay_open && response.is_pointer_button_down_on() {
            self.swallow = true;
            egui::Popup::close_all(ui.ctx());
            self.picker = None;
        }
        let swallowed = self.swallow;
        if !input.any_down {
            self.swallow = false;
        }

        if response.hovered() {
            // Двойной ПКМ: следующий цвет.
            if input.right_click
                && !swallowed
                && let Some(p) = input.pos
                && self.pair_click.feed(input.time, p)
            {
                self.cycle_colors(1);
            }
            // Колёсико прокручивает, Ctrl+колёсико меняет масштаб у курсора.
            if input.zoom != 1.0 {
                let anchor = input.pos.unwrap_or(self.cam.center());
                self.cam.pinch(input.zoom, anchor, self.total_height());
            }
            self.cam.pan += input.scroll;
        }

        if self.gesture.is_none()
            && !swallowed
            && response.is_pointer_button_down_on()
            && let Some(p) = input.pos
        {
            self.gesture = self.begin_gesture(p, &input);
        }
        if let Some(g) = self.gesture.take() {
            self.gesture = self.update_gesture(ui.ctx(), g, &input);
        }
        self.clamp_view();

        let visible = self.visible_pages();
        let style = self.page_style();
        let (faded, hidden, live) = overlay(&self.gesture, &self.selected, &style);
        let scene = Scene { doc: &self.doc, style, faded, hidden, live };
        self.pages.update(ui.ctx(), visible.clone(), &scene);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, DESK);
        let pages = self.paint_pages(&painter, visible);
        self.draw_selection(&painter);
        self.copy_buttons(ui, rect, &pages);
        self.scrollbar(ui, rect);
        if let Some(t) = &self.toast
            && t.at.elapsed() < TOAST_TIME
        {
            let swatch = t.swatch.then(|| style.ink(self.settings.color));
            widgets::toast(ui.painter(), Pos2::new(rect.center().x, rect.bottom() - 16.0), &t.text, swatch, self.cam.ppp);
        }
        self.cursor(ui, &painter, &response, &input);
    }

    /// Листы, которые видно (хотя бы краем).
    fn visible_pages(&self) -> RangeInclusive<usize> {
        let last_page = self.num_pages() - 1;
        let first = self.doc.sheet.index_at(self.cam.to_world(self.cam.origin)[1]).min(last_page);
        let last = self.doc.sheet.index_at(self.cam.to_world(self.cam.origin + self.cam.size)[1]).clamp(first, last_page);
        first..=last
    }

    /// Листы с тенью, рамкой и номером. Возвращает их место на экране.
    fn paint_pages(&self, painter: &egui::Painter, visible: RangeInclusive<usize>) -> Vec<(usize, Rect)> {
        let s = self.cam.scale();
        let ppp = self.cam.ppp;
        let shadow = snap(5.0, ppp);
        let edge = page_edge(self.settings.dark);
        let mut rects = Vec::new();
        for i in visible {
            let Some(tex) = self.pages.texture(i) else { continue };
            let sheet = self.doc.sheet;
            let tl = snap_pos(self.cam.to_screen([0.0, sheet.top(i)]), ppp);
            let r = Rect::from_min_size(tl, Vec2::new(sheet.w(), sheet.h()) * s);
            painter.rect_filled(r.translate(Vec2::splat(shadow)), 0.0, PAGE_SHADOW);
            painter.image(tex.id(), r, FULL_UV, Color32::WHITE);
            painter.rect_stroke(r, 0.0, Stroke::new(2.0, edge), StrokeKind::Outside);
            if PAGE_GAP * s > 14.0 {
                let at = Pos2::new(r.center().x, r.bottom() + PAGE_GAP * s * 0.5 + 2.0);
                painter.text(at, Align2::CENTER_CENTER, format!("- {} -", i + 1), SMALL, WEAK);
            }
            rects.push((i, r));
        }
        rects
    }

    /// Кнопка «скопировать лист» справа от каждого листа; при прокрутке остаётся на виду.
    fn copy_buttons(&mut self, ui: &egui::Ui, rect: Rect, pages: &[(usize, Rect)]) {
        let tr = self.tr();
        let mut clicked = None;
        for &(i, r) in pages {
            let x = (r.right() + COPY_GAP).min(rect.right() - COPY_EDGE - KEY_H);
            let y = r.top().max(rect.top() + COPY_TOP).min(r.bottom() - KEY_H);
            let btn = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(KEY_H));
            let resp = widgets::icon_key_at(ui, btn, ui.scope_id().with(("copy-page", i)), &icons::COPY);
            let tip = || fill(tr.tip_copy, &[&(i + 1)]);
            widgets::name(&resp, tip);
            if resp.on_hover_ui(|ui| {
                ui.label(tip());
            })
            .clicked()
            {
                clicked = Some(i);
            }
        }
        if let Some(i) = clicked {
            // Лист как на экране: с разлиновкой и в текущем цвете листа.
            ui.ctx().copy_image(render_page(i, &Scene::plain(&self.doc, self.page_style())));
            self.set_toast(fill(tr.copied, &[&(i + 1)]));
        }
    }

    /// Полоса прокрутки справа; её можно тянуть.
    fn scrollbar(&mut self, ui: &egui::Ui, rect: Rect) {
        let total = self.total_height() * self.cam.scale() + 2.0 * MARGIN;
        let view = rect.height();
        if total <= view + 1.0 {
            return;
        }
        let track = Rect::from_min_max(Pos2::new(rect.right() - 10.0, rect.top() + 4.0), Pos2::new(rect.right() - 4.0, rect.bottom() - 4.0));
        let resp = ui.interact(track, ui.scope_id().with("scrollbar"), Sense::drag());
        if resp.dragged() {
            self.cam.pan.y -= resp.drag_delta().y * total / track.height();
            self.clamp_view();
        }
        let scrolled = MARGIN - self.cam.pan.y;
        let t0 = (scrolled / total).clamp(0.0, 1.0);
        let t1 = ((scrolled + view) / total).clamp(0.0, 1.0);
        let y0 = track.top() + t0 * track.height();
        let y1 = (track.top() + t1 * track.height()).max(y0 + 20.0).min(track.bottom());
        let p = ui.painter();
        p.rect_filled(track, 0.0, PANEL);
        let thumb = Rect::from_min_max(Pos2::new(track.left(), y0), Pos2::new(track.right(), y1));
        p.rect_filled(thumb, 0.0, if resp.dragged() || resp.hovered() { THUMB_ACTIVE } else { THUMB });
    }

    fn cursor(&self, ui: &egui::Ui, painter: &egui::Painter, response: &Response, input: &Input) {
        let ctx = ui.ctx();
        let dragging = match &self.gesture {
            Some(Gesture::Pan) => Some(CursorIcon::Grabbing),
            Some(Gesture::Transform(t)) => Some(t.cursor()),
            _ => None,
        };
        if let Some(icon) = dragging {
            ctx.set_cursor_icon(icon);
            return;
        }
        let Some(p) = input.pos.filter(|_| response.hovered()) else { return };
        let w: P = self.cam.to_world(p);
        let ppp = self.cam.ppp;
        if input.space {
            ctx.set_cursor_icon(CursorIcon::Grab);
        } else if self.tool == Tool::Select {
            ctx.set_cursor_icon(self.select_cursor(p, w));
        } else if self.tool == Tool::Eraser {
            ctx.set_cursor_icon(CursorIcon::None);
            let c = snap_pos(p, ppp);
            let r = self.settings.eraser_radius;
            // Кружок ластика контрастный к листу: тёмный на светлом, светлый на тёмном.
            let (halo, ring) = if self.settings.dark { (Color32::BLACK, TEXT) } else { (Color32::WHITE, ERASER_RING) };
            painter.circle_stroke(c, r, Stroke::new(3.0, halo));
            painter.circle_stroke(c, r, Stroke::new(1.0, ring));
        } else if self.doc.sheet.at(w).is_some() {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
            let size = self.settings.width * self.cam.scale();
            if size >= 5.0 {
                let r = Rect::from_center_size(snap_pos(p, ppp), Vec2::splat(snap(size, ppp)));
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, WEAK), StrokeKind::Outside);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Sheet, PAGE_H, PAGE_W};
    use crate::testkit::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn new_page_appears_after_writing() {
        let mut h = harness();
        assert_eq!(h.state().num_pages(), 1);
        drag(&mut h, &word(300.0, 300.0));
        assert_eq!(h.state().num_pages(), 2, "после записей появляется следующий чистый лист");
        assert!(Sheet::Portrait.stride() > PAGE_H as f32);
    }

    #[test]
    fn copy_button_puts_page_image_into_clipboard() {
        let mut h = harness();
        drag(&mut h, &word(300.0, 300.0));
        let label = fill(crate::i18n::RU.tip_copy, &[&1]);
        let at = h.get_by_label(&label).rect().center();
        h.hover_at(at);
        h.drag_at(at);
        h.step();
        h.step();
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
        h.step(); // команда «скопировать» — в выводе именно этого кадра
        let copied = h.output().platform_output.commands.iter().any(|c| {
            matches!(c, egui::OutputCommand::CopyImage(img) if img.resolution() == [PAGE_W, PAGE_H] && img.pixels().contains(&Color32::BLACK))
        });
        assert!(copied, "в буфер обмена ушла картинка листа вместе с записями");
        assert_eq!(h.state().doc.strokes.len(), 1, "нажатие на кнопку не рисует");
    }

    #[test]
    fn double_right_click_cycles_reserve_colors() {
        use crate::doc::INK_BW;
        use crate::settings::MAIN;
        let mut h = harness();
        let at = Pos2::new(600.0, 400.0);
        // Пустая очередь — листаются все цвета палитры: после чёрно-белого идёт первый основной.
        right_double_click(&mut h, at);
        assert_eq!(h.state().settings.color, MAIN[0]);
        h.state_mut().settings.color = INK_BW;
        let (red, blue, green) = (MAIN[0], MAIN[5], MAIN[3]);
        for c in [red, blue, green] {
            h.state_mut().toggle_reserve(c);
        }
        for expected in [red, blue, green, red] {
            right_double_click(&mut h, at);
            assert_eq!(h.state().settings.color, expected, "по очереди и по кругу");
        }
        assert_eq!(h.state().doc.strokes.len(), 0, "двойной ПКМ ничего не рисует");
    }

    #[test]
    fn side_mouse_buttons_cycle_colors_both_ways() {
        use crate::settings::MAIN;
        let mut h = harness();
        let (red, blue, green) = (MAIN[0], MAIN[5], MAIN[3]);
        for c in [red, blue, green] {
            h.state_mut().toggle_reserve(c);
        }
        let at = Pos2::new(600.0, 400.0);
        for (button, expected) in
            [(egui::PointerButton::Extra2, red), (egui::PointerButton::Extra2, blue), (egui::PointerButton::Extra1, red), (egui::PointerButton::Extra1, green)]
        {
            tap(&mut h, at, button);
            assert_eq!(h.state().settings.color, expected);
        }
        assert_eq!(h.state().doc.strokes.len(), 0, "боковые кнопки не рисуют");
    }

    #[test]
    fn clicking_the_page_with_a_menu_open_only_closes_the_menu() {
        let mut h = harness();
        let gear = h.get_by_label(crate::i18n::RU.gear_tip).rect().center();
        click(&mut h, gear);
        assert!(h.query_by_label(crate::i18n::RU.set_restore).is_some(), "меню открыто");
        let rendered = h.state().pages.rendered;
        click(&mut h, Pos2::new(400.0, 400.0));
        assert!(h.query_by_label(crate::i18n::RU.set_restore).is_none(), "меню закрылось");
        assert_eq!(h.state().doc.strokes.len(), 0, "точку не поставило");
        assert_eq!(h.state().pages.rendered, rendered);
        // Нажали и повели — тоже только закрыло меню, ничего не нарисовав.
        click(&mut h, gear);
        drag(&mut h, &word(300.0, 300.0));
        assert_eq!(h.state().doc.strokes.len(), 0);
        assert!(h.query_by_label(crate::i18n::RU.set_restore).is_none());
        // А следующий щелчок уже рисует.
        click(&mut h, Pos2::new(400.0, 400.0));
        assert_eq!(h.state().doc.strokes.len(), 1);
    }

    #[test]
    fn toolbar_fits_the_narrowest_window() {
        let h = harness_sized(Vec2::new(900.0, 500.0), Default::default()); // как with_min_inner_size в main.rs
        let help = h.get_by_label(crate::i18n::RU.tip_help).rect();
        assert!(help.right() <= 900.0, "кнопка «?» за краем окна: {}", help.right());
    }
}
