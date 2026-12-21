//! Панель сверху: шестерёнка (файл и настройки), инструменты, палитра, толщина,
//! отмена, масштаб и «?».

use super::actions::Action;
use super::{PaintPlus, Tool};
use crate::i18n::{self, fill, Lang, Tr};
use crate::settings::{BRUSH_SIZES, ERASER_SIZES};
use crate::ui::icons::{self, Icon};
use crate::ui::theme::{TEXT, WEAK};
use crate::ui::widgets::{self, KEY_H};
use crate::view::ZOOM_LABELS;
use eframe::egui::{self, Vec2};

/// Постоянная ширина: меню не меняет размер при смене языка (см. тест). Ряд из пяти
/// иконок настроек тоже влезает.
const GEAR_MENU_W: f32 = 260.0;
const _: () = assert!(5.0 * KEY_H + 4.0 * 4.0 <= GEAR_MENU_W);
const ZOOM_KEY_W: f32 = 62.0;
/// Строки меню масштаба шириной с его кнопку.
const ZOOM_MENU_W: f32 = ZOOM_KEY_W;
const HELP_W: f32 = 360.0;
const AUTHOR_URL: &str = "https://youtu.be/kbyMPirpmfE?si=iO653uTVFITBl0Hu";
const CLAUDE_URL: &str = "https://claude.ai";

/// Файловые пункты меню-шестерёнки: подпись, сочетание клавиш, действие.
/// Перед экспортом (последним) стоит разделитель.
fn file_menu(tr: &Tr) -> [(&'static str, &'static str, Action); 4] {
    [
        (tr.menu_open, "Ctrl+O", Action::Open),
        (tr.menu_save, "Ctrl+S", Action::Save),
        (tr.menu_save_as, "Ctrl+Shift+S", Action::SaveAs),
        (tr.menu_export, "Ctrl+E", Action::Export),
    ]
}

/// Клавиша с иконкой; `label` — подсказка и имя для экранного диктора и тестов.
fn key(ui: &mut egui::Ui, icon: &Icon, label: &'static str, selected: bool, enabled: bool) -> egui::Response {
    let resp = widgets::icon_key(ui, icon, selected, enabled);
    widgets::name(&resp, || label.to_owned());
    resp.on_hover_text(i18n::keys(label).into_owned())
}

