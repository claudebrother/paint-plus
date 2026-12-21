//! Палитра (чёрно-белый квадрат, 8 основных цветов, 8 своих), очередь цветов и пипетка.

use super::{PaintPlus, Toast, Tool};
use crate::doc::INK_BW;
use crate::i18n::fill;
use crate::settings::{CUSTOM_SLOTS, MAIN};
use crate::ui::picker::{color_picker, hsv_to_rgb, rgb_to_hsv, PICKER_W};
use crate::ui::widgets::{self, Look, PALETTE_H, SWATCH};
use eframe::egui::{self, Color32, Rect, Response, Sense, Ui, Vec2};
use std::time::Instant;

/// Отступ рядов от левого края палитры и шаг квадратиков.
const ROWS_X: f32 = PALETTE_H + 7.0;
const STEP_X: f32 = SWATCH + 3.0;
const STEP_Y: f32 = SWATCH + 1.0;
const PALETTE_W: f32 = ROWS_X + STEP_X * MAIN.len() as f32 - 3.0;

pub struct Picker {
    slot: usize,
    hsv: [f32; 3],
    /// Слот, под которым показана пипетка.
    under: Rect,
}

/// Что сделали с палитрой за кадр.
#[derive(Default)]
struct Clicks {
    picked: Option<Color32>,
    queue: Option<Color32>,
    edit: Option<(usize, Rect)>,
}

impl PaintPlus {
    pub(super) fn palette(&mut self, ui: &mut Ui) {
        let tr = self.tr();
        let style = self.page_style();
        let ppp = ui.ctx().pixels_per_point();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(PALETTE_W, PALETTE_H), Sense::hover());
        let queued = |c: Color32| self.settings.reserve.iter().position(|&r| r == c);
        let mut clicks = Clicks::default();
        // Слот, чья пипетка открыта, подсвечен, как клавиша с открытым меню.
        let editing = self.picker.as_ref().map(|p| p.slot);
        // `open` — у этого квадратика открыта пипетка.
        let swatch = |ui: &Ui, id: usize, r: Rect, color: Color32, open: bool, clicks: &mut Clicks| -> Response {
            let resp = ui.interact(r, ui.scope_id().with(("swatch", id)), Sense::click());
            let look = Look::new(resp.hovered() || open, self.settings.color == color, true);
            widgets::swatch(ui.painter(), r, style.ink(color), look, queued(color), ppp);
            if resp.clicked() {
                clicks.picked = Some(color);
            }
            if resp.secondary_clicked() {
                clicks.queue = Some(color);
            }
            resp
        };

        let bw = Rect::from_min_size(rect.min, Vec2::splat(PALETTE_H));
        swatch(ui, 0, bw, INK_BW, false, &mut clicks).on_hover_text(tr.tip_bw);
        let cell = |row: usize, k: usize| {
            Rect::from_min_size(rect.min + Vec2::new(ROWS_X + k as f32 * STEP_X, row as f32 * STEP_Y), Vec2::splat(SWATCH))
        };
        for (k, color) in MAIN.into_iter().enumerate() {
            let resp = swatch(ui, 1 + k, cell(0, k), color, false, &mut clicks);
            widgets::name(&resp, || tr.colors[k].to_owned());
            resp.on_hover_text(tr.colors[k]);
        }
        let shift = ui.input(|i| i.modifiers.shift);
        for slot in 0..CUSTOM_SLOTS {
            let r = cell(1, slot);
            match self.settings.custom[slot] {
                None => {
                    let resp = ui.interact(r, ui.scope_id().with(("slot", slot)), Sense::click());
                    widgets::empty_slot(ui.painter(), r, Look::new(resp.hovered() || editing == Some(slot), false, true), ppp);
                    widgets::name(&resp, || tr.tip_empty_slot.to_owned());
                    if resp.on_hover_text(tr.tip_empty_slot).clicked() {
                        clicks.edit = Some((slot, r));
                    }
                }
                Some(color) => {
                    let resp = swatch(ui, 1 + MAIN.len() + slot, r, color, editing == Some(slot), &mut clicks).on_hover_text(tr.tip_custom);
                    if resp.double_clicked() || (resp.clicked() && shift) {
                        clicks.picked = None;
                        clicks.edit = Some((slot, r));
                    }
                }
            }
        }

