//! Настройки (запоминаются между запусками) и папки программы.

use crate::doc::file::io_text;
use crate::doc::{normalize_color, INK_BW};
use crate::i18n::Lang;
use crate::render::Background;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const BRUSH_SIZES: [f32; 6] = [1.0, 2.0, 3.0, 5.0, 8.0, 14.0];
pub const ERASER_SIZES: [f32; 6] = [6.0, 10.0, 16.0, 24.0, 34.0, 46.0];
/// Сколько слотов для своих цветов (нижний ряд палитры).
pub const CUSTOM_SLOTS: usize = 8;
/// Восемь основных цветов (верхний ряд палитры); названия — в `i18n` (`Tr::colors`).
pub const MAIN: [Color32; 8] = [
    Color32::from_rgb(237, 28, 36),
    Color32::from_rgb(255, 127, 39),
    Color32::from_rgb(255, 201, 14),
    Color32::from_rgb(34, 177, 76),
    Color32::from_rgb(0, 162, 232),
    Color32::from_rgb(63, 72, 204),
    Color32::from_rgb(163, 73, 164),
    Color32::from_rgb(127, 127, 127),
];
/// Текущая версия настроек (см. `Settings::migrate`).
const VERSION: u32 = 2;
const FILE: &str = "settings.json";
/// Имя файла автосохранения в папке сохранений.
pub const AUTOSAVE_NAME: &str = "автосохранение.ppb";
/// Где автосохранение лежало до папки saves (в папке настроек).
const OLD_AUTOSAVE_NAME: &str = "autosave.ppb";

/// Настройки, которые запоминаются между запусками. Цвета в файле — `[r, g, b, a]`.
#[derive(PartialEq, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Версия настроек. До 2 чёрный цвет был инвертивным — при загрузке переводим (см. `migrate`).
    /// В старых файлах поля нет — тогда это 0 (а не версия по умолчанию), чтобы сработал перевод.
    #[serde(default)]
    pub version: u32,
    pub dark: bool,
    pub bg: Background,
    pub scribble_erase: bool,
    pub width: f32,
    /// В экранных пикселях.
    pub eraser_radius: f32,
    pub color: Color32,
    /// Очередь цветов для двойного ПКМ (выбираются ПКМ по палитре).
    pub reserve: Vec<Color32>,
    /// Открывать последнюю доску при запуске (иначе — чистый лист, прошлая доска откладывается в saves).
    pub restore_last: bool,
    /// Свои цвета (нижний ряд палитры), по слотам; None — пустой слот.
    pub custom: Vec<Option<Color32>>,
    /// Язык; None — ещё не выбирали (тогда берётся язык системы).
    pub lang: Option<Lang>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            dark: false,
            bg: Background::Grid,
            scribble_erase: true,
            width: 3.0,
            eraser_radius: 10.0,
            color: INK_BW,
            reserve: Vec::new(),
            restore_last: true,
            custom: vec![None; CUSTOM_SLOTS],
            lang: None,
        }
    }
}

impl Settings {
    /// Настройки из папки `dir` (нет файла или он испорчен — по умолчанию).
    pub fn load(dir: Option<&Path>) -> Self {
        let mut s = dir
            .and_then(|d| std::fs::read_to_string(d.join(FILE)).ok())
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .unwrap_or_default()
            .migrate();
        s.sanitize();
        s
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(dir).map_err(|e| io_text(&e))?;
        std::fs::write(dir.join(FILE), json).map_err(|e| io_text(&e))
    }

    pub fn lang(&self) -> Lang {
        self.lang.unwrap_or(Lang::Ru)
    }

    /// Старые настройки (версия < 2): там чёрный был инвертивным — переводим его в INK_BW.
    fn migrate(mut self) -> Self {
        if self.version < 2 {
            for c in std::iter::once(&mut self.color).chain(&mut self.reserve) {
                if *c == Color32::BLACK {
                    *c = INK_BW;
                }
            }
            self.version = VERSION;
        }
        self
    }

