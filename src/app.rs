//! Состояние программы и порядок кадра: клавиши, панель, доска (жест мыши, листы, курсор),
//! пипетка, вставка картинок, действия, автосохранение.

mod actions;
mod canvas;
mod draw;
mod files;
mod palette;
mod selection;
mod toolbar;

use crate::doc::{changed_area, history::History, Doc, Ink, Items, Picture};
use crate::i18n::{Lang, Tr};
use crate::render::cache::PageCache;
use crate::render::{PageStyle, Sheet};
use crate::settings::{Paths, Settings};
use crate::ui::theme::OUTLINE;
use crate::ui::widgets::KEY_H;
use crate::view::Camera;
use draw::{Gesture, PairClick, Tool};
use eframe::egui::{self, Stroke};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Сколько показывается уведомление.
const TOAST_TIME: Duration = Duration::from_millis(2500);

struct Toast {
    text: String,
    /// Показать образец текущего цвета.
    swatch: bool,
    at: Instant,
}

pub struct PaintPlus {
    doc: Doc,
    history: History,
    /// Последнее изменение было сдвигом стрелками: следующие сдвиги войдут в тот же шаг отмены.
    nudging: bool,
    /// Кэш `Doc::bottom`: его спрашивают много раз за кадр.
    bottom: f32,
    settings: Settings,
    /// Какими настройки лежат в файле.
    saved_settings: Settings,

    tool: Tool,
    gesture: Option<Gesture>,
    /// Выделенное. Не сохраняется в файл и не попадает в историю отмены.
    selected: Items,

    cam: Camera,
    pages: PageCache,
    /// Тема и разлиновка, с которыми нарисованы листы.
    drawn_style: PageStyle,

    picker: Option<palette::Picker>,
    toast: Option<Toast>,
    /// Нажатие, которое закрыло меню или пипетку: до отпускания оно ничего не делает на доске.
    swallow: bool,
    pair_click: PairClick,
    paste: selection::PasteState,

    paths: Paths,
    /// Открытый файл доски.
    file: Option<PathBuf>,
    autosave: files::Autosave,
}