impl PaintPlus {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let tr = self.tr();
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);

            let gear = key(ui, &icons::GEAR, tr.gear_tip, false, true);
            // Щелчок внутри меню его не закрывает: можно переключить несколько настроек подряд.
            egui::Popup::menu(&gear).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                ui.set_width(GEAR_MENU_W);
                for (text, keys, action) in file_menu(tr) {
                    if matches!(action, Action::Export) {
                        widgets::menu_separator(ui);
                    }
                    if widgets::menu_row(ui, text, &i18n::keys(keys), false).clicked() {
                        actions.push(action);
                        ui.close();
                    }
                }
                widgets::menu_separator(ui);
                self.settings_section(ui);
            });
            widgets::separator(ui);

            for (tool, icon, tip) in [
                (Tool::Brush, &icons::PENCIL, tr.tip_brush),
                (Tool::Eraser, &icons::ERASER, tr.tip_eraser),
                (Tool::Select, &icons::SELECT, tr.tip_select),
            ] {
                if key(ui, icon, tip, self.tool == tool, true).clicked() {
                    actions.push(Action::Tool(tool));
                }
            }
            widgets::separator(ui);

            self.palette(ui);
            widgets::separator(ui);

            // У кисти и у ластика по 6 размеров, поэтому панель не сдвигается при смене инструмента.
            let s = &mut self.settings;
            if self.tool == Tool::Eraser {
                for size in ERASER_SIZES {
                    let selected = (s.eraser_radius - size).abs() < 0.5;
                    if widgets::size_key(ui, size * 0.4 + 2.0, true, selected).on_hover_text(tr.tip_eraser_size).clicked() {
                        s.eraser_radius = size;
                    }
                }
            } else {
                for size in BRUSH_SIZES {
                    let selected = (s.width - size).abs() < 0.5;
                    let resp = widgets::size_key(ui, size.max(2.0), false, selected).on_hover_ui(|ui| {
                        ui.label(fill(tr.tip_width, &[&size]));
                    });
                    if resp.clicked() {
                        s.width = size;
                    }
                }
            }
            widgets::separator(ui);

            if key(ui, &icons::UNDO, tr.tip_undo, false, self.history.can_undo()).clicked() {
                actions.push(Action::Undo);
            }
            if key(ui, &icons::REDO, tr.tip_redo, false, self.history.can_redo()).clicked() {
                actions.push(Action::Redo);
            }
            if key(ui, &icons::TRASH, tr.tip_clear, false, !self.doc.is_empty()).clicked() {
                actions.push(Action::Clear);
            }
            widgets::separator(ui);

            let zoom = widgets::text_key(ui, ZOOM_LABELS[self.cam.zoom_idx], ZOOM_KEY_W).on_hover_text(i18n::keys(tr.tip_zoom).into_owned());
            egui::Popup::menu(&zoom).show(|ui| {
                ui.set_width(ZOOM_MENU_W);
                for (i, label) in ZOOM_LABELS.iter().enumerate().rev() {
                    if widgets::menu_row(ui, label, "", i == self.cam.zoom_idx).clicked() {
                        actions.push(Action::ZoomTo(i));
                        ui.close();
                    }
                }
            });
            widgets::separator(ui);

            let help = key(ui, &icons::HELP, tr.tip_help, false, true);
            egui::Popup::from_toggle_button_response(&help)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| help_contents(ui, tr));
        });
    }

    /// Ряд иконок настроек: иконка показывает текущее значение, щелчок переключает на следующее.
    fn settings_section(&mut self, ui: &mut egui::Ui) {
        let tr = self.tr();
        widgets::header(ui, tr.settings);
        ui.add_space(2.0);
        let on_off = |on: bool| if on { tr.on } else { tr.off };
        let setting =|ui: &mut egui::Ui, icon: &Icon, label: &'static str, tip: &dyn Fn() -> String| {
            let resp = widgets::icon_key(ui, icon, false, true);
            widgets::name(&resp, || label.to_owned());
            resp.on_hover_ui(|ui| {
                ui.label(tip());
            })
            .clicked()
        };
        let sheet = self.doc.sheet;
        let mut next_sheet = false;
        let s = &mut self.settings;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            let icon = if s.scribble_erase { &icons::SCRIBBLE } else { &icons::SCRIBBLE_OFF };
            if setting(ui, icon, tr.set_scribble, &|| fill(tr.tip_scribble, &[&on_off(s.scribble_erase)])) {
                s.scribble_erase = !s.scribble_erase;
            }

            let (icon, tip) = if s.dark { (&icons::MOON, tr.tip_page_dark) } else { (&icons::SUN, tr.tip_page_light) };
            if setting(ui, icon, tr.set_page, &|| tip.to_owned()) {
                s.dark = !s.dark;
            }

            let bg = s.bg;
            if setting(ui, &icons::RULING[bg.index()], tr.set_ruling, &|| fill(tr.tip_ruling, &[&tr.ruling[bg.index()]])) {
                s.bg = bg.next();
            }

            if setting(ui, &icons::SHEET[sheet.index()], tr.set_sheet, &|| fill(tr.tip_sheet, &[&tr.sheet[sheet.index()]])) {
                next_sheet = true;
            }

            let icon = if s.restore_last { &icons::RESTORE } else { &icons::RESTORE_OFF };
            if setting(ui, icon, tr.set_restore, &|| fill(tr.tip_restore, &[&on_off(s.restore_last)])) {
                s.restore_last = !s.restore_last;
            }

            let lang = s.lang();
            let flag = match lang {
                Lang::Ru => &icons::FLAG_RU,
                Lang::En => &icons::FLAG_EN,
            };
            if setting(ui, flag, tr.set_lang, &|| fill(tr.tip_lang, &[&tr.lang_name])) {
                s.lang = Some(lang.next());
            }
        });
        if next_sheet {
            self.set_sheet(sheet.next());
        }
    }
}

