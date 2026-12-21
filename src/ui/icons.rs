//! Иконки 12×12 из клеточек. K — контур (цвет текста), W — заливка, G — серый, Y — жёлтый,
//! P — розовый, B/w/L — Телеграм (голубой, белый, светлый сгиб), C — оранжевый Claude,
//! N/R — синий и красный флагов, D — тёмный (рисунок поверх светлой заливки).

use super::theme::{ICON_FILL, TEXT};
use super::widgets::snap_pos;
use eframe::egui::{Color32, Painter, Pos2, Rect, Vec2};

/// Клеток по стороне.
pub const GRID: usize = 12;

pub struct Icon {
    rows: [&'static str; GRID],
    /// Границы рисунка в клетках: x0, y0, x1, y1 (включительно).
    bounds: [usize; 4],
}

impl Icon {
    /// Иконка из 12 строк по 12 клеток (проверяется при сборке).
    pub const fn new(rows: [&'static str; GRID]) -> Self {
        let (mut x0, mut y0, mut x1, mut y1) = (GRID, GRID, 0, 0);
        let mut y = 0;
        while y < GRID {
            let row = rows[y].as_bytes();
            assert!(row.len() == GRID, "строка иконки не из 12 клеток");
            let mut x = 0;
            while x < GRID {
                if row[x] != b'.' {
                    x0 = if x < x0 { x } else { x0 };
                    y0 = if y < y0 { y } else { y0 };
                    x1 = if x > x1 { x } else { x1 };
                    y1 = if y > y1 { y } else { y1 };
                }
                x += 1;
            }
            y += 1;
        }
        assert!(x0 <= x1, "пустая иконка");
        Self { rows, bounds: [x0, y0, x1, y1] }
    }

    /// Левый верхний угол сетки так, чтобы центр самого рисунка (а не сетки 12×12)
    /// оказался в `center`. Поэтому все иконки стоят по одной линии, как бы ни были нарисованы.
    pub fn origin(&self, center: Pos2, cell: f32, ppp: f32) -> Pos2 {
        let [x0, y0, x1, y1] = self.bounds;
        let mid = Vec2::new((x0 + x1 + 1) as f32, (y0 + y1 + 1) as f32) * 0.5 * cell;
        snap_pos(center - mid, ppp)
    }

    /// Рисунок по центру `center`, клетка — `cell` точек экрана. Соседние клетки одного
    /// цвета в строке рисуются одним прямоугольником.
    pub fn paint(&self, painter: &Painter, center: Pos2, cell: f32, ppp: f32, alpha: f32) {
        let origin = self.origin(center, cell, ppp);
        for (y, row) in self.rows.iter().enumerate() {
            let row = row.as_bytes();
            let mut x = 0;
            while x < GRID {
                let ch = row[x];
                let run = row[x..].iter().take_while(|&&c| c == ch).count();
                if let Some(c) = color(ch) {
                    let min = origin + Vec2::new(x as f32 * cell, y as f32 * cell);
                    painter.rect_filled(Rect::from_min_size(min, Vec2::new(run as f32 * cell, cell)), 0.0, c.gamma_multiply(alpha));
                }
                x += run;
            }
        }
    }
}

/// Голубой Телеграма и оранжевый Claude — для иконок и подписей в меню «?».
pub const TG_BLUE: Color32 = Color32::from_rgb(42, 171, 238);
pub const CLAUDE_ORANGE: Color32 = Color32::from_rgb(217, 119, 87);

fn color(ch: u8) -> Option<Color32> {
    Some(match ch {
        b'K' => TEXT,
        b'W' => ICON_FILL,
        b'Y' => Color32::from_rgb(242, 193, 78),
        b'P' => Color32::from_rgb(243, 154, 176),
        b'G' => Color32::from_rgb(154, 154, 154),
        b'B' => TG_BLUE,
        b'w' => Color32::WHITE,
        b'L' => Color32::from_rgb(196, 230, 250),
        b'D' => Color32::from_rgb(40, 40, 40),
        b'N' => Color32::from_rgb(0, 57, 166),
        b'R' => Color32::from_rgb(213, 43, 30),
        b'C' => CLAUDE_ORANGE,
        _ => return None,
    })
}

pub const PENCIL: Icon = Icon::new([
    "........KK..",
    ".......KPPK.",
    "......KGKPK.",
    ".....KYYGK..",
    "....KYYYK...",
    "...KYYYK....",
    "..KYYYK.....",
    ".KWYYK......",
    ".KWWK.......",
    "KKKK........",
    "KK..........",
    "............",
]);

pub const ERASER: Icon = Icon::new([
    "............",
    "......KKKKK.",
    ".....KPPPPK.",
    "....KPPPPKK.",
    "...KPPPPKPK.",
    "..KWKPPKPK..",
    ".KWWWKKPK...",
    "KWWWWWKK....",
    "KWWWWKK.....",
    ".KKKKK......",
    "............",
    "............",
]);

/// Выделение: пунктирное лассо.
pub const SELECT: Icon = Icon::new([
    "............",
    "...KK..KK...",
    "..K......K..",
    ".K........K.",
    "............",
    ".K........K.",
    ".K........K.",
    "............",
    ".K........K.",
    "..K......K..",
    "...KK..KK...",
    "............",
]);

pub const UNDO: Icon = Icon::new([
    "............",
    "...K........",
    "..KK........",
    ".KKKKKKKKK..",
    "KKKKKKKKKKK.",
    ".KKKKKKKKKKK",
    "..KK.....KKK",
    "...K......KK",
    "..........KK",
    ".........KK.",
    ".......KKK..",
    "............",
]);

/// Повтор — зеркальная «Отмена».
pub const REDO: Icon = Icon::new([
    "............",
    "........K...",
    "........KK..",
    "..KKKKKKKKK.",
    ".KKKKKKKKKKK",
    "KKKKKKKKKKK.",
    "KKK.....KK..",
    "KK......K...",
    "KK..........",
    ".KK.........",
    "..KKK.......",
    "............",
]);

pub const TRASH: Icon = Icon::new([
    "....KKKK....",
    ".KKKKKKKKKK.",
    ".KKKKKKKKKK.",
    "............",
    "..KKKKKKKK..",
    "..KWKWWKWK..",
    "..KWKWWKWK..",
    "..KWKWWKWK..",
    "..KWKWWKWK..",
    "..KWKWWKWK..",
    "..KKKKKKKK..",
    "............",
]);

/// Копировать: два листа.
pub const COPY: Icon = Icon::new([
    "KKKKKKK.....",
    "KWWWWWK.....",
    "KWWWWWK.....",
    "KWWKKKKKKK..",
    "KWWKWWWWWK..",
    "KWWKWWWWWK..",
    "KKKKWWWWWK..",
    "...KWWWWWK..",
    "...KWWWWWK..",
    "...KWWWWWK..",
    "...KKKKKKK..",
    "............",
]);

/// Телеграм: голубой круг с белым самолётиком.
pub const TELEGRAM: Icon = Icon::new([
    "....BBBB....",
    "..BBBBBBBB..",
    ".BBBBBBBBBB.",
    ".BBBBBBBBwB.",
    "BBBBBBBwwwBB",
    "BBBBBwwwwwBB",
    "BBwwwwLwwBBB",
    "BBBwwLwwwBBB",
    ".BBBBwwwBBB.",
    ".BBBBBwBBBB.",
    "..BBBBBBBB..",
    "....BBBB....",
]);

/// Claude: оранжевая искра.
pub const CLAUDE: Icon = Icon::new([
    ".....C......",
    ".C...C...C..",
    "..C..C..C...",
    "...C.C.C....",
    "....CCC.....",
    "CCCCCCCCCCC.",
    "....CCC.....",
    "...C.C.C....",
    "..C..C..C...",
    ".C...C...C..",
    ".....C......",
    "............",
]);

/// Шестерёнка — меню «Файл и настройки».
pub const GEAR: Icon = Icon::new([
    "....KKKK....",
    ".KK.KKKK.KK.",
    ".KKKKKKKKKK.",
    "..KKKGGKKK..",
    "KKKKG..GKKKK",
    "KKKG....GKKK",
    "KKKG....GKKK",
    "KKKKG..GKKKK",
    "..KKKGGKKK..",
    ".KKKKKKKKKK.",
    ".KK.KKKK.KK.",
    "....KKKK....",
]);

// Иконки настроек (меню-шестерёнка): каждая показывает текущее значение.

/// Стирание зачёркиванием: зигзаг поверх «текста».
pub const SCRIBBLE: Icon = Icon::new([
    "............",
    "............",
    "GG.GGG.GG.G.",
    "............",
    "K...K...K...",
    "KK.KKK.KKK..",
    ".KKK.KKK.KK.",
    "..K...K...KK",
    "............",
    ".GGG.GG.GGG.",
    "............",
    "............",
]);

/// Стирание зачёркиванием выключено: строки «текста» целы, зигзага нет.
pub const SCRIBBLE_OFF: Icon = Icon::new([
    "............",
    "............",
    "KK.KKK.KK.K.",
    "............",
    "KKK.KK.KKK..",
    "............",
    "K.KKKK.KK.K.",
    "............",
    ".KKK.KK.KKK.",
    "............",
    "............",
    "............",
]);

/// Светлый лист.
pub const SUN: Icon = Icon::new([
    ".....YY.....",
    ".Y...YY...Y.",
    "..Y......Y..",
    "....KKKK....",
    "...KYYYYK...",
    "YY.KYYYYK.YY",
    "YY.KYYYYK.YY",
    "...KYYYYK...",
    "....KKKK....",
    "..Y......Y..",
    ".Y...YY...Y.",
    ".....YY.....",
]);

/// Тёмный лист.
pub const MOON: Icon = Icon::new([
    "....KKKK....",
    "..KKYYKK....",
    ".KYYYK......",
    ".KYYK.......",
    "KYYYK.......",
    "KYYYK.......",
    "KYYYYK......",
    "KYYYYYK...K.",
    ".KYYYYYKKKK.",
    ".KYYYYYYYK..",
    "..KKYYYYKK..",
    "....KKKK....",
]);

/// Формат листа, по порядку `Sheet::ALL`: стоя, лёжа, квадрат.
pub const SHEET: [Icon; 3] = [
    Icon::new([
        "..KKKKKKK...",
        "..KWWWWWKK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KWWWWWWK..",
        "..KKKKKKKK..",
        "............",
    ]),
    Icon::new([
        "............",
        "............",
        "KKKKKKKKKK..",
        "KWWWWWWWWKK.",
        "KWWWWWWWWWK.",
        "KWWWWWWWWWK.",
        "KWWWWWWWWWK.",
        "KWWWWWWWWWK.",
        "KWWWWWWWWWK.",
        "KKKKKKKKKKK.",
        "............",
        "............",
    ]),
    Icon::new([
        "............",
        ".KKKKKKKK...",
        ".KWWWWWWKK..",
        ".KWWWWWWWK..",
        ".KWWWWWWWK..",
        ".KWWWWWWWK..",
        ".KWWWWWWWK..",
        ".KWWWWWWWK..",
        ".KWWWWWWWK..",
        ".KKKKKKKKK..",
        "............",
        "............",
    ]),
];

/// Разлиновка листа, по порядку `Background::ALL`: клетка, линейка, точки, чистый.
/// Листок 10×10 у всех, меняется узор.
pub const RULING: [Icon; 4] = [
    Icon::new([
        "............",
        ".KKKKKKKKKK.",
        ".KWWGWWGWWK.",
        ".KWWGWWGWWK.",
        ".KGGGGGGGGK.",
        ".KWWGWWGWWK.",
        ".KWWGWWGWWK.",
        ".KGGGGGGGGK.",
        ".KWWGWWGWWK.",
        ".KWWGWWGWWK.",
        ".KKKKKKKKKK.",
        "............",
    ]),
    Icon::new([
        "............",
        ".KKKKKKKKKK.",
        ".KWWWWWWWWK.",
        ".KGGGGGGGGK.",
        ".KWWWWWWWWK.",
        ".KGGGGGGGGK.",
        ".KWWWWWWWWK.",
        ".KGGGGGGGGK.",
        ".KWWWWWWWWK.",
        ".KGGGGGGGGK.",
        ".KKKKKKKKKK.",
        "............",
    ]),
    Icon::new([
        "............",
        ".KKKKKKKKKK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWGWWGWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWGWWGWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KKKKKKKKKK.",
        "............",
    ]),
    Icon::new([
        "............",
        ".KKKKKKKKKK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KWWWWWWWWK.",
        ".KKKKKKKKKK.",
        "............",
    ]),
];

/// Открывать последнюю доску при запуске: часы («как было в прошлый раз»).
pub const RESTORE: Icon = Icon::new([
    "...KKKKKK...",
    "..K......K..",
    ".K...K....K.",
    "K....K.....K",
    "K....K.....K",
    "K....KKKK..K",
    "K..........K",
    "K..........K",
    ".K........K.",
    "..K......K..",
    "...KKKKKK...",
    "............",
]);

/// Последняя доска при запуске выключена: чистый лист с плюсом («начать новый»).
pub const RESTORE_OFF: Icon = Icon::new([
    ".KKKKKKK....",
    ".KWWWWWKK...",
    ".KWWWWWKWK..",
    ".KWWWWWKKKK.",
    ".KWWWWWWWWK.",
    ".KWWWDWWWWK.",
    ".KWWDDDWWWK.",
    ".KWWWDWWWWK.",
    ".KWWWWWWWWK.",
    ".KWWWWWWWWK.",
    ".KKKKKKKKKK.",
    "............",
]);

/// Флаг России (язык: русский).
pub const FLAG_RU: Icon = Icon::new([
    "............",
    "wwwwwwwwwwww",
    "wwwwwwwwwwww",
    "wwwwwwwwwwww",
    "NNNNNNNNNNNN",
    "NNNNNNNNNNNN",
    "NNNNNNNNNNNN",
    "RRRRRRRRRRRR",
    "RRRRRRRRRRRR",
    "RRRRRRRRRRRR",
    "............",
    "............",
]);

/// Флаг Великобритании (язык: английский).
pub const FLAG_EN: Icon = Icon::new([
    "............",
    "wNNNwRRwNNNw",
    "NwNNwRRwNNwN",
    "NNwNwRRwNwNN",
    "wwwwwRRwwwww",
    "RRRRRRRRRRRR",
    "wwwwwRRwwwww",
    "NNwNwRRwNwNN",
    "NwNNwRRwNNwN",
    "wNNNwRRwNNNw",
    "............",
    "............",
]);

pub const HELP: Icon = Icon::new([
    "...KKKKK....",
    "..KKWWWKK...",
    "..KK...KK...",
    ".......KK...",
    "......KK....",
    ".....KK.....",
    ".....KK.....",
    "............",
    ".....KK.....",
    ".....KK.....",
    "............",
    "............",
]);

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<(&'static str, &'static Icon)> {
        let mut v: Vec<(&str, &Icon)> = vec![
            ("PENCIL", &PENCIL), ("ERASER", &ERASER), ("SELECT", &SELECT), ("UNDO", &UNDO), ("REDO", &REDO),
            ("TRASH", &TRASH), ("COPY", &COPY), ("GEAR", &GEAR), ("HELP", &HELP), ("TELEGRAM", &TELEGRAM), ("CLAUDE", &CLAUDE),
            ("SCRIBBLE", &SCRIBBLE), ("SCRIBBLE_OFF", &SCRIBBLE_OFF), ("SUN", &SUN), ("MOON", &MOON), ("RESTORE", &RESTORE),
            ("RESTORE_OFF", &RESTORE_OFF), ("FLAG_RU", &FLAG_RU), ("FLAG_EN", &FLAG_EN),
        ];
        v.extend(RULING.iter().map(|i| ("RULING", i)));
        v.extend(SHEET.iter().map(|i| ("SHEET", i)));
        v
    }

    #[test]
    fn redo_is_mirrored_undo() {
        for (u, r) in UNDO.rows.iter().zip(REDO.rows) {
            assert_eq!(u.chars().rev().collect::<String>(), r);
        }
    }

    #[test]
    fn every_icon_drawing_is_centered_on_the_same_line() {
        let center = Pos2::new(100.0, 50.0);
        for ppp in [1.0f32, 1.25, 1.5, 2.0] {
            let cell = (2.0 * ppp).round().max(1.0) / ppp;
            for (name, icon) in all() {
                let o = icon.origin(center, cell, ppp);
                let [x0, y0, x1, y1] = icon.bounds;
                let mid = o + Vec2::new((x0 + x1 + 1) as f32, (y0 + y1 + 1) as f32) * 0.5 * cell;
                // В физических пикселях; при нечётной клетке (×1.25 → 3 px) точнее полпикселя нельзя.
                let off = (mid - center).abs() * ppp;
                assert!(off.x <= 0.501 && off.y <= 0.501, "{name} (×{ppp}): центр сдвинут на {off:?} px");
            }
        }
    }
}