    /// Значения из файла — только допустимые: толщины из списков, цвета непрозрачные,
    /// очередь без повторов, ровно `CUSTOM_SLOTS` слотов.
    fn sanitize(&mut self) {
        let nearest = |v: f32, list: &[f32], default: f32| {
            if !v.is_finite() {
                return default;
            }
            let v = v.clamp(list[0], list[list.len() - 1]);
            list.iter().copied().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(default)
        };
        let d = Self::default();
        self.width = nearest(self.width, &BRUSH_SIZES, d.width);
        self.eraser_radius = nearest(self.eraser_radius, &ERASER_SIZES, d.eraser_radius);
        self.color = normalize_color(self.color);
        self.custom.resize(CUSTOM_SLOTS, None);
        for c in self.custom.iter_mut().flatten() {
            *c = Color32::from_rgb(c.r(), c.g(), c.b());
        }
        let mut queue = Vec::new();
        for c in self.reserve.drain(..).map(normalize_color) {
            if !queue.contains(&c) && queue.len() < 1 + MAIN.len() + CUSTOM_SLOTS {
                queue.push(c);
            }
        }
        self.reserve = queue;
    }
}

/// Папки программы. Без них (в тестах) ничего не сохраняется.
#[derive(Clone, Default)]
pub struct Paths {
    /// Настройки: папка программы в системе (на Windows `%APPDATA%\PaintPlus\data`).
    pub data: Option<PathBuf>,
    /// Доски и автосохранение: `paint-plus\saves` (на Mac и Linux — `~/Documents/Paint+`).
    pub saves: Option<PathBuf>,
}

impl Paths {
    pub fn from_env() -> Self {
        let data = directories::ProjectDirs::from("", "", "PaintPlus").map(|d| d.data_dir().to_path_buf());
        let saves = std::env::current_exe().ok().and_then(|exe| {
            let exe_dir = exe.parent()?;
            // На Mac программа лежит внутри пакета .app, туда писать нельзя: на Mac и Linux доски
            // хранятся в «Документах», как у обычных программ. На Windows — рядом с программой.
            let dir = if cfg!(windows) || project_dir(exe_dir).is_some() {
                saves_dir_for(exe_dir)
            } else {
                let user = directories::UserDirs::new()?;
                user.document_dir().unwrap_or(user.home_dir()).join("Paint+")
            };
            std::fs::create_dir_all(&dir).ok()?;
            Some(dir)
        });
        Self { data, saves }
    }

    /// Куда автосохраняется доска: в saves (если папки нет — по-старому, в папку настроек).
    pub fn autosave(&self) -> Option<PathBuf> {
        self.saves.as_ref().map(|d| d.join(AUTOSAVE_NAME)).or_else(|| self.data.as_ref().map(|d| d.join(OLD_AUTOSAVE_NAME)))
    }

    /// Последняя доска: из папки сохранений, а если её там ещё нет — из старого места
    /// (папки настроек), чтобы доска не потерялась при переезде.
    pub fn last_board(&self) -> Option<PathBuf> {
        [self.saves.as_ref().map(|d| d.join(AUTOSAVE_NAME)), self.data.as_ref().map(|d| d.join(OLD_AUTOSAVE_NAME))]
            .into_iter()
            .flatten()
            .find(|p| p.exists())
    }
}

/// Папка сохранений: `paint-plus\saves` рядом с программой или выше (запуск из `target\release`).
/// Не нашли `paint-plus` — `saves` рядом с программой.
pub fn saves_dir_for(exe_dir: &Path) -> PathBuf {
    project_dir(exe_dir).unwrap_or_else(|| exe_dir.to_path_buf()).join("saves")
}