fn help_contents(ui: &mut egui::Ui, tr: &Tr) {
    ui.set_width(HELP_W);
    widgets::header(ui, tr.help_title);
    ui.add_space(2.0);
    egui::Grid::new("help").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        for (k, v) in tr.help {
            ui.label(egui::RichText::new(i18n::keys(k)).color(TEXT));
            ui.label(egui::RichText::new(v).color(WEAK));
            ui.end_row();
        }
    });
    ui.add_space(4.0);
    // Подпись: обе части — ссылки.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if widgets::icon_link(ui, &icons::TELEGRAM, "down", icons::TG_BLUE, tr.author_tip) {
            open_url(AUTHOR_URL);
        }
        ui.label(egui::RichText::new("ft.").color(WEAK));
        if widgets::icon_link(ui, &icons::CLAUDE, "Claude", icons::CLAUDE_ORANGE, "claude.ai") {
            open_url(CLAUDE_URL);
        }
    });
}

/// Открывает ссылку средствами системы (без крейта webbrowser).
fn open_url(url: &str) {
    #[cfg(windows)]
    // explorer не понимает ссылки с «?» и открывает «Документы»; url.dll открывает браузер.
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{EN, RU};
    use crate::ui::theme::{OUTLINE, PAD, PANEL};
    use egui::{Pos2, Rect};
    use crate::render::Background;
    use crate::testkit::*;
    use egui_kittest::kittest::Queryable;

    fn open_gear(h: &mut App) {
        let gear = h.get_by_label(h.state().tr().gear_tip).rect().center();
        click(h, gear);
    }

    #[test]
    fn help_menu_shows_credits() {
        let mut h = harness();
        assert!(h.query_by_label("ft.").is_none(), "меню закрыто");
        h.get_by_label(RU.tip_help).click();
        h.run_steps(3);
        assert!(h.query_by_label("ft.").is_some(), "в меню «?» есть подпись down ft. Claude");
    }

    #[test]
    fn gear_button_opens_file_menu() {
        let mut h = harness();
        assert!(h.query_by_label(RU.set_restore).is_none());
        open_gear(&mut h);
        assert!(h.query_by_label(RU.set_restore).is_some(), "меню за шестерёнкой");
        assert!(h.query_by_label_contains(RU.menu_export).is_some());
    }

    #[test]
    fn settings_live_in_the_gear_menu() {
        let mut h = harness();
        open_gear(&mut h);
        for label in [RU.set_scribble, RU.set_page, RU.set_ruling, RU.set_restore] {
            assert!(h.query_by_label(label).is_some(), "в настройках есть иконка «{label}»");
        }
        // Каждое нажатие — следующее значение; меню при этом не закрывается.
        h.get_by_label(RU.set_page).click();
        h.run_steps(2);
        assert!(h.state().settings.dark, "лист стал тёмным");
        for expected in [Background::Lines, Background::Dots, Background::Plain, Background::Grid] {
            h.get_by_label(RU.set_ruling).click();
            h.run_steps(2);
            assert_eq!(h.state().settings.bg, expected, "разлиновка по кругу");
        }
        h.get_by_label(RU.set_scribble).click();
        h.run_steps(2);
        assert!(!h.state().settings.scribble_erase, "стирание выключено");
        h.get_by_label(RU.set_restore).click();
        h.run_steps(2);
        assert!(!h.state().settings.restore_last);
        h.get_by_label(RU.set_page).click();
        h.run_steps(2);
        assert!(!h.state().settings.dark, "и обратно светлый");
        assert!(h.query_by_label(RU.set_page).is_some(), "меню осталось открытым");
    }

    #[test]
    fn page_format_switch_keeps_notes_on_their_page() {
        use crate::render::Sheet;
        let mut h = harness();
        // Слово на втором листе, в 100 px от его верха.
        let y = Sheet::Portrait.stride() + 100.0;
        let ink = crate::doc::Ink::new(vec![[100.0, y], [300.0, y]], crate::doc::INK_BW, 3.0);
        h.state_mut().add_ink(ink);
        open_gear(&mut h);
        assert!(h.query_by_label(RU.set_sheet).is_some(), "в настройках есть формат листа");
        for expected in [Sheet::Landscape, Sheet::Square, Sheet::Portrait, Sheet::Landscape] {
            h.get_by_label(RU.set_sheet).click();
            h.run_steps(3);
            let s = h.state();
            assert_eq!(s.doc.sheet, expected, "формат по кругу");
            assert_eq!(s.doc.strokes[0].points[0][1], expected.top(1) + 100.0, "слово осталось на втором листе");
            assert_eq!(s.pages.image(0).unwrap().resolution(), expected.size(), "листы нарисованы в новом формате");
            s.assert_pages_match_document();
        }
        assert_eq!(h.state().toast.as_ref().map(|t| t.text.as_str()), None, "всё влезло — сообщения нет");
        h.state_mut().undo();
        h.run_steps(3);
        assert_eq!(h.state().doc.sheet, Sheet::Portrait, "смена формата отменяется одним шагом");
        assert_eq!(h.state().doc.strokes[0].points[0][1], y);
        h.state().assert_pages_match_document();

        // Запись внизу листа A4 не влезает в лист боком: её не видно, но она не пропала.
        let low = crate::doc::Ink::new(vec![[100.0, 1000.0], [300.0, 1000.0]], crate::doc::INK_BW, 3.0);
        h.state_mut().add_ink(low);
        h.get_by_label(RU.set_sheet).click();
        h.run_steps(3);
        assert_eq!(h.state().toast.as_ref().map(|t| t.text.as_str()), Some(RU.sheet_clipped));
        assert_eq!(h.state().doc.strokes.len(), 2, "ничего не стёрлось");
    }

    #[test]
    fn language_flag_switches_to_english_and_is_remembered() {
        let mut h = harness();
        assert_eq!(h.state().settings.lang(), Lang::Ru, "без сохранённого выбора в тестах — русский");
        open_gear(&mut h);
        h.get_by_label(RU.set_lang).click();
        h.run_steps(3);
        assert_eq!(h.state().settings.lang(), Lang::En);
        for label in [EN.set_lang, EN.set_page, EN.set_ruling, EN.set_scribble, EN.set_restore] {
            assert!(h.query_by_label(label).is_some(), "по-английски есть «{label}»");
        }
        assert!(h.query_by_label(RU.set_lang).is_none(), "русских подписей больше нет");

        let dir = TempDir::new("lang");
        let paths = crate::settings::Paths { data: Some(dir.to_path_buf()), saves: None };
        let mut app = PaintPlus::with_paths(paths.clone(), Lang::Ru);
        app.settings.lang = Some(Lang::En);
        app.autosave_now();
        assert_eq!(PaintPlus::with_paths(paths, Lang::Ru).settings.lang(), Lang::En, "язык запомнился");
    }

    #[test]
    fn gear_menu_width_fits_every_language() {
        let h = harness();
        // Отступы — как у строки меню (`widgets::menu_row`).
        let pad = PAD * 2.0;
        let width = |s: &str| h.ctx.fonts_mut(|f| f.layout_no_wrap(s.to_owned(), crate::ui::theme::BODY, egui::Color32::WHITE)).size().x;
        // Между подписью и сочетанием клавиш — заметный промежуток.
        let gap = 16.0;
        for lang in [Lang::Ru, Lang::En] {
            let tr = lang.tr();
            let rows = file_menu(tr).map(|(text, keys, _)| (text, keys)).into_iter().chain([(tr.settings, "")]);
            for (text, keys) in rows {
                let w = width(text) + gap + width(keys) + pad;
                assert!(w <= GEAR_MENU_W, "{lang:?}: «{text}  {keys}» ({w:.0} px) не влезает в {GEAR_MENU_W}");
            }
        }
    }

    /// Рамки всплывающих окон в последнем кадре: всё с фоном `PANEL` и обводкой
    /// (у самой панели обводки нет). Тени и скругления тоже попадают сюда, если появятся.
    fn popup_frames(h: &App) -> Vec<egui::epaint::RectShape> {
        fn walk(shape: &egui::Shape, out: &mut Vec<egui::epaint::RectShape>) {
            match shape {
                egui::Shape::Rect(r) => out.push(r.clone()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut rects = Vec::new();
        for c in &h.output().shapes {
            walk(&c.shape, &mut rects);
        }
        rects.into_iter().filter(|r| r.blur_width > 0.0 || (r.fill == PANEL && r.stroke != egui::Stroke::NONE)).collect()
    }

    fn assert_one_shared_frame(h: &App, what: &str) -> Rect {
        let frames = popup_frames(h);
        assert_eq!(frames.len(), 1, "{what}: одна рамка: {frames:?}");
        let f = &frames[0];
        assert_eq!(f.stroke, egui::Stroke::new(1.0, OUTLINE), "{what}: рамка 1 px");
        assert_eq!(f.corner_radius, egui::CornerRadius::ZERO, "{what}: без скруглений");
        assert_eq!(f.blur_width, 0.0, "{what}: без тени");
        f.rect
    }

    #[test]
    fn every_popup_uses_the_shared_frame() {
        let inset = PAD + 1.0; // отступ + рамка
        let mut h = harness();
        assert!(popup_frames(&h).is_empty(), "в покое окон нет");

        open_gear(&mut h);
        let frame = assert_one_shared_frame(&h, "шестерёнка");
        let first = h.get_by_label_contains(RU.menu_open).rect();
        assert_eq!(first.left() - frame.left(), inset, "отступ меню");
        click(&mut h, Pos2::new(600.0, 600.0));

        let zoom = h.get_by_label("100%").rect().center();
        click(&mut h, zoom);
        let frame = assert_one_shared_frame(&h, "масштаб");
        assert_eq!(h.get_by_label("200%").rect().left() - frame.left(), inset, "отступ меню масштаба");
        click(&mut h, Pos2::new(600.0, 600.0));

        h.get_by_label(RU.tip_help).click();
        h.run_steps(3);
        assert_one_shared_frame(&h, "«?»");
        click(&mut h, Pos2::new(600.0, 600.0));

        let slot = super::super::palette::slot_center(&h, 3);
        click(&mut h, slot);
        h.run_steps(2);
        assert!(h.state().picker.is_some());
        let frame = assert_one_shared_frame(&h, "пипетка");
        assert_eq!(h.get_by_label(&fill(RU.custom_n, &[&4])).rect().left() - frame.left(), inset, "отступ пипетки");
        click(&mut h, Pos2::new(600.0, 600.0));
        assert!(popup_frames(&h).is_empty(), "всё закрылось");

        // Подсказка: мышь стоит на кнопке дольше задержки.
        let brush = h.get_by_label(RU.tip_brush).rect().center();
        h.hover_at(brush);
        h.run_steps(45);
        assert_one_shared_frame(&h, "подсказка");
    }

    #[test]
    fn zoom_menu_rows_are_as_wide_as_its_key() {
        let mut h = harness();
        let zoom_key = h.get_by_label("100%").rect();
        click(&mut h, zoom_key.center());
        let frame = assert_one_shared_frame(&h, "масштаб");
        assert_eq!(frame.left(), zoom_key.left(), "меню под кнопкой");
        assert_eq!(h.get_by_label("200%").rect().width(), zoom_key.width(), "строки шириной с кнопку");
        for label in ZOOM_LABELS {
            let w = h.ctx.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), crate::ui::theme::BODY, egui::Color32::WHITE)).size().x;
            assert!(w + 2.0 * PAD <= ZOOM_MENU_W, "«{label}» ({w} px) влезает в строку");
        }
    }

    #[test]
    fn zoom_menu_picks_a_step() {
        let mut h = harness();
        let zoom = h.get_by_label("100%").rect().center();
        click(&mut h, zoom);
        h.get_by_label("200%").click();
        h.run_steps(2);
        assert_eq!(h.state().cam.zoom(), 2.0);
        assert_eq!(h.state().doc.strokes.len(), 0);
    }
}

