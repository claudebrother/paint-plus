//! Инструмент «Выделение» (лассо, перенос и растяжение поднятым слоем, рамка с ручками)
//! и вставка картинок через Ctrl+V и перетаскиванием файлов.

use super::draw::{Gesture, Input, Tool};
use super::PaintPlus;
use crate::doc::select::{self, Xform};
use crate::doc::{Items, Picture, Source, P};
use crate::i18n::fill;
use crate::render::page::render_items;
use crate::render::{page_index, page_top, PAGE_H, PAGE_W};
use crate::ui::widgets::{self, HANDLE_REACH};
use eframe::egui::{self, Color32, ColorImage, CursorIcon, Key, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use std::path::PathBuf;
use std::sync::Arc;

/// Самая большая сторона поднятого слоя (огромное выделение поднимается уменьшенным).
const LAYER_MAX: usize = 4096;
/// Поля по бокам листа для слишком широкой картинки.
const INSERT_MARGIN: f32 = 40.0;
/// Сдвиг «лесенкой» для нескольких картинок сразу.
const CASCADE: f32 = 24.0;
/// На сколько экранных px можно промахнуться мимо штриха, щёлкая по нему.
const HIT_TOL: f32 = 4.0;
const FULL_UV: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

/// Выделенное, поднятое с листов на время перетаскивания: одна текстура, которую двигают
/// и растягивают, вместо перерисовки листов в каждом кадре.
pub struct Layer {
    tex: TextureHandle,
    /// Где лежит (мировые координаты, до переноса).
    rect: Rect,
}

/// Перенос (`corner` — None) или растяжение за угол `corner` выделенного.
pub struct Transform {
    grab: P,
    corner: Option<usize>,
    /// Рамка выделенного в момент нажатия.
    rect: Rect,
    xf: Xform,
    layer: Option<Layer>,
}

impl Transform {
    pub fn is_lifted(&self) -> bool {
        self.layer.is_some()
    }

    pub fn cursor(&self) -> CursorIcon {
        self.corner.map_or(CursorIcon::Move, resize_cursor)
    }
}

/// Ctrl+V за несколько кадров (см. `take_pictures`).
#[derive(Default)]
pub struct PasteState {
    v_down: bool,
    pasted: bool,
}

impl PaintPlus {
    /// Рамка выделенного (мировые координаты).
    pub(super) fn selection_rect(&self) -> Option<Rect> {
        select::bounds(&self.doc, &self.selected)
    }

    /// Нажатие инструментом «Выделение» в точке `p` (экран) / `w` (мир). Угол рамки: растянуть;
    /// внутри рамки: перенести; штрих или картинка: выделить и сразу тащить; пустое место: лассо.
    pub(super) fn start_select(&mut self, p: Pos2, w: P) -> Gesture {
        let grab = |rect, corner| Gesture::Transform(Transform { grab: w, corner, rect, xf: Xform::IDENTITY, layer: None });
        if let Some(r) = self.selection_rect() {
            if let Some(c) = handle_at(self.cam.rect_to_screen(r), p) {
                return grab(r, Some(c));
            }
            if r.contains(Pos2::new(w[0], w[1])) {
                return grab(r, None);
            }
        }
        let hit = select::hit(&self.doc, w, HIT_TOL / self.cam.scale()).unwrap_or_default();
        self.select(hit);
        match self.selection_rect() {
            Some(r) => grab(r, None),
            None => Gesture::Lasso { pts: vec![w] },
        }
    }

    pub(super) fn update_lasso(&mut self, mut pts: Vec<P>, w: Option<P>, down: bool) -> Option<Gesture> {
        let scale = self.cam.scale();
        // Точка добавляется, когда мышь отошла хотя бы на 2 экранных px.
        if let Some(w) = w
            && pts.last().is_none_or(|l| (w[0] - l[0]).hypot(w[1] - l[1]) * scale >= 2.0)
        {
            pts.push(w);
        }
        if down {
            return Some(Gesture::Lasso { pts });
        }
        // Щелчок по пустому месту: выделение уже снято в `start_select`.
        let (min, max) = crate::doc::ink::bounds(&pts);
        if (max[0] - min[0]).max(max[1] - min[1]) * scale >= 3.0 {
            self.select(select::pick(&self.doc, &pts));
        }
        None
    }

    pub(super) fn update_transform(&mut self, ctx: &egui::Context, mut t: Transform, w: Option<P>, input: &Input) -> Option<Gesture> {
        if let Some(w) = w {
            t.xf = match t.corner {
                // Перенос на целые пиксели: штрихи остаются точно такими же.
                None => Xform::translate([(w[0] - t.grab[0]).round(), (w[1] - t.grab[1]).round()]),
                // С Shift пропорции сохраняются.
                Some(c) => select::scale_by_corner(&self.doc, &self.selected, t.rect, c, w, input.shift),
            };
        }
        if t.layer.is_none() && !t.xf.is_identity() {
            t.layer = self.lift(ctx);
        }
        if input.primary {
            return Some(Gesture::Transform(t));
        }
        // Весь перенос или растяжение — один шаг отмены.
        if !t.xf.is_identity() && !self.selected.is_empty() {
            let before = self.doc.clone();
            self.set_doc(select::transform(&before, &self.selected, t.xf));
            self.commit(before);
        } else if t.layer.is_some()
            && let Some(r) = self.selection_rect()
        {
            self.pages.invalidate(r); // вернуть выделенное на листы
        }
        None
    }

    /// Поднимает выделенное с листов: рисует его один раз в отдельную текстуру и прячет
    /// с листов. Дальше, пока тащат, двигается только текстура.
    fn lift(&mut self, ctx: &egui::Context) -> Option<Layer> {
        let r = self.selection_rect()?;
        // Целые пиксели с запасом в 1 px: кисть может выходить за габариты штриха.
        let min = [r.min.x.floor() - 1.0, r.min.y.floor() - 1.0];
        let max = [r.max.x.ceil() + 1.0, r.max.y.ceil() + 1.0];
        let (w, h) = (max[0] - min[0], max[1] - min[1]);
        let limit = ctx.input(|i| i.max_texture_side).min(LAYER_MAX);
        let scale = (limit as f32 / w.max(h)).min(1.0);
        let size = [((w * scale).ceil() as usize).clamp(1, limit), ((h * scale).ceil() as usize).clamp(1, limit)];
        let img = render_items(&self.doc, &self.selected, min, size, scale, &self.page_style());
        self.pages.invalidate(r);
        Some(Layer {
            tex: ctx.load_texture("selection", img, TextureOptions::NEAREST),
            rect: Rect::from_min_max(Pos2::new(min[0], min[1]), Pos2::new(max[0], max[1])),
        })
    }

    /// Курсор инструмента «Выделение» над точкой `p` (экран) / `w` (мир).
    pub(super) fn select_cursor(&self, p: Pos2, w: P) -> CursorIcon {
        let sel = self.selection_rect();
        if let Some(c) = sel.and_then(|r| handle_at(self.cam.rect_to_screen(r), p)) {
            resize_cursor(c)
        } else if self.gesture.is_none()
            && (sel.is_some_and(|r| r.contains(Pos2::new(w[0], w[1]))) || select::hit(&self.doc, w, HIT_TOL / self.cam.scale()).is_some())
        {
            CursorIcon::Move
        } else {
            CursorIcon::Crosshair
        }
    }

    /// Выделение на экране: поднятый слой (пока тащат), пунктирная рамка и ручки по углам,
    /// а во время лассо — само лассо.
    pub(super) fn draw_selection(&self, painter: &egui::Painter) {
        let ppp = self.cam.ppp;
        let mut xf = Xform::IDENTITY;
        match &self.gesture {
            Some(Gesture::Lasso { pts }) => {
                let screen: Vec<Pos2> = pts.iter().map(|&p| self.cam.to_screen(p)).collect();
                widgets::dashed_path(painter, &screen, ppp);
                return;
            }
            Some(Gesture::Transform(t)) => {
                xf = t.xf;
                if let Some(layer) = &t.layer {
                    painter.image(layer.tex.id(), self.cam.rect_to_screen(xf.apply_rect(layer.rect)), FULL_UV, Color32::WHITE);
                }
            }
            _ => {}
        }
        let Some(r) = self.selection_rect() else { return };
        // Рамка снаружи, чтобы не закрывать выделенное.
        let r = self.cam.rect_to_screen(xf.apply_rect(r)).expand(1.0 / ppp);
        widgets::selection_frame(painter, r, ppp);
    }

    // ------------------------------------------------------------- картинки

    /// Вставляет картинки и выделяет их, как в Paint. `at` — точка, куда бросили файлы;
    /// без неё картинка встаёт в середину видимой части листа. Несколько картинок ложатся
    /// лесенкой; вся вставка — один шаг отмены.
    fn insert_pictures(&mut self, sources: Vec<Arc<Source>>, at: Option<Pos2>) {
        if sources.is_empty() {
            return;
        }
        let view = self.cam.visible();
        let center = match at {
            Some(p) => self.cam.world_pos(p),
            None => {
                let c = self.cam.world_pos(self.cam.center());
                let sheet = Rect::from_min_size(Pos2::new(0.0, page_top(page_index(c.y))), Vec2::new(PAGE_W as f32, PAGE_H as f32));
                let visible = sheet.intersect(view);
                if visible.is_positive() { visible.center() } else { c }
            }
        };
        let before = self.doc.clone();
        let first = self.doc.pictures.len();
        for (k, src) in sources.into_iter().enumerate() {
            let [w, h] = src.pixels.resolution().map(|v| v as f32);
            // Картинку шире листа уменьшаем до ширины листа с полями, но никогда не увеличиваем.
            let fit = ((PAGE_W as f32 - 2.0 * INSERT_MARGIN) / w).min(1.0);
            let size = [w * fit, h * fit];
            let c = center + Vec2::splat(k as f32 * CASCADE);
            let x = (c.x - size[0] * 0.5).clamp(0.0, (PAGE_W as f32 - size[0]).max(0.0));
            // Высокая картинка встаёт верхним краем не выше верха экрана.
            let y = (c.y - size[1] * 0.5).max(view.top()).max(0.0);
            let pic = Picture::new([x, y], size, src);
            self.pages.invalidate(pic.rect());
            self.doc.pictures.push(pic);
        }
        let inserted = (first..self.doc.pictures.len()).collect();
        self.commit(before);
        self.set_tool(Tool::Select);
        self.select(Items { strokes: Vec::new(), pictures: inserted });
    }

    /// Картинка из буфера обмена (в тестах — любая).
    pub(super) fn insert_image(&mut self, img: &ColorImage, at: Option<Pos2>) {
        match Source::from_pixels(img) {
            Ok(src) => self.insert_pictures(vec![Arc::new(src)], at),
            Err(e) => self.set_toast(fill(self.tr().picture_failed, &[&e])),
        }
    }

    /// Картинки из файлов (путь, содержимое). Имена непрочитанных файлов — одним уведомлением.
    fn insert_files(&mut self, files: Vec<(PathBuf, Result<Vec<u8>, String>)>, at: Option<Pos2>) {
        let mut sources = Vec::new();
        let mut failed = Vec::new();
        for (path, bytes) in files {
            match bytes.and_then(Source::decode) {
                Ok(src) => sources.push(Arc::new(src)),
                Err(_) => failed.push(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
            }
        }
        self.insert_pictures(sources, at);
        if !failed.is_empty() {
            self.set_toast(fill(self.tr().picture_failed, &[&failed.join(", ")]));
        }
    }

    /// Ctrl+V и файлы, брошенные в окно.
    pub(super) fn take_pictures(&mut self, ctx: &egui::Context) {
        if self.gesture.is_some() {
            return; // посреди жеста ничего не вставляем
        }
        let (images, text, v_pressed, v_released, dropped) = ctx.input(|i| {
            let mut images = Vec::new();
            let mut text = false;
            for e in &i.events {
                match e {
                    egui::Event::PasteImage(img) => images.push(img.clone()),
                    egui::Event::Paste(_) => text = true,
                    _ => {}
                }
            }
            let dropped: Vec<_> = i.raw.dropped_files.iter().map(|f| (f.path().to_path_buf(), f.bytes())).collect();
            (images, text, i.key_pressed(Key::V), i.key_released(Key::V), dropped)
        });

        // Ctrl+V. Картинку egui отдаёт сам; если он отдал текст, в буфере может быть и картинка.
        self.paste.v_down |= v_pressed;
        self.paste.pasted |= text || !images.is_empty();
        for img in &images {
            self.insert_image(img, None);
        }
        if text
            && images.is_empty()
            && let Some(img) = clipboard_image()
        {
            self.insert_image(&img, None);
        }
        // Отпустили V, а нажатия не было (его съел Ctrl+V) и вставки тоже: значит, в буфере
        // нет ни текста, ни картинки. Остаются файлы, скопированные в Проводнике.
        if v_released {
            if !self.paste.v_down && !self.paste.pasted {
                let files: Vec<_> = clipboard_files().into_iter().map(|p| (p.clone(), std::fs::read(&p).map_err(|e| e.to_string()))).collect();
                if !files.is_empty() {
                    self.insert_files(files, None);
                }
            }
            self.paste = PasteState::default();
        }

        if !dropped.is_empty() {
            let at = cursor_pos(ctx).filter(|p| self.cam.screen().contains(*p));
            self.insert_files(dropped, at);
        }
    }
}

/// Картинка из буфера обмена Windows. В тестах буфер не трогаем: он общий с системой.
fn clipboard_image() -> Option<ColorImage> {
    if cfg!(test) {
        return None;
    }
    let img = arboard::Clipboard::new().ok()?.get_image().ok()?;
    Some(ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.bytes))
}

/// Файлы, скопированные в Проводнике (Ctrl+C по файлу).
fn clipboard_files() -> Vec<PathBuf> {
    if cfg!(test) {
        return Vec::new();
    }
    arboard::Clipboard::new().and_then(|mut c| c.get().file_list()).unwrap_or_default()
}

/// Курсор в точках egui от левого верхнего угла окна. Пока из Проводника тащат файл,
/// winit не сообщает положение мыши, поэтому на Windows спрашиваем систему (кроме тестов:
/// там мышь ненастоящая).
fn cursor_pos(ctx: &egui::Context) -> Option<Pos2> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
        let inner = ctx.input(|i| i.viewport().inner_rect);
        let mut pt = POINT { x: 0, y: 0 };
        // SAFETY: GetCursorPos только записывает координаты в переданную структуру.
        if !cfg!(test)
            && let Some(inner) = inner
            && unsafe { GetCursorPos(&mut pt) } != 0
        {
            let ppp = ctx.pixels_per_point();
            return Some(Pos2::new(pt.x as f32 / ppp, pt.y as f32 / ppp) - inner.min.to_vec2());
        }
    }
    ctx.input(|i| i.pointer.latest_pos())
}