/// Папка проекта `paint-plus` рядом с программой или выше (запуск из `target\release`).
fn project_dir(exe_dir: &Path) -> Option<PathBuf> {
    if exe_dir.join("paint-plus").is_dir() {
        return Some(exe_dir.join("paint-plus"));
    }
    exe_dir.ancestors().find(|a| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("paint-plus"))).map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::TempDir;

    /// Прежние настройки (цвета как `[u8; 4]`) — файл обязан выглядеть так же байт в байт.
    #[derive(Serialize)]
    struct OldSettings {
        version: u32,
        dark: bool,
        bg: Background,
        scribble_erase: bool,
        width: f32,
        eraser_radius: f32,
        color: [u8; 4],
        reserve: Vec<[u8; 4]>,
        restore_last: bool,
        custom: Vec<Option<[u8; 4]>>,
        lang: Option<Lang>,
    }

    fn old(s: &Settings) -> OldSettings {
        OldSettings {
            version: s.version,
            dark: s.dark,
            bg: s.bg,
            scribble_erase: s.scribble_erase,
            width: s.width,
            eraser_radius: s.eraser_radius,
            color: s.color.to_array(),
            reserve: s.reserve.iter().map(|c| c.to_array()).collect(),
            restore_last: s.restore_last,
            custom: s.custom.iter().map(|c| c.map(|c| c.to_array())).collect(),
            lang: s.lang,
        }
    }

    #[test]
    fn file_format_is_unchanged() {
        let mut s = Settings { dark: true, bg: Background::Dots, width: 5.0, color: MAIN[2], lang: Some(Lang::En), ..Settings::default() };
        s.reserve = vec![INK_BW, MAIN[0]];
        s.custom[3] = Some(Color32::from_rgb(1, 2, 3));
        for s in [Settings::default(), s] {
            let new = serde_json::to_string_pretty(&s).unwrap();
            assert_eq!(new, serde_json::to_string_pretty(&old(&s)).unwrap());
            let dir = TempDir::new("settings-format");
            s.save(&dir).unwrap();
            assert_eq!(Settings::load(Some(dir.path())), s, "читается обратно");
        }
    }

    #[test]
    fn old_settings_turn_black_into_the_inverse_color() {
        let dir = TempDir::new("settings-migrate");
        std::fs::write(dir.join(FILE), r#"{"color": [0,0,0,255], "reserve": [[0,0,0,255],[237,28,36,255]]}"#).unwrap();
        let s = Settings::load(Some(dir.path()));
        assert_eq!(s.color, INK_BW);
        assert_eq!(s.reserve, vec![INK_BW, MAIN[0]]);
        assert_eq!(s.version, VERSION);
        // Новые настройки (версия 2) — чёрный так и остаётся чёрным.
        std::fs::write(dir.join(FILE), r#"{"version": 2, "color": [0,0,0,255]}"#).unwrap();
        assert_eq!(Settings::load(Some(dir.path())).color, Color32::BLACK);
    }

    #[test]
    fn hostile_settings_are_tamed() {
        let dir = TempDir::new("settings-hostile");
        std::fs::write(
            dir.join(FILE),
            r#"{"version": 2, "width": 1e9, "eraser_radius": -1e300, "color": [9, 8, 7, 3],
                "reserve": [[1,1,1,1],[1,1,1,255],[0,0,0,0],[0,0,0,0]], "custom": [[5,5,5,0]]}"#,
        )
        .unwrap();
        let s = Settings::load(Some(dir.path()));
        assert_eq!(s.width, 14.0, "ближайшая толщина из списка");
        assert_eq!(s.eraser_radius, 10.0, "бесконечность — по умолчанию");
        assert_eq!(s.color, Color32::from_rgb(9, 8, 7));
        assert_eq!(s.reserve, vec![Color32::from_rgb(1, 1, 1), INK_BW], "без повторов, непрозрачные");
        assert_eq!(s.custom.len(), CUSTOM_SLOTS);
        assert_eq!(s.custom[0], Some(Color32::from_rgb(5, 5, 5)));
        // Огромная очередь не растёт больше палитры.
        let many: Vec<String> = (0..1000).map(|i| format!("[{},0,0,255]", i % 256)).collect();
        std::fs::write(dir.join(FILE), format!(r#"{{"version": 2, "reserve": [{}]}}"#, many.join(","))).unwrap();
        assert_eq!(Settings::load(Some(dir.path())).reserve.len(), 1 + MAIN.len() + CUSTOM_SLOTS);
        // Испорченный файл — настройки по умолчанию.
        std::fs::write(dir.join(FILE), "{not json").unwrap();
        assert_eq!(Settings::load(Some(dir.path())), Settings::default());
    }

    #[test]
    fn saves_folder_is_inside_paint_plus() {
        let root = TempDir::new("saves-folder");
        let project = root.join("paint-plus");
        std::fs::create_dir_all(project.join("target").join("release")).unwrap();
        // Paint+.exe рядом с папкой paint-plus (как C:\PROJ\edtech\Paint+.exe).
        assert_eq!(saves_dir_for(&root), project.join("saves"));
        // Запуск из папки сборки внутри paint-plus.
        assert_eq!(saves_dir_for(&project.join("target").join("release")), project.join("saves"));
        // Где-то ещё — saves рядом с программой.
        let other = root.join("other");
        assert_eq!(saves_dir_for(&other), other.join("saves"));
    }
}