        if let Some(color) = clicks.picked {
            self.use_color(color);
        }
        if let Some(color) = clicks.queue {
            self.toggle_reserve(color);
        }
        if let Some((slot, under)) = clicks.edit {
            self.open_picker(slot, under);
        }
    }

    /// Выбор цвета переключает ластик и выделение на кисть (но не посреди жеста).
    pub(super) fn use_color(&mut self, color: Color32) {
        self.settings.color = color;
        if matches!(self.tool, Tool::Eraser | Tool::Select) && self.gesture.is_none() {
            self.set_tool(Tool::Brush);
        }
    }

    /// ПКМ по цвету палитры: добавить в конец очереди или убрать из неё. Номер в очереди
    /// виден на самом квадратике, поэтому без уведомления.
    pub(super) fn toggle_reserve(&mut self, color: Color32) {
        let reserve = &mut self.settings.reserve;
        match reserve.iter().position(|&c| c == color) {
            Some(i) => {
                reserve.remove(i);
            }
            None => reserve.push(color),
        }
    }

    /// Чёрно-белый, восемь основных и заданные свои.
    fn all_colors(&self) -> Vec<Color32> {
        std::iter::once(INK_BW).chain(MAIN).chain(self.settings.custom.iter().flatten().copied()).collect()
    }

    /// Следующий (`step = 1`) или предыдущий (`step = -1`) цвет по кругу: из очереди,
    /// а если она пуста, из всей палитры.
    pub(super) fn cycle_colors(&mut self, step: i32) {
        let list = if self.settings.reserve.is_empty() { self.all_colors() } else { self.settings.reserve.clone() };
        let len = list.len() as i32;
        let next = match list.iter().position(|&c| c == self.settings.color) {
            Some(i) => (i as i32 + step).rem_euclid(len),
            None if step >= 0 => 0,
            None => len - 1,
        } as usize;
        self.use_color(list[next]);
        self.toast = Some(Toast { text: fill(self.tr().color_n_of, &[&(next + 1), &list.len()]), swatch: true, at: Instant::now() });
    }

    pub(super) fn open_picker(&mut self, slot: usize, under: Rect) {
        let start = self.settings.custom[slot].unwrap_or(self.settings.color);
        self.picker = Some(Picker { slot, hsv: rgb_to_hsv(start), under });
    }

    /// Закрывается кнопкой «Готово», Esc или щелчком мимо.
    pub(super) fn picker_popup(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.picker.take() else { return };
        let tr = self.tr();
        let mut open = true;
        let mut changed = None;
        let mut clear = false;
        // У каждого слота своя пипетка: щелчок по другому слоту переключает её, а не закрывает.
        egui::Popup::new(egui::Id::unique(("color-picker", picker.slot)), ctx.clone(), picker.under, egui::LayerId::background())
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(PICKER_W);
                widgets::header(ui, &fill(tr.custom_n, &[&(picker.slot + 1)]));
                ui.add_space(4.0);
                if color_picker(ui, &mut picker.hsv) {
                    changed = Some(hsv_to_rgb(picker.hsv));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if self.settings.custom[picker.slot].is_some() && widgets::text_button(ui, tr.remove).clicked() {
                        clear = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::text_button(ui, tr.done).clicked() {
                            ui.close();
                        }
                    });
                });
            });
        if let Some(c) = changed {
            self.set_custom(picker.slot, Some(c));
            self.use_color(c);
        }
        if clear {
            self.set_custom(picker.slot, None);
            open = false;
        }
        if open {
            self.picker = Some(picker);
        }
    }

    /// Меняет свой цвет в слоте; в очереди он меняется вместе со слотом.
    fn set_custom(&mut self, slot: usize, color: Option<Color32>) {
        let s = &mut self.settings;
        if let Some(old) = std::mem::replace(&mut s.custom[slot], color)
            && let Some(i) = s.reserve.iter().position(|&c| c == old)
        {
            match color.filter(|c| !s.reserve.contains(c)) {
                Some(c) => s.reserve[i] = c,
                None => {
                    s.reserve.remove(i);
                }
            }
        }
    }
}