impl PaintPlus {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::ui::theme::install(&cc.egui_ctx);
        Self::with_paths(Paths::from_env(), Lang::from_system())
    }

    /// `lang` — язык, если в настройках его ещё не выбирали.
    pub(crate) fn with_paths(paths: Paths, lang: Lang) -> Self {
        let saved_settings = Settings::load(paths.data.as_deref());
        let mut settings = saved_settings.clone();
        settings.lang.get_or_insert(lang);
        let style = PageStyle::new(settings.dark, settings.bg);
        let mut app = Self {
            doc: Doc::default(),
            history: History::default(),
            nudging: false,
            bottom: 0.0,
            settings,
            saved_settings,
            tool: Tool::Brush,
            gesture: None,
            selected: Items::default(),
            cam: Camera::default(),
            pages: PageCache::default(),
            drawn_style: style,
            picker: None,
            toast: None,
            swallow: false,
            pair_click: PairClick::default(),
            paste: selection::PasteState::default(),
            paths,
            file: None,
            autosave: files::Autosave::default(),
        };
        app.restore_last_board();
        app
    }

    fn tr(&self) -> &'static Tr {
        self.settings.lang().tr()
    }

    fn page_style(&self) -> PageStyle {
        PageStyle::new(self.settings.dark, self.settings.bg)
    }

    /// Сколько листов: все с записями + один чистый в конце.
    fn num_pages(&self) -> usize {
        if self.doc.is_empty() { 1 } else { self.doc.sheet.index_at(self.bottom) + 2 }
    }

    fn total_height(&self) -> f32 {
        self.doc.sheet.height(self.num_pages())
    }

    fn clamp_view(&mut self) {
        self.cam.page_w = self.doc.sheet.w();
        self.cam.clamp(self.total_height());
    }

    fn set_toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), swatch: false, at: Instant::now() });
    }

    // --------------------------------------------------------- доска и история

    /// Доска изменилась: пересчитать нижний край и запланировать автосохранение.
    fn doc_changed(&mut self) {
        self.bottom = self.doc.bottom();
        self.autosave.touch();
    }

    /// Изменение сделано; `before` — доска до него (один шаг отмены).
    fn commit(&mut self, before: Doc) {
        self.history.push(before);
        self.nudging = false;
        self.doc_changed();
    }

    /// Заменяет доску; листы перерисовываются только там, где что-то поменялось.
    fn set_doc(&mut self, doc: Doc) {
        if let Some(r) = changed_area(&self.doc, &doc) {
            self.pages.invalidate(r);
        }
        self.doc = doc;
    }

    /// Листы не перерисовываются: штрих на них уже нарисован.
    fn add_ink(&mut self, ink: Ink) {
        let before = self.doc.clone();
        self.doc.strokes.push(Arc::new(ink));
        self.commit(before);
    }

    /// Меняет формат листов (один шаг отмены). Записи и картинки остаются на своём листе
    /// на том же месте от его левого верхнего угла. Что не влезло в новый лист, не видно,
    /// но не пропадает: вернёте прежний формат — появится.
    fn set_sheet(&mut self, sheet: Sheet) {
        let old = self.doc.sheet;
        if sheet == old {
            return;
        }
        let before = self.doc.clone();
        // На каком листе вещь — по её середине; сдвиг — насколько переехал верх этого листа.
        let shift = |r: egui::Rect| {
            let i = old.index_at(r.center().y);
            (i, sheet.top(i) - old.top(i))
        };
        let mut clipped = false;
        for s in &mut self.doc.strokes {
            let (i, dy) = shift(s.rect());
            if dy != 0.0 {
                *s = Arc::new(Ink::new(s.points.iter().map(|p| [p[0], p[1] + dy]).collect(), s.color, s.width));
            }
            clipped |= !sheet.rect(i).contains_rect(s.rect().shrink(s.width * 0.5));
        }
        for p in &mut self.doc.pictures {
            let (i, dy) = shift(p.rect());
            if dy != 0.0 {
                *p = Picture::new([p.pos[0], p.pos[1] + dy], p.size, p.src.clone());
            }
            clipped |= !sheet.rect(i).contains_rect(p.rect());
        }
        self.doc.sheet = sheet;
        self.select(Items::default());
        self.pages.invalidate_all();
        self.commit(before);
        if clipped {
            self.set_toast(self.tr().sheet_clipped);
        }
    }

    /// Убирает штрихи `indices` (по возрастанию).
    fn remove_strokes(&mut self, indices: &[usize]) {
        let before = self.doc.clone();
        let mut k = 0;
        self.doc.strokes.retain(|s| {
            let gone = indices.binary_search(&k).is_ok();
            k += 1;
            if gone {
                self.pages.invalidate(s.rect());
            }
            !gone
        });
        self.commit(before);
    }

    fn undo(&mut self) {
        if let Some(old) = self.history.undo(&mut self.doc) {
            if let Some(r) = changed_area(old, &self.doc) {
                self.pages.invalidate(r);
            }
            self.after_history_step();
        }
    }

    fn redo(&mut self) {
        if let Some(old) = self.history.redo(&mut self.doc) {
            if let Some(r) = changed_area(old, &self.doc) {
                self.pages.invalidate(r);
            }
            self.after_history_step();
        }
    }

    fn after_history_step(&mut self) {
        self.select(Items::default());
        self.doc_changed();
    }

    fn set_tool(&mut self, tool: Tool) {
        if tool != Tool::Select {
            self.select(Items::default());
        }
        self.tool = tool;
    }

    fn select(&mut self, items: Items) {
        self.selected = items;
        self.nudging = false;
    }

    /// Листы совпадают с тем, что нарисовалось бы с нуля (проверка для тестов).
    #[cfg(test)]
    fn assert_pages_match_document(&self) {
        use crate::render::page::render_page;
        assert!(self.pages.is_settled(), "остались неотрисованные изменения");
        let style = self.page_style();
        let (faded, hidden, live) = canvas::overlay(&self.gesture, &self.selected, &style);
        let scene = crate::render::page::Scene { doc: &self.doc, style, faded, hidden, live };
        for (i, img) in self.pages.cached() {
            let full = render_page(i, &scene);
            let diff = img.pixels().iter().zip(full.pixels()).filter(|(a, b)| a != b).count();
            assert_eq!(diff, 0, "лист {i}: {diff} пикселей не совпадают с полной перерисовкой");
        }
    }
}

