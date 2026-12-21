//! Цвета интерфейса, шрифт и стиль egui. Интерфейс всегда тёмный; настройка цвета листа
//! меняет только лист (см. `render::PageStyle`).
//!
//! Отклик у всего интерфейса один и без анимаций:
//! - наведение: заливка `HOVER` и рамка 1 px цвета `OUTLINE` (у квадратиков палитры заливка —
//!   сам цвет, поэтому у них светлеет только обводка: `CELL_HOVER`);
//! - нажатие выглядит как наведение, результат действия и есть отклик;
//! - выбранное: заливка `SELECTED` и рамка `ACCENT`. Голубой — только «выбрано», никогда не наведение;
//! - клавиша, чьё меню открыто, выглядит как под курсором;
//! - недоступное: иконка бледнее (`DISABLED_ALPHA`), без подсветки;
//! - всплывающие окна (меню, «?», пипетка, подсказки, уведомление): `Frame::popup` — фон `PANEL`,
//!   рамка 1 px `OUTLINE`, отступ `PAD`, без скруглений и тени, появляются сразу;
//! - два размера шрифта: `BODY` и `SMALL`.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme, Vec2};
use std::sync::Arc;

pub const DESK: Color32 = Color32::from_rgb(30, 30, 30); // фон вокруг листов
pub const PANEL: Color32 = Color32::from_rgb(43, 43, 43);
/// Заливка под курсором.
pub const HOVER: Color32 = Color32::from_rgb(61, 61, 61);
/// Заливка выбранного.
pub const SELECTED: Color32 = Color32::from_rgb(50, 64, 78);
/// Рамка выбранного. Больше нигде.
pub const ACCENT: Color32 = Color32::from_rgb(76, 194, 255);
/// Рамка под курсором, рамки окон и квадратиков.
pub const OUTLINE: Color32 = Color32::from_rgb(96, 96, 96);
pub const TEXT: Color32 = Color32::from_rgb(240, 240, 240);
pub const WEAK: Color32 = Color32::from_rgb(150, 150, 150);
pub const ICON_FILL: Color32 = Color32::from_rgb(205, 205, 205);
/// Обводка квадратика палитры под курсором.
pub const CELL_HOVER: Color32 = TEXT;
/// Ползунок полосы прокрутки; под курсором и пока тянут — светлее.
pub const THUMB: Color32 = OUTLINE;
pub const THUMB_ACTIVE: Color32 = WEAK;
/// Цифры R, G, B в пипетке.
pub const CHANNELS: [Color32; 3] = [Color32::from_rgb(240, 120, 120), Color32::from_rgb(120, 220, 140), Color32::from_rgb(120, 170, 250)];
pub const PAGE_SHADOW: Color32 = Color32::from_rgb(14, 14, 14);
const PAGE_EDGE_LIGHT: Color32 = Color32::from_rgb(60, 60, 60);
const PAGE_EDGE_DARK: Color32 = Color32::from_rgb(78, 78, 78);
/// Кружок ластика на светлом листе (на тёмном — `TEXT`).
pub const ERASER_RING: Color32 = Color32::from_rgb(40, 40, 40);

/// Насколько бледнее недоступная иконка.
pub const DISABLED_ALPHA: f32 = 0.35;
/// Отступ внутри всплывающих окон и от края кнопки до текста.
pub const PAD: f32 = 6.0;

pub const BODY: FontId = FontId::proportional(16.0);
/// Номера листов и цифры в пипетке.
pub const SMALL: FontId = FontId::proportional(13.0);

/// Рамка листа: на тёмном листе светлее, чтобы край был виден.
pub fn page_edge(dark: bool) -> Color32 {
    if dark { PAGE_EDGE_DARK } else { PAGE_EDGE_LIGHT }
}

/// Пиксельный шрифт Pixelify Sans (OFL). В исходном шрифте перепутаны «К» и «Ќ» и нет
/// «О» и «П»; в этом файле таблица символов исправлена (см. тесты ниже).
const FONT: &[u8] = include_bytes!("../../assets/PixelifySans-fixed.ttf");

/// Шрифт, стиль и настройки egui; вызывается при запуске и в тестах.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("pixelify".into(), Arc::new(FontData::from_static(FONT)));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(family).or_default().insert(0, "pixelify".into());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.style_mut_of(Theme::Dark, style);
    ctx.options_mut(|o| {
        // Ctrl +/−/0 — масштаб листа, а не всего интерфейса.
        o.zoom_with_keyboard = false;
        // Без сглаживания краёв фигур — всё рисуется «пикселями».
        o.tessellation_options.feathering = false;
    });
}