/// Какая ручка выделения (угол экранной рамки `r`) под курсором `p`. Внутри маленькой
/// рамки ручки не действуют, иначе её было бы не перетащить.
fn handle_at(r: Rect, p: Pos2) -> Option<usize> {
    if r.width().min(r.height()) < 4.0 * HANDLE_REACH && r.contains(p) {
        return None;
    }
    select::corners(r).iter().position(|c| (c.x - p.x).abs() <= HANDLE_REACH && (c.y - p.y).abs() <= HANDLE_REACH)
}

/// Курсор-стрелка для ручки `corner` (по часовой с левого верхнего).
fn resize_cursor(corner: usize) -> CursorIcon {
    if corner.is_multiple_of(2) { CursorIcon::ResizeNwSe } else { CursorIcon::ResizeNeSw }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Ink, INK_BW};
    use crate::app::actions::Action;
    use crate::render::page::{render_page, Scene};
    use crate::render::{Background, PageStyle};
    use crate::testkit::*;
    use eframe::egui::{Event, Modifiers};

    fn page_image(h: &App) -> ColorImage {
        render_page(0, &Scene::plain(&h.state().doc, h.state().page_style()))
    }

    /// Ручку видно целиком там, где её можно схватить (как рисует `draw_selection`).
    #[test]
    fn every_visible_handle_pixel_grabs_its_corner() {
        let sel = Rect::from_min_max(Pos2::new(100.3, 200.7), Pos2::new(180.2, 260.9));
        for ppp in [1.0f32, 1.25, 1.5, 2.0] {
            let one = 1.0 / ppp;
            for (corner, h) in widgets::handle_rects(sel.expand(one), ppp).into_iter().enumerate() {
                assert!(h.width() >= widgets::HANDLE - one, "ручка не меньше {} (×{ppp}): {}", widgets::HANDLE, h.width());
                let inside = h.shrink(one * 0.5);
                for p in [inside.left_top(), inside.right_top(), inside.right_bottom(), inside.left_bottom(), inside.center()] {
                    assert_eq!(handle_at(sel, p), Some(corner), "×{ppp}: точка {p:?} ручки {corner}");
                }
            }
        }
    }

    fn toast(h: &App) -> &str {
        h.state().toast.as_ref().map_or("", |t| t.text.as_str())
    }

    #[test]
    fn pasted_image_lands_selected_in_the_middle_of_the_visible_page() {
        let mut h = harness();
        h.event(Event::PasteImage(Arc::new(sample(200, 100))));
        h.step();
        h.run_steps(2);
        let s = h.state();
        assert_eq!(s.doc.pictures.len(), 1);
        assert_eq!(s.tool, Tool::Select, "как в Paint: сразу инструмент выделения");
        assert_eq!(s.selected.pictures, vec![0], "вставленное выделено");
        let pic = &s.doc.pictures[0];
        assert_eq!(pic.size, [200.0, 100.0], "меньше листа — без изменений");
        let visible = s.cam.visible().intersect(Rect::from_min_size(Pos2::ZERO, Vec2::new(PAGE_W as f32, PAGE_H as f32)));
        let center = Pos2::new(pic.pos[0] + 100.0, pic.pos[1] + 50.0);
        assert!((center - visible.center()).length() <= 1.0, "{center:?} — середина видимой части листа {:?}", visible.center());
        assert!(page_image(&h).pixels().contains(&Color32::RED), "копия листа — вместе с картинкой");
        s.assert_pages_match_document();
        h.state_mut().run_action(Action::Undo);
        assert!(h.state().doc.pictures.is_empty(), "вставка — один шаг отмены");
        assert!(h.state().selected.is_empty());
        h.run_steps(2);
        h.state().assert_pages_match_document();
    }

    #[test]
    fn wide_image_shrinks_to_the_page_and_small_is_never_enlarged() {
        let mut app = app();
        app.insert_image(&sample(2000, 500), None);
        app.insert_image(&sample(20, 10), None);
        let wide = &app.doc.pictures[0];
        assert_eq!(wide.size[0], PAGE_W as f32 - 2.0 * INSERT_MARGIN);
        assert!((wide.size[0] / wide.size[1] - 4.0).abs() < 0.05, "пропорции: {:?}", wide.size);
        assert!(wide.pos[0] >= 0.0 && wide.max()[0] <= PAGE_W as f32);
        assert_eq!(app.doc.pictures[1].size, [20.0, 10.0]);
        assert_eq!(app.selected.pictures, vec![1], "выделена последняя вставка");
    }

    #[test]
    fn dropped_files_land_under_the_cursor() {
        let dir = TempDir::new("drop");
        let png = dir.join("formula.png");
        std::fs::write(&png, crate::doc::picture::encode_png(&sample(60, 40)).unwrap()).unwrap();
        let txt = dir.join("notes.txt");
        std::fs::write(&txt, "not a picture").unwrap();

        let mut h = harness();
        let at = Pos2::new(500.0, 400.0);
        h.hover_at(at);
        for path in [png.clone(), png, txt] {
            h.input_mut().dropped_files.push(Arc::new(TestFile(path)));
        }
        h.step();
        h.run_steps(2);
        let s = h.state();
        assert_eq!(s.doc.pictures.len(), 2, "две картинки, текстовый файл не вставился");
        let w = s.cam.world_pos(at);
        let first = &s.doc.pictures[0];
        assert!((Pos2::new(first.pos[0] + 30.0, first.pos[1] + 20.0) - w).length() <= 1.0, "по центру под курсором");
        assert_eq!(s.doc.pictures[1].pos, [first.pos[0] + CASCADE, first.pos[1] + CASCADE], "вторая — лесенкой");
        assert_eq!(s.selected.pictures, vec![0, 1]);
        assert!(toast(&h).contains("notes.txt"), "о файле, который не картинка, — уведомление");
        assert_eq!(h.state().history.len(), 1);
    }

    #[test]
    fn picture_moves_resizes_and_deletes_one_undo_step_each() {

        let mut h = harness();
        let at = h.state().cam.to_screen([300.0, 300.0]);
        h.state_mut().insert_image(&sample(200, 100), Some(at));
        h.run_steps(2);
        let start = h.state().doc.pictures[0].pos;
        let moved = [start[0] + 40.0, start[1] + 30.0];

        // Тащим за середину.
        let inside = h.state().cam.to_screen([start[0] + 50.0, start[1] + 50.0]);
        drag(&mut h, &[inside, inside + Vec2::new(20.0, 10.0), inside + Vec2::new(40.0, 30.0)]);
        assert_eq!(h.state().doc.pictures[0].pos, moved);
        assert_eq!(h.state().history.len(), 2, "вставка и перенос");
        h.state().assert_pages_match_document();

        // Правый нижний угол без Shift — растягивается куда тянули, левый верхний угол на месте.
        let corner = h.state().cam.to_screen(h.state().doc.pictures[0].max());
        drag(&mut h, &[corner, corner + Vec2::new(50.0, 10.0), corner + Vec2::new(100.0, 20.0)]);
        assert_eq!(h.state().doc.pictures[0].pos, moved);
        assert_eq!(h.state().doc.pictures[0].size, [300.0, 120.0]);
        assert_eq!(h.state().history.len(), 3);

        // С Shift — пропорции сохраняются.
        let corner = h.state().cam.to_screen(h.state().doc.pictures[0].max());
        h.event(Event::ModifiersChanged(Modifiers::SHIFT));
        drag(&mut h, &[corner, corner + Vec2::new(30.0, 0.0), corner + Vec2::new(60.0, 0.0)]);
        h.event(Event::ModifiersChanged(Modifiers::NONE));
        let p = h.state().doc.pictures[0].clone();
        assert_eq!(p.pos, moved);
        assert!(p.size[0] > 320.0 && (p.size[0] / p.size[1] - 2.5).abs() < 0.02, "{:?}", p.size);
        assert_eq!(h.state().history.len(), 4);
        h.state().assert_pages_match_document();

        key(&mut h, Modifiers::NONE, Key::Delete);
        assert!(h.state().doc.pictures.is_empty());
        h.state().assert_pages_match_document();

        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.pictures[0].size, p.size, "отмена удаления");
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.pictures[0].size, [300.0, 120.0], "отмена растяжения с Shift");
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.pictures[0].size, [200.0, 100.0], "отмена растяжения");
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.pictures[0].pos, start, "отмена переноса");
        h.state_mut().run_action(Action::Redo);
        assert_eq!(h.state().doc.pictures[0].pos, moved);
        h.run_steps(2);
        h.state().assert_pages_match_document();
    }

    #[test]
    fn click_selects_esc_and_other_tools_deselect() {
        let mut h = harness();
        let at = h.state().cam.to_screen([300.0, 300.0]);
        h.state_mut().insert_image(&sample(100, 100), Some(at));
        key(&mut h, Modifiers::NONE, Key::Escape);
        assert!(h.state().selected.is_empty());
        // Щелчок по картинке выделяет её, щелчок мимо — снимает выделение.
        drag(&mut h, &[at]);
        assert_eq!(h.state().selected.pictures, vec![0]);
        assert_eq!(h.state().history.len(), 1, "щелчок без переноса ничего не меняет");
        drag(&mut h, &[at + Vec2::new(200.0, 0.0)]);
        assert!(h.state().selected.is_empty());
        drag(&mut h, &[at]);
        key(&mut h, Modifiers::NONE, Key::B);
        assert_eq!(h.state().tool, Tool::Brush);
        assert!(h.state().selected.is_empty(), "другой инструмент — выделение снято");
    }

    #[test]
    fn arrows_nudge_the_selection_in_one_undo_step() {
        let mut h = harness();
        h.state_mut().insert_image(&sample(50, 50), None);
        let start = h.state().doc.pictures[0].pos;
        key(&mut h, Modifiers::NONE, Key::ArrowRight);
        key(&mut h, Modifiers::SHIFT, Key::ArrowRight);
        key(&mut h, Modifiers::NONE, Key::ArrowUp);
        assert_eq!(h.state().doc.pictures[0].pos, [start[0] + 11.0, start[1] - 1.0]);
        assert_eq!(h.state().history.len(), 2, "вставка и все сдвиги подряд");
        h.state().assert_pages_match_document();
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.pictures[0].pos, start);
    }

    #[test]
    fn eraser_and_scribble_never_touch_pictures() {
        let mut h = harness();
        let c = h.state().cam.to_screen([400.0, 300.0]);
        h.state_mut().insert_image(&sample(300, 150), Some(c));
        h.state_mut().set_tool(Tool::Brush);
        drag(&mut h, &word(c.x - 70.0, c.y));
        assert_eq!(h.state().doc.strokes.len(), 1);
        drag(&mut h, &scribble(c.x - 80.0, c.x + 80.0, c.y - 20.0, c.y + 20.0));
        assert_eq!(h.state().doc.strokes.len(), 0, "слово поверх картинки стёрто зачёркиванием");
        assert_eq!(h.state().doc.pictures.len(), 1, "а картинка осталась");
        h.state_mut().set_tool(Tool::Eraser);
        drag(&mut h, &[c - Vec2::new(150.0, 0.0), c, c + Vec2::new(150.0, 0.0)]);
        assert_eq!(h.state().doc.pictures.len(), 1, "ластик картинки не стирает");
        h.state().assert_pages_match_document();
    }

    #[test]
    fn trash_clears_pictures_too_and_can_be_undone() {

        let mut app = app();
        app.insert_image(&sample(50, 50), None);
        app.run_action(Action::Clear);
        assert!(app.doc.is_empty() && app.selected.is_empty());
        app.run_action(Action::Undo);
        assert_eq!(app.doc.pictures.len(), 1);
    }

    #[test]
    fn lasso_selects_strokes_and_moving_keeps_them_pixel_identical() {
        let mut h = harness();
        for y in [200.0, 300.0, 450.0] {
            drag(&mut h, &word(300.0, y));
        }
        key(&mut h, Modifiers::NONE, Key::S);
        assert_eq!(h.state().tool, Tool::Select);
        // Лассо вокруг первых двух слов; третье ниже.
        drag(&mut h, &lasso(280.0, 170.0, 470.0, 340.0));
        assert_eq!(h.state().selected.strokes, vec![0, 1]);
        let before = h.state().doc.clone();
        let ink = h.state().page_style().ink(INK_BW);
        let inked = |img: &ColorImage| img.pixels().iter().filter(|&&p| p == ink).count();
        let page_before = inked(h.state().pages.image(0).unwrap());

        // Пока тащим, выделенное снято с листа и едет отдельным слоем.
        let pts = [Pos2::new(350.0, 260.0), Pos2::new(370.0, 270.0), Pos2::new(390.0, 290.0)];
        press_and_move(&mut h, &pts);
        assert!(matches!(&h.state().gesture, Some(Gesture::Transform(t)) if t.is_lifted()));
        let during = inked(h.state().pages.image(0).unwrap());
        assert!(during > 0 && during < page_before / 2, "на листе осталось только третье слово: {during} из {page_before}");
        h.state().assert_pages_match_document();
        release(&mut h, pts[2]);

        let after = h.state().doc.clone();
        for k in 0..2 {
            let shifted: Vec<P> = before.strokes[k].points.iter().map(|p| [p[0] + 40.0, p[1] + 30.0]).collect();
            assert_eq!(after.strokes[k].points, shifted, "слово {k} сдвинуто ровно на (40, 30)");
        }
        assert_eq!(after.strokes[2].points, before.strokes[2].points, "невыделенное на месте");
        assert_eq!(h.state().history.len(), 4, "три слова и один перенос");
        assert_eq!(inked(h.state().pages.image(0).unwrap()), page_before, "слова вернулись на лист");
        h.state().assert_pages_match_document();

        // Передвинутые слова — пиксель в пиксель такие же.
        let style = PageStyle::new(false, Background::Plain);
        let only = |d: &Doc| Doc { strokes: d.strokes[..2].to_vec(), pictures: Vec::new() };
        let (a, b) = (render_page(0, &Scene::plain(&only(&before), style)), render_page(0, &Scene::plain(&only(&after), style)));
        for y in 0..PAGE_H - 30 {
            for x in 0..PAGE_W - 40 {
                assert_eq!(a.pixels()[y * PAGE_W + x], b.pixels()[(y + 30) * PAGE_W + x + 40], "пиксель ({x}, {y})");
            }
        }
        h.state_mut().run_action(Action::Undo);
        assert_eq!(h.state().doc.strokes[0].points, before.strokes[0].points);
    }

    #[test]
    fn corner_drag_scales_selected_strokes_but_not_their_width() {
        let mut h = harness();
        h.state_mut().set_tool(Tool::Line);
        drag(&mut h, &[Pos2::new(300.0, 300.0), Pos2::new(400.0, 300.0)]);
        drag(&mut h, &[Pos2::new(300.0, 350.0), Pos2::new(400.0, 350.0)]);
        h.state_mut().set_tool(Tool::Select);
        drag(&mut h, &lasso(290.0, 290.0, 410.0, 360.0));
        assert_eq!(h.state().selected.strokes, vec![0, 1]);
        let before = h.state().doc.clone();
        let r = h.state().selection_rect().unwrap();
        let corner = h.state().cam.to_screen([r.max.x, r.max.y]);
        drag(&mut h, &[corner, corner + Vec2::new(50.0, 25.0), corner + Vec2::new(r.width(), r.height())]);
        let after = &h.state().doc;
        let k = (after.strokes[0].points[1][0] - after.strokes[0].points[0][0]) / 100.0;
        assert!((k - 2.0).abs() < 0.03, "вдвое: {k}");
        for (old, new) in before.strokes.iter().zip(&after.strokes) {
            assert_eq!(new.width, old.width, "толщина та же");
            for (p, q) in old.points.iter().zip(&new.points) {
                let expect = [r.min.x + (p[0] - r.min.x) * k, r.min.y + (p[1] - r.min.y) * k];
                assert!((q[0] - expect[0]).abs() < 0.01 && (q[1] - expect[1]).abs() < 0.01, "{q:?} vs {expect:?}");
            }
        }
        assert_eq!(h.state().history.len(), 3);
        h.state().assert_pages_match_document();
    }

    #[test]
    fn huge_selection_is_lifted_as_a_smaller_layer() {
        let mut h = harness();
        let ink = |pts: Vec<P>| Ink::new(pts, Color32::BLACK, 3.0);
        h.state_mut().add_ink(ink(vec![[100.0, 100.0], [200.0, 120.0]]));
        h.state_mut().add_ink(ink(vec![[100.0, 3000.0], [200.0, 3020.0]])); // третий лист
        h.state_mut().set_tool(Tool::Select);
        h.state_mut().select(Items { strokes: vec![0, 1], pictures: Vec::new() });
        let grab = h.state().cam.to_screen([150.0, 300.0]);
        let to = grab + Vec2::new(10.0, 5.0);
        press_and_move(&mut h, &[grab, to]);
        let side = h.ctx.input(|i| i.max_texture_side);
        let Some(Gesture::Transform(Transform { layer: Some(layer), .. })) = &h.state().gesture else { panic!("выделенное не поднято") };
        assert!(layer.tex.resolution().iter().all(|&s| s <= side), "слой {:?} больше {side}", layer.tex.resolution());
        release(&mut h, to);
        assert_eq!(h.state().doc.strokes[1].points[0], [110.0, 3005.0]);
    }
}