impl eframe::App for PaintPlus {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Если меню или пипетка открыты с прошлого кадра, нажатие по доске только закроет их.
        let overlay_open = egui::Popup::is_any_open(&ctx) || self.picker.is_some();
        let style = self.page_style();
        if self.drawn_style != style {
            self.drawn_style = style;
            self.pages.invalidate_all();
        }

        let mut actions = Vec::new();
        self.side_buttons(&ctx);
        self.shortcuts(&ctx, &mut actions);

        let bar = egui::Frame::new().fill(crate::ui::theme::PANEL).inner_margin(egui::Margin::symmetric(8, 5));
        // Фиксированная высота: одна строка клавиш, без переносов.
        let bar_rect = egui::Panel::top("toolbar")
            .frame(bar)
            .exact_size(KEY_H + 10.0)
            .resizable(false)
            .show(ui, |ui| self.toolbar(ui, &mut actions))
            .response
            .rect;
        ui.painter().hline(bar_rect.x_range(), bar_rect.bottom() - 0.5, Stroke::new(1.0, OUTLINE));

        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui, overlay_open));
        self.picker_popup(&ctx);
        self.take_pictures(&ctx);

        for a in actions {
            self.run_action(a);
        }

        self.autosave_tick(&ctx);
        if let Some(t) = &self.toast {
            let left = TOAST_TIME.saturating_sub(t.at.elapsed());
            if !left.is_zero() {
                ctx.request_repaint_after(left);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_on_exit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::actions::Action;
    use crate::testkit::*;

    #[test]
    fn writing_on_the_last_page_adds_a_clean_one_at_once() {
        let mut app = app();
        assert_eq!(app.num_pages(), 1);
        app.add_ink(Ink::new(vec![[100.0, 100.0]], egui::Color32::BLACK, 3.0));
        assert_eq!(app.num_pages(), 2);
        app.add_ink(Ink::new(vec![[100.0, Sheet::Portrait.stride() + 100.0]], egui::Color32::BLACK, 3.0));
        assert_eq!(app.num_pages(), 3, "чистый лист появился сразу, а не после следующего штриха");
    }

    #[test]
    fn interface_is_always_dark_theme_changes_only_the_page() {
        let mut h = harness();
        assert_eq!(h.ctx.theme(), egui::Theme::Dark, "интерфейс тёмный с самого начала");
        drag(&mut h, &word(300.0, 300.0));
        h.state_mut().settings.dark = true;
        h.run_steps(2);
        assert_eq!(h.ctx.theme(), egui::Theme::Dark);
        let page = h.state().pages.image(0).unwrap();
        assert_eq!(page.pixels()[5], PageStyle::new(true, crate::render::Background::Grid).paper, "лист потемнел");
        assert!(page.pixels().contains(&egui::Color32::WHITE), "на тёмном листе инвертивный — белый");
        h.state().assert_pages_match_document();
    }

    #[test]
    fn toolbar_does_not_jump() {
        let mut h = harness();
        let top = h.state().cam.origin.y;
        for tool in [Tool::Eraser, Tool::Brush, Tool::Select] {
            h.state_mut().tool = tool;
            h.run_steps(2);
            assert_eq!(h.state().cam.origin.y, top, "панель не меняет высоту");
        }
        for d in [1, 1, 1, -1, -1, -1, -1, -1] {
            h.state_mut().run_action(Action::ZoomStep(d));
            h.run_steps(2);
            assert_eq!(h.state().cam.origin.y, top);
        }
    }
}
