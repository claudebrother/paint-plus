//! Действия от кнопок панели и клавиш; выполняются в конце кадра.

use super::draw::Tool;
use super::PaintPlus;
use crate::doc::{select, Doc, Items, P};
use crate::settings::{BRUSH_SIZES, ERASER_SIZES};
use crate::view::{MARGIN, ZOOMS, ZOOM_100};
use eframe::egui::{self, Key, Modifiers, PointerButton};

pub enum Action {
    Open,
    Save,
    SaveAs,
    Export,
    Undo,
    Redo,
    Clear,
    ZoomTo(usize),
    ZoomStep(i32),
    ScrollPages(f32),
    Top,
    End,
    Tool(Tool),
    /// `[` и `]`: тоньше / толще.
    Size { thicker: bool },
    DeleteSelection,
    Nudge(P),
    Deselect,
}

impl Action {
    /// Можно ли выполнить посреди жеста мышью. Остальное пропускается: иначе жест
    /// закончился бы на уже другой доске.
    fn harmless(&self) -> bool {
        matches!(self, Self::ZoomTo(_) | Self::ZoomStep(_) | Self::ScrollPages(_) | Self::Top | Self::End | Self::Size { .. })
    }
}

impl PaintPlus {
    /// Боковые кнопки мыши: «вперёд» — следующий цвет, «назад» — предыдущий.
    pub(super) fn side_buttons(&mut self, ctx: &egui::Context) {
        let (back, forward) =
            ctx.input(|i| (i.pointer.button_pressed(PointerButton::Extra1), i.pointer.button_pressed(PointerButton::Extra2)));
        if forward {
            self.cycle_colors(1);
        }
        if back {
            self.cycle_colors(-1);
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let has_selection = !self.selected.is_empty();
        ctx.input_mut(|i| {
            let cmd = Modifiers::COMMAND;
            let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
            let mut add = |on: bool, a: Action| {
                if on {
                    actions.push(a);
                }
            };
            add(i.consume_key(cmd_shift, Key::Z) || i.consume_key(cmd, Key::Y), Action::Redo);
            add(i.consume_key(cmd, Key::Z), Action::Undo);
            add(i.consume_key(cmd_shift, Key::S), Action::SaveAs);
            add(i.consume_key(cmd, Key::S), Action::Save);
            add(i.consume_key(cmd, Key::O), Action::Open);
            add(i.consume_key(cmd, Key::E), Action::Export);
            add(i.consume_key(cmd, Key::Num0), Action::ZoomTo(ZOOM_100));
            add(i.consume_key(cmd, Key::Equals) || i.consume_key(cmd, Key::Plus), Action::ZoomStep(1));
            add(i.consume_key(cmd, Key::Minus), Action::ZoomStep(-1));
            if i.modifiers.command {
                return;
            }
            add(i.key_pressed(Key::PageDown), Action::ScrollPages(1.0));
            add(i.key_pressed(Key::PageUp), Action::ScrollPages(-1.0));
            add(i.key_pressed(Key::Home), Action::Top);
            add(i.key_pressed(Key::End), Action::End);
            for (key, tool) in [(Key::B, Tool::Brush), (Key::E, Tool::Eraser), (Key::S, Tool::Select)] {
                add(i.key_pressed(key), Action::Tool(tool));
            }
            add(i.key_pressed(Key::OpenBracket), Action::Size { thicker: false });
            add(i.key_pressed(Key::CloseBracket), Action::Size { thicker: true });
            if has_selection {
                add(i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace), Action::DeleteSelection);
                add(i.key_pressed(Key::Escape), Action::Deselect);
                let step = if i.modifiers.shift { 10.0 } else { 1.0 };
                let mut d = [0.0, 0.0];
                for (key, dx, dy) in [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)] {
                    if i.key_pressed(key) {
                        d = [d[0] + dx * step, d[1] + dy * step];
                    }
                }
                add(d != [0.0, 0.0], Action::Nudge(d));
            }
        });
    }

    pub(super) fn run_action(&mut self, action: Action) {
        if self.gesture.is_some() && !action.harmless() {
            return;
        }
        match action {
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::Clear => {
                if !self.doc.is_empty() {
                    let before = self.doc.clone();
                    self.set_doc(Doc { sheet: self.doc.sheet, ..Doc::default() });
                    self.select(Items::default());
                    self.commit(before);
                }
            }
            Action::DeleteSelection => self.delete_selection(),
            Action::Nudge(d) => self.nudge(d),
            Action::Deselect => self.select(Items::default()),
            Action::Tool(tool) => self.set_tool(tool),
            Action::Size { thicker } => {
                let step = |v: f32, list: &[f32]| -> f32 {
                    if thicker {
                        list.iter().copied().find(|&s| s > v + 0.1).unwrap_or(v)
                    } else {
                        list.iter().rev().copied().find(|&s| s < v - 0.1).unwrap_or(v)
                    }
                };
                let s = &mut self.settings;
                if self.tool == Tool::Eraser {
                    s.eraser_radius = step(s.eraser_radius, &ERASER_SIZES);
                } else {
                    s.width = step(s.width, &BRUSH_SIZES);
                }
            }
            Action::ZoomTo(idx) => self.cam.set_zoom(idx, self.cam.center(), self.total_height()),
            Action::ZoomStep(d) => {
                let idx = (self.cam.zoom_idx as i32 + d).clamp(0, ZOOMS.len() as i32 - 1) as usize;
                self.cam.set_zoom(idx, self.cam.center(), self.total_height());
            }
            Action::ScrollPages(n) => {
                self.cam.pan.y -= n * self.cam.size.y * 0.85;
                self.clamp_view();
            }
            Action::Top => {
                self.cam.pan.y = MARGIN;
                self.clamp_view();
            }
            Action::End => {
                self.cam.pan.y = -self.bottom * self.cam.scale() + self.cam.size.y * 0.3;
                self.clamp_view();
            }
            Action::Open => self.open(),
            Action::Save => self.save(),
            Action::SaveAs => self.save_as(),
            Action::Export => self.export(),
        }
    }

    fn delete_selection(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let before = self.doc.clone();
        self.set_doc(select::remove(&before, &self.selected));
        self.select(Items::default());
        self.commit(before);
    }

    /// Сдвиги стрелками подряд — один шаг отмены.
    fn nudge(&mut self, d: P) {
        if self.selected.is_empty() {
            return;
        }
        let before = self.doc.clone();
        self.set_doc(select::transform(&before, &self.selected, select::Xform::translate(d)));
        if self.nudging {
            self.doc_changed();
        } else {
            self.commit(before);
        }
        self.nudging = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use eframe::egui::Pos2;

    #[test]
    fn wheel_scrolls_only_vertically_and_stops_at_top() {
        let mut h = harness();
        let p0 = h.state().cam.pan;
        wheel(&mut h, -5.0, Modifiers::NONE);
        let p1 = h.state().cam.pan;
        assert!(p1.y < p0.y - 50.0, "колёсико вниз листает вниз: {} -> {}", p0.y, p1.y);
        assert_eq!(p1.x, p0.x, "вбок не уезжает");
        assert_eq!(h.state().cam.zoom(), 1.0);
        wheel(&mut h, 50.0, Modifiers::NONE);
        assert_eq!(h.state().cam.pan.y, MARGIN);
    }

    #[test]
    fn ctrl_wheel_zooms_in_steps() {
        let mut h = harness();
        wheel(&mut h, 3.0, Modifiers::COMMAND);
        let z = h.state().cam.zoom();
        assert!(z > 1.0 && ZOOMS.contains(&z), "масштаб ступенью: {z}");
    }

    #[test]
    fn brackets_change_width_of_brush_or_eraser() {
        let mut h = harness();
        key(&mut h, Modifiers::NONE, Key::CloseBracket);
        assert_eq!(h.state().settings.width, 5.0);
        key(&mut h, Modifiers::NONE, Key::E);
        key(&mut h, Modifiers::NONE, Key::OpenBracket);
        assert_eq!(h.state().settings.eraser_radius, 6.0);
        assert_eq!(h.state().settings.width, 5.0);
    }

    #[test]
    fn undo_redo_clear_wait_until_the_mouse_is_released() {
        let mut h = harness();
        drag(&mut h, &word(300.0, 200.0));
        // Посреди штриха: Ctrl+Z, Ctrl+Y и «очистить» не трогают доску и историю.
        let pts = word(300.0, 400.0);
        press_and_move(&mut h, &pts);
        key(&mut h, Modifiers::COMMAND, Key::Z);
        h.state_mut().run_action(Action::Clear);
        h.state_mut().run_action(Action::Redo);
        assert_eq!(h.state().doc.strokes.len(), 1, "первый штрих на месте");
        release(&mut h, *pts.last().unwrap());
        assert_eq!(h.state().doc.strokes.len(), 2);
        assert_eq!(h.state().history.len(), 2, "два штриха — два шага отмены");
        h.state().assert_pages_match_document();

        // Посреди ластика — то же: отмена стёрла бы снимок, который ластик запомнил.
        key(&mut h, Modifiers::NONE, Key::E);
        let line = [Pos2::new(250.0, 400.0), Pos2::new(500.0, 400.0)];
        press_and_move(&mut h, &line);
        assert_eq!(h.state().doc.strokes.len(), 1, "второе слово стирается");
        key(&mut h, Modifiers::COMMAND, Key::Z);
        release(&mut h, line[1]);
        assert_eq!(h.state().doc.strokes.len(), 1);
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.strokes.len(), 2, "стирание — один шаг отмены");
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.strokes.len(), 1);
        h.run_steps(2);
        h.state().assert_pages_match_document();
    }

    #[test]
    fn page_keys_scroll_and_zoom_keys_step() {
        let mut h = harness();
        for _ in 0..3 {
            drag(&mut h, &word(300.0, 700.0));
            h.state_mut().run_action(Action::ScrollPages(1.0));
            h.run_steps(2);
        }
        let deep = h.state().cam.pan.y;
        assert!(deep < 0.0);
        key(&mut h, Modifiers::NONE, Key::Home);
        assert_eq!(h.state().cam.pan.y, MARGIN);
        key(&mut h, Modifiers::COMMAND, Key::Equals);
        assert_eq!(h.state().cam.zoom_idx, ZOOM_100 + 1);
        key(&mut h, Modifiers::COMMAND, Key::Num0);
        assert_eq!(h.state().cam.zoom_idx, ZOOM_100);
    }
}