/// Где на экране слот `slot` (для тестов: палитра стоит в панели одна).
#[cfg(test)]
pub(super) fn slot_center(h: &crate::testkit::App, slot: usize) -> egui::Pos2 {
    use egui_kittest::kittest::Queryable;
    let red = h.get_by_label(crate::i18n::RU.colors[0]).rect();
    egui::Pos2::new(red.center().x + slot as f32 * STEP_X, red.center().y + STEP_Y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use eframe::egui::Pos2;

    #[test]
    fn without_queue_cycles_through_whole_palette_including_custom_slots() {
        let mut app = app();
        let mine = Color32::from_rgb(10, 200, 180);
        app.settings.custom[2] = Some(mine);
        assert_eq!(app.all_colors().len(), 1 + MAIN.len() + 1);
        assert_eq!(app.settings.color, INK_BW);
        app.cycle_colors(-1);
        assert_eq!(app.settings.color, mine, "назад от чёрно-белого — последний свой цвет");
        app.cycle_colors(1);
        assert_eq!(app.settings.color, INK_BW);
        app.cycle_colors(1);
        assert_eq!(app.settings.color, MAIN[0]);
    }

    #[test]
    fn palette_clicks_pick_and_queue_colors() {
        let mut h = harness();
        let red = slot_center(&h, 0) - Vec2::new(0.0, STEP_Y);
        click(&mut h, red);
        assert_eq!(h.state().settings.color, MAIN[0]);
        h.hover_at(red);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: red, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        }
        h.step();
        h.run_steps(2);
        assert_eq!(h.state().settings.reserve, vec![MAIN[0]], "ПКМ — в очередь");
        assert_eq!(h.state().doc.strokes.len(), 0);
    }

    #[test]
    fn picker_assigns_color_to_slot_and_closes_on_click_outside() {
        let mut h = harness();
        let slot = slot_center(&h, 3);
        click(&mut h, slot);
        assert!(h.state().picker.is_some(), "пустой слот открыл пипетку");
        h.run_steps(2);
        let under = h.state().picker.as_ref().unwrap().under;
        // Клик в квадрат цветов (правая верхняя часть — насыщенный яркий цвет).
        // Окно — сразу под слотом; внутри отступ и рамка, как у всех окон.
        let inset = crate::ui::theme::PAD + 1.0;
        let corner = Pos2::new(under.left(), under.bottom());
        let label_h = 30.0; // подпись «Свой цвет N» и строка с цифрами
        click(&mut h, corner + Vec2::new(inset + 190.0, inset + label_h + 40.0));
        let slot = h.state().settings.custom[3].expect("слоту назначен цвет");
        assert_eq!(h.state().settings.color, slot, "назначенный цвет сразу выбран");
        assert!(h.state().picker.is_some(), "пипетка ещё открыта");
        // Клик по листу — закрывается и точку не ставит.
        click(&mut h, Pos2::new(600.0, 600.0));
        assert!(h.state().picker.is_none());
        assert_eq!(h.state().settings.custom[3], Some(slot), "цвет в слоте остался");
        assert_eq!(h.state().doc.strokes.len(), 0, "клик по листу только закрыл пипетку, точку не поставил");
    }

    #[test]
    fn editing_a_custom_color_updates_the_queue() {
        let mut app = app();
        let (a, b) = (Color32::from_rgb(1, 2, 3), Color32::from_rgb(4, 5, 6));
        app.set_custom(0, Some(a));
        app.toggle_reserve(a);
        app.set_custom(0, Some(b));
        assert_eq!(app.settings.reserve, vec![b], "в очереди — новый цвет слота");
        app.set_custom(0, None);
        assert!(app.settings.reserve.is_empty(), "убрали слот — убрали из очереди");
    }

    #[test]
    fn custom_slots_are_remembered() {
        let dir = TempDir::new("custom-slots");
        let paths = crate::settings::Paths { data: Some(dir.to_path_buf()), saves: None };
        let mine = Color32::from_rgb(120, 40, 200);
        let mut app = crate::app::PaintPlus::with_paths(paths.clone(), crate::i18n::Lang::Ru);
        app.settings.custom[5] = Some(mine);
        app.autosave_now();
        let again = crate::app::PaintPlus::with_paths(paths, crate::i18n::Lang::Ru);
        assert_eq!(again.settings.custom[5], Some(mine));
        assert_eq!(again.settings.custom.iter().flatten().count(), 1);
    }
}