fn style(s: &mut egui::Style) {
    // Ничего не плавает: окна, подсказки и подсветка появляются и исчезают сразу.
    s.animation_time = 0.0;
    s.scroll_animation = egui::style::ScrollAnimation::none();
    // Подписи — не текстовое поле: без курсора-«палочки» и выделения текста.
    s.interaction.selectable_labels = false;
    s.interaction.multi_widget_text_select = false;
    // Подсказка — через полсекунды, когда мышь остановилась (как в egui по умолчанию).
    s.interaction.tooltip_delay = 0.5;
    s.interaction.show_tooltips_only_when_still = true;

    s.spacing.item_spacing = Vec2::new(6.0, 6.0);
    s.spacing.button_padding = Vec2::new(PAD, 4.0);
    s.spacing.interact_size.y = 26.0;
    s.spacing.menu_margin = egui::Margin::same(PAD as i8);
    // Заголовки — обычным шрифтом (в окнах они бледные, см. `widgets::header`).
    s.text_styles = [
        (TextStyle::Heading, BODY),
        (TextStyle::Body, BODY),
        (TextStyle::Button, BODY),
        (TextStyle::Small, SMALL),
        (TextStyle::Monospace, FontId::monospace(BODY.size)),
    ]
    .into();

    let v = &mut s.visuals;
    *v = egui::Visuals::dark();
    // Кнопки плоские: в покое без фона; под курсором, при нажатии и с открытым меню — одинаково.
    let rest = egui::style::WidgetVisuals {
        bg_fill: Color32::TRANSPARENT,
        weak_bg_fill: Color32::TRANSPARENT,
        bg_stroke: Stroke::NONE,
        corner_radius: CornerRadius::ZERO,
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    let hover = egui::style::WidgetVisuals { bg_fill: HOVER, weak_bg_fill: HOVER, bg_stroke: Stroke::new(1.0, OUTLINE), ..rest };
    v.widgets.noninteractive = egui::style::WidgetVisuals { bg_fill: PANEL, weak_bg_fill: PANEL, bg_stroke: Stroke::new(1.0, OUTLINE), ..rest };
    v.widgets.inactive = rest;
    v.widgets.hovered = hover;
    v.widgets.active = hover;
    v.widgets.open = hover;
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.override_text_color = Some(TEXT);
    v.weak_text_color = Some(WEAK);
    v.disabled_alpha = DISABLED_ALPHA;
    v.interact_cursor = None;
    // Рамка всех всплывающих окон (`Frame::popup`).
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0, OUTLINE);
    v.window_highlight_topmost = false;
    v.panel_fill = PANEL;
    v.extreme_bg_color = DESK;
    v.faint_bg_color = HOVER;
    v.text_options.subpixel_binning = false; // чётче для пиксельного шрифта
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrifa::instance::{LocationRef, Size};
    use skrifa::{FontRef, MetadataProvider};

    fn font() -> FontRef<'static> {
        FontRef::new(FONT).unwrap()
    }

    fn height(ch: char) -> f32 {
        let font = font();
        let g = font.charmap().map(ch).expect("символ есть в шрифте");
        font.glyph_metrics(Size::unscaled(), LocationRef::default()).bounds(g).unwrap().y_max
    }

    #[test]
    fn shipped_font_has_clean_cyrillic() {
        let map = font().charmap();
        assert_eq!(height('К'), height('K'), "«К» как латинская K, без черты");
        assert!(height('Ќ') > 700.0, "у «Ќ» черта осталась");
        assert_eq!(map.map('О'), map.map('O'));
        assert_eq!(map.map('П'), map.map('Π'));
        for ch in "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюяAZaz09".chars() {
            assert!(map.map(ch).is_some(), "{ch}");
        }
    }

    /// Строковые литералы из текста программы (`\x` пропускается целиком).
    fn literals(source: &str) -> Vec<String> {
        let (mut out, mut cur, mut inside, mut escaped) = (Vec::new(), String::new(), false, false);
        for ch in source.chars() {
            match (inside, escaped, ch) {
                (true, true, _) => escaped = false,
                (true, false, '\\') => escaped = true,
                (true, false, '"') => {
                    out.push(std::mem::take(&mut cur));
                    inside = false;
                }
                (true, false, _) => cur.push(ch),
                (false, _, '"') => inside = true,
                _ => {}
            }
        }
        out
    }

    /// Все строки интерфейса рисуются этим шрифтом: другого в программе нет
    /// (запасные шрифты egui не подключены, это 0.7 МБ в .exe).
    #[test]
    fn every_ui_string_has_glyphs() {
        let map = font().charmap();
        let i18n = include_str!("../i18n.rs");
        let tables = &i18n[i18n.find("pub const RU").unwrap()..i18n.find("#[cfg(test)]").unwrap()];
        let mut texts = literals(tables);
        assert!(texts.len() > 150, "все строки обоих языков: {}", texts.len());
        texts.extend(crate::view::ZOOM_LABELS.map(String::from));
        texts.extend(["- 0123456789 -", "#ABCDEF", "ft.", "down", "Claude", "claude.ai", "…"].map(String::from));
        for text in texts {
            for ch in text.chars().filter(|c| !c.is_control()) {
                assert!(map.map(ch).is_some(), "нет глифа {ch:?} (U+{:04X}) для «{text}»", ch as u32);
            }
        }
    }

    fn installed() -> egui::Style {
        let ctx = egui::Context::default();
        install(&ctx);
        (*ctx.global_style()).clone()
    }

    fn widget_states(s: &egui::Style) -> [(&'static str, egui::style::WidgetVisuals); 5] {
        let w = &s.visuals.widgets;
        [("noninteractive", w.noninteractive), ("inactive", w.inactive), ("hovered", w.hovered), ("active", w.active), ("open", w.open)]
    }

    #[test]
    fn nothing_animates_or_grows() {
        let s = installed();
        assert_eq!(s.animation_time, 0.0, "окна и подсказки появляются сразу");
        assert_eq!(s.scroll_animation, egui::style::ScrollAnimation::none());
        assert_eq!(s.hover_highlight.delay, 0.0);
        for (name, w) in widget_states(&s) {
            assert_eq!(w.expansion, 0.0, "{name}: под курсором ничего не растёт");
            assert_eq!(w.corner_radius, CornerRadius::ZERO, "{name}: углы прямые");
        }
    }

    #[test]
    fn press_and_open_look_exactly_like_hover() {
        let s = installed();
        let w = &s.visuals.widgets;
        assert_eq!(w.active, w.hovered, "нажатие ничего не добавляет к наведению");
        assert_eq!(w.open, w.hovered, "открытое меню — как наведение");
        assert_eq!((w.hovered.weak_bg_fill, w.hovered.bg_stroke), (HOVER, Stroke::new(1.0, OUTLINE)));
        assert_eq!((w.inactive.weak_bg_fill, w.inactive.bg_stroke), (Color32::TRANSPARENT, Stroke::NONE), "в покое плоские");
        assert_eq!((s.visuals.selection.bg_fill, s.visuals.selection.stroke.color), (SELECTED, ACCENT));
        for (name, w) in widget_states(&s) {
            assert_ne!(w.bg_stroke.color, ACCENT, "{name}: голубой только у выбранного");
            assert_ne!(w.weak_bg_fill, ACCENT, "{name}");
        }
    }

    #[test]
    fn every_popup_has_the_same_flat_frame() {
        let s = installed();
        let frame = egui::Frame::popup(&s);
        assert_eq!(frame.fill, PANEL);
        assert_eq!(frame.stroke, Stroke::new(1.0, OUTLINE));
        assert_eq!(frame.corner_radius, CornerRadius::ZERO);
        assert_eq!(frame.shadow, Shadow::NONE);
        assert_eq!(frame.inner_margin, egui::Margin::same(PAD as i8));
        assert_eq!(egui::Frame::menu(&s), frame, "меню и остальные окна одинаковые");
        // Подсказки рисуются тем же `Frame::popup`; окно egui (если появится) — тоже без тени и скруглений.
        assert_eq!((s.visuals.window_corner_radius, s.visuals.window_shadow), (CornerRadius::ZERO, Shadow::NONE));
    }

    #[test]
    fn only_two_font_sizes() {
        let s = installed();
        for (style, font) in &s.text_styles {
            assert!(font.size == BODY.size || font.size == SMALL.size, "{style:?}: {} px", font.size);
        }
        assert_eq!(s.text_styles[&TextStyle::Heading], BODY, "заголовок как обычный текст");
    }

    #[test]
    fn labels_are_plain_text_and_tooltips_wait_for_a_still_mouse() {
        let s = installed();
        assert!(!s.interaction.selectable_labels, "нет курсора-«палочки» и выделения текста");
        assert!(!s.interaction.multi_widget_text_select);
        assert_eq!(s.visuals.interact_cursor, None, "кнопки не меняют курсор (рука — только у ссылок)");
        assert_eq!(s.interaction.tooltip_delay, 0.5);
        assert!(s.interaction.show_tooltips_only_when_still);
        assert_eq!(s.visuals.disabled_alpha, DISABLED_ALPHA);
    }
}
