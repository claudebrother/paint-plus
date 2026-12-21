//! Строки интерфейса на русском и английском. `{}` в строке заменяется аргументами по порядку (`fill`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn tr(self) -> &'static Tr {
        match self {
            Lang::Ru => &RU,
            Lang::En => &EN,
        }
    }

    pub fn next(self) -> Lang {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }

    /// Русский, если система на русском, иначе английский.
    pub fn from_system() -> Lang {
        match sys_locale::get_locale() {
            Some(l) if l.to_lowercase().starts_with("ru") => Lang::Ru,
            _ => Lang::En,
        }
    }
}

/// Подпись сочетания клавиш для этой системы: на Mac вместо Ctrl — Cmd (egui так их и ловит).
pub fn keys(s: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") { s.replace("Ctrl", "Cmd").into() } else { s.into() }
}

pub fn fill(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    let mut args = args.iter();
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        if let Some(a) = args.next() {
            out.push_str(&a.to_string());
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

pub struct Tr {
    pub lang_name: &'static str,
    pub colors: [&'static str; 8],
    /// По порядку `Background::ALL`, со строчной буквы: идут после «Разлиновка:».
    pub ruling: [&'static str; 4],
    pub sheet: [&'static str; 3],
    pub default_board: &'static str,
    pub filter_board: &'static str,
    pub filter_jpg: &'static str,

    // меню-шестерёнка
    pub gear_tip: &'static str,
    pub menu_open: &'static str,
    pub menu_save: &'static str,
    pub menu_save_as: &'static str,
    pub menu_export: &'static str,
    pub settings: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    pub set_scribble: &'static str,
    pub tip_scribble: &'static str,
    pub set_page: &'static str,
    pub tip_page_light: &'static str,
    pub tip_page_dark: &'static str,
    pub set_ruling: &'static str,
    pub tip_ruling: &'static str,
    pub set_sheet: &'static str,
    pub tip_sheet: &'static str,
    pub sheet_clipped: &'static str,
    pub set_restore: &'static str,
    pub tip_restore: &'static str,
    pub set_lang: &'static str,
    pub tip_lang: &'static str,

    // панель
    pub tip_brush: &'static str,
    pub tip_eraser: &'static str,
    pub tip_select: &'static str,
    pub tip_bw: &'static str,
    pub tip_empty_slot: &'static str,
    pub tip_custom: &'static str,
    pub tip_eraser_size: &'static str,
    pub tip_width: &'static str,
    pub tip_undo: &'static str,
    pub tip_redo: &'static str,
    pub tip_clear: &'static str,
    pub tip_zoom: &'static str,
    pub tip_help: &'static str,
    pub tip_copy: &'static str,

    // пипетка
    pub custom_n: &'static str,
    pub remove: &'static str,
    pub done: &'static str,

    // уведомления
    pub restored_clean: &'static str,
    pub restore_failed: &'static str,
    pub archive_failed: &'static str,
    pub color_n_of: &'static str,
    pub autosave_failed: &'static str,
    pub saved: &'static str,
    pub save_failed: &'static str,
    pub opened: &'static str,
    pub open_failed: &'static str,
    pub not_a_board: &'static str,
    pub export_empty: &'static str,
    pub exported: &'static str,
    pub export_failed: &'static str,
    pub export_too_many: &'static str,
    pub copied: &'static str,
    pub picture_failed: &'static str,

    // справка «?»
    pub help_title: &'static str,
    pub help: [(&'static str, &'static str); 25],
    pub author_tip: &'static str,
}

pub const RU: Tr = Tr {
    lang_name: "Русский",
    colors: ["Красный", "Оранжевый", "Жёлтый", "Зелёный", "Бирюзовый", "Синий", "Фиолетовый", "Серый"],
    ruling: ["клетка", "линейка", "точки", "нет"],
    sheet: ["лист", "доска (лист боком)", "квадрат"],
    default_board: "доска",
    filter_board: "Доска Paint+",
    filter_jpg: "Изображение JPEG",

    gear_tip: "Файл и настройки",
    menu_open: "Открыть…",
    menu_save: "Сохранить",
    menu_save_as: "Сохранить как…",
    menu_export: "Экспорт в JPG…",
    settings: "Настройки",
    on: "вкл.",
    off: "выкл.",
    set_scribble: "Стирание зачёркиванием",
    tip_scribble: "Стирание зачёркиванием: {}",
    set_page: "Цвет листа",
    tip_page_light: "Цвет листа: светлый",
    tip_page_dark: "Цвет листа: тёмный",
    set_ruling: "Разлиновка",
    tip_ruling: "Разлиновка: {}",
    set_sheet: "Формат листа",
    tip_sheet: "Формат листа: {}",
    sheet_clipped: "Часть записей не влезла в лист. Верните прежний формат, и она появится",
    set_restore: "Открывать последнюю доску",
    tip_restore: "Открывать последнюю доску при запуске: {}\nЕсли выключено, прошлая доска сохраняется в папку saves",
    set_lang: "Язык",
    tip_lang: "Язык: {}",

    tip_brush: "Кисть (B)\nЗадержите мышь в конце штриха, и он станет прямой",
    tip_eraser: "Ластик (E)",
    tip_select: "Выделение (S)\nОбведите лассо или щёлкните по штриху или картинке",
    tip_bw: "Чёрный (на тёмном листе белый)",
    tip_empty_slot: "Добавить свой цвет",
    tip_custom: "Свой цвет\nЧтобы изменить, щёлкните дважды",
    tip_eraser_size: "Размер ластика",
    tip_width: "Толщина: {} px",
    tip_undo: "Отменить (Ctrl+Z)",
    tip_redo: "Повторить (Ctrl+Y)",
    tip_clear: "Очистить доску",
    tip_zoom: "Масштаб (Ctrl+колёсико)",
    tip_help: "Справка",
    tip_copy: "Копировать лист {} как картинку",

    custom_n: "Свой цвет {}",
    remove: "Удалить",
    done: "Готово",

    restored_clean: "Новая доска. Прошлая сохранена как {}",
    restore_failed: "Не удалось открыть прошлую доску: {}",
    archive_failed: "Не удалось сохранить копию прошлой доски: {}",
    color_n_of: "Цвет {} из {}",
    autosave_failed: "Не удалось автосохранить: {}",
    saved: "Сохранено: {}",
    save_failed: "Не удалось сохранить: {}",
    opened: "Открыто: {}",
    open_failed: "Не удалось открыть: {}",
    not_a_board: "это не доска Paint+",
    export_empty: "Нечего экспортировать: доска пуста",
    exported: "Экспортировано: {}",
    export_failed: "Не удалось экспортировать: {}",
    export_too_many: "в одну картинку помещается не больше {} листов",
    copied: "Лист {} скопирован",
    picture_failed: "Не удалось вставить: {}",

    help_title: "Управление",
    help: [
        ("Колёсико", "прокрутка"),
        ("Ctrl+колёсико", "масштаб"),
        ("ПКМ, СКМ, Пробел+ЛКМ", "двигать лист"),
        ("PgUp, PgDn, Home, End", "по листам"),
        ("Ctrl+=, Ctrl+-, Ctrl+0", "крупнее, мельче, 100%"),
        ("B, E, S", "кисть, ластик, выделение"),
        ("[ и ]", "тоньше, толще"),
        ("Задержать мышь в конце штриха", "прямая линия, с Shift угол кратен 15°"),
        ("Зачеркнуть кистью", "стереть"),
        ("ПКМ по цвету", "в очередь цветов или из неё"),
        ("Двойной ПКМ по листу", "следующий цвет"),
        ("Боковые кнопки мыши", "следующий, предыдущий цвет"),
        ("Двойной щелчок, Shift+щелчок", "изменить свой цвет"),
        ("Ctrl+V, перетащить файл", "вставить картинку"),
        ("Тянуть выделение", "переместить"),
        ("Тянуть за угол выделения", "изменить размер"),
        ("То же с Shift", "сохранить пропорции"),
        ("Delete или Backspace", "удалить выделенное"),
        ("Esc", "снять выделение"),
        ("Стрелки, Shift+стрелки", "сдвинуть на 1 или 10 px"),
        ("Ctrl+Z", "отменить"),
        ("Ctrl+Y, Ctrl+Shift+Z", "повторить"),
        ("Ctrl+O", "открыть"),
        ("Ctrl+S, Ctrl+Shift+S", "сохранить, сохранить как"),
        ("Ctrl+E", "экспорт в JPG"),
    ],
    author_tip: "???",
};

pub const EN: Tr = Tr {
    lang_name: "English",
    colors: ["Red", "Orange", "Yellow", "Green", "Turquoise", "Blue", "Purple", "Gray"],
    ruling: ["grid", "lines", "dots", "none"],
    sheet: ["page", "board (page on its side)", "square"],
    default_board: "board",
    filter_board: "Paint+ board",
    filter_jpg: "JPEG image",

    gear_tip: "File and settings",
    menu_open: "Open…",
    menu_save: "Save",
    menu_save_as: "Save as…",
    menu_export: "Export as JPG…",
    settings: "Settings",
    on: "on",
    off: "off",
    set_scribble: "Scribble out to erase",
    tip_scribble: "Scribble out to erase: {}",
    set_page: "Page color",
    tip_page_light: "Page color: light",
    tip_page_dark: "Page color: dark",
    set_ruling: "Ruling",
    tip_ruling: "Ruling: {}",
    set_sheet: "Page format",
    tip_sheet: "Page format: {}",
    sheet_clipped: "Some notes don't fit on the page. Switch back and they reappear",
    set_restore: "Reopen last board",
    tip_restore: "Reopen last board on start: {}\nWhen off, the previous board is kept in the saves folder",
    set_lang: "Language",
    tip_lang: "Language: {}",

    tip_brush: "Brush (B)\nHold the mouse still at the end of a stroke to make it straight",
    tip_eraser: "Eraser (E)",
    tip_select: "Select (S)\nDraw around items or click a stroke or picture",
    tip_bw: "Black (white on a dark page)",
    tip_empty_slot: "Add custom color",
    tip_custom: "Custom color\nDouble-click to edit",
    tip_eraser_size: "Eraser size",
    tip_width: "Size: {} px",
    tip_undo: "Undo (Ctrl+Z)",
    tip_redo: "Redo (Ctrl+Y)",
    tip_clear: "Clear board",
    tip_zoom: "Zoom (Ctrl+wheel)",
    tip_help: "Help",
    tip_copy: "Copy page {} as an image",

    custom_n: "Custom color {}",
    remove: "Remove",
    done: "Done",

    restored_clean: "New board. The previous one was saved as {}",
    restore_failed: "Couldn't open the last board: {}",
    archive_failed: "Couldn't save a copy of the previous board: {}",
    color_n_of: "Color {} of {}",
    autosave_failed: "Couldn't autosave: {}",
    saved: "Saved: {}",
    save_failed: "Couldn't save: {}",
    opened: "Opened: {}",
    open_failed: "Couldn't open: {}",
    not_a_board: "not a Paint+ board",
    export_empty: "Nothing to export: the board is empty",
    exported: "Exported: {}",
    export_failed: "Couldn't export: {}",
    export_too_many: "at most {} pages fit in one image",
    copied: "Page {} copied",
    picture_failed: "Couldn't insert: {}",

    help_title: "Controls",
    help: [
        ("Wheel", "scroll"),
        ("Ctrl+wheel", "zoom"),
        ("Right, middle or Space+drag", "move the page"),
        ("PgUp, PgDn, Home, End", "go through pages"),
        ("Ctrl+=, Ctrl+-, Ctrl+0", "zoom in, zoom out, 100%"),
        ("B, E, S", "brush, eraser, select"),
        ("[ and ]", "thinner, thicker"),
        ("Hold the mouse still at the end of a stroke", "straight line, Shift snaps to 15°"),
        ("Scribble out with the brush", "erase"),
        ("Right-click a color", "add to or remove from the queue"),
        ("Double right-click the page", "next color"),
        ("Mouse side buttons", "next, previous color"),
        ("Double-click, Shift+click", "edit a custom color"),
        ("Ctrl+V or drop a file", "insert a picture"),
        ("Drag a selection", "move"),
        ("Drag a selection corner", "resize"),
        ("Shift+drag a corner", "keep proportions"),
        ("Delete or Backspace", "delete the selection"),
        ("Esc", "deselect"),
        ("Arrows, Shift+arrows", "move by 1 or 10 px"),
        ("Ctrl+Z", "undo"),
        ("Ctrl+Y, Ctrl+Shift+Z", "redo"),
        ("Ctrl+O", "open"),
        ("Ctrl+S, Ctrl+Shift+S", "save, save as"),
        ("Ctrl+E", "export as JPG"),
    ],
    author_tip: "???",
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Строки с подстановками: в обоих языках их одинаково.
    fn templates(t: &Tr) -> Vec<(&'static str, &'static str)> {
        vec![
            ("tip_scribble", t.tip_scribble),
            ("tip_ruling", t.tip_ruling),
            ("tip_sheet", t.tip_sheet),
            ("tip_restore", t.tip_restore),
            ("tip_lang", t.tip_lang),
            ("tip_width", t.tip_width),
            ("tip_copy", t.tip_copy),
            ("custom_n", t.custom_n),
            ("restored_clean", t.restored_clean),
            ("restore_failed", t.restore_failed),
            ("archive_failed", t.archive_failed),
            ("color_n_of", t.color_n_of),
            ("autosave_failed", t.autosave_failed),
            ("saved", t.saved),
            ("save_failed", t.save_failed),
            ("opened", t.opened),
            ("open_failed", t.open_failed),
            ("export_empty", t.export_empty),
            ("exported", t.exported),
            ("export_failed", t.export_failed),
            ("export_too_many", t.export_too_many),
            ("copied", t.copied),
            ("picture_failed", t.picture_failed),
        ]
    }

    #[test]
    fn both_languages_have_the_same_placeholders() {
        for ((name, ru), (_, en)) in templates(&RU).into_iter().zip(templates(&EN)) {
            assert_eq!(ru.matches("{}").count(), en.matches("{}").count(), "{name}: разное число {{}}");
        }
    }

    #[test]
    fn nothing_is_left_empty() {
        for t in [&RU, &EN] {
            assert!(t.colors.iter().chain(t.ruling.iter()).all(|s| !s.is_empty()));
            assert!(t.help.iter().all(|(k, v)| !k.is_empty() && !v.is_empty()));
            assert!(templates(t).iter().all(|(_, s)| !s.is_empty()));
        }
    }

    #[test]
    fn fill_replaces_in_order() {
        assert_eq!(fill("Цвет {} из {}", &[&2, &5]), "Цвет 2 из 5");
        assert_eq!(fill("no args", &[]), "no args");
    }

    #[test]
    fn languages_cycle() {
        assert_eq!(Lang::Ru.next(), Lang::En);
        assert_eq!(Lang::En.next(), Lang::Ru);
    }
}
