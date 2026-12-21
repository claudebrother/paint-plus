//! Файл доски (.ppb): JSON со штрихами, картинками и положением вида.
//!
//! Версия 1: чёрный был обратным цветом (белел на тёмном листе). С версии 2 обратный цвет
//! хранится отдельной меткой `INK_BW`, а чёрный остаётся чёрным. С версии 3 есть картинки
//! (`images`). С версии 4 есть формат листа (`sheet`, без него — A4 стоя). Старые версии должны читаться всегда: архивные доски в saves не пересохраняются.

use super::picture::MAX_SIDE;
use super::{normalize_color, sane_point, Doc, Ink, Picture, Source, INK_BW, P};
use crate::render::Sheet;
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const VERSION: u32 = 4;
/// Предел толщины штриха из файла (у кисти самая толстая 14).
const MAX_WIDTH: f32 = 64.0;

#[derive(Deserialize)]
struct BoardIn {
    version: u32,
    strokes: Vec<InkIn>,
    #[serde(default)]
    images: Vec<PictureIn>,
    /// Непонятный формат (из будущей версии или испорченный) читается как A4 стоя.
    #[serde(default)]
    sheet: Option<serde_json::Value>,
    #[serde(default)]
    pan: Option<[f32; 2]>,
    #[serde(default)]
    zoom: Option<f32>,
    /// Открытый файл (пишет только автосохранение).
    #[serde(default)]
    file: Option<String>,
}

#[derive(Deserialize)]
struct InkIn {
    c: Color32,
    w: f32,
    p: Vec<P>,
}

/// Левый верхний угол и размер на доске (мировые px); файл картинки в base64.
#[derive(Deserialize)]
struct PictureIn {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    data: String,
}

/// То же для записи: всё берётся из доски по ссылкам, без копий.
#[derive(Serialize)]
struct BoardOut<'a> {
    version: u32,
    strokes: Vec<InkOut<'a>>,
    images: Vec<PictureOut<'a>>,
    sheet: Sheet,
    pan: [f32; 2],
    zoom: f32,
    file: Option<&'a str>,
}

#[derive(Serialize)]
struct InkOut<'a> {
    c: Color32,
    w: f32,
    p: &'a [P],
}

#[derive(Serialize)]
struct PictureOut<'a> {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    data: &'a str,
}

pub struct Loaded {
    pub doc: Doc,
    pub pan: Option<[f32; 2]>,
    pub zoom: Option<f32>,
    pub file: Option<PathBuf>,
}

pub fn save(path: &Path, doc: &Doc, pan: [f32; 2], zoom: f32, file: Option<&Path>) -> Result<(), String> {
    let file = file.map(|f| f.to_string_lossy());
    let board = BoardOut {
        version: VERSION,
        strokes: doc.strokes.iter().map(|s| InkOut { c: s.color, w: s.width, p: &s.points }).collect(),
        images: doc
            .pictures
            .iter()
            .map(|p| PictureOut { x: p.pos[0], y: p.pos[1], w: p.size[0], h: p.size[1], data: &p.src.data })
            .collect(),
        sheet: doc.sheet,
        pan,
        zoom,
        file: file.as_deref(),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io_text(&e))?;
    }
    // Временный файл, сброс на диск, переименование: при сбое или отключении питания
    // остаётся либо старая доска, либо новая целиком.
    let tmp = path.with_extension("tmp");
    let write = || -> std::io::Result<()> {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        serde_json::to_writer(&mut out, &board)?;
        out.flush()?;
        out.get_ref().sync_all()
    };
    write().map_err(|e| io_text(&e))?;
    std::fs::rename(&tmp, path).map_err(|e| io_text(&e))
}

pub fn load(path: &Path) -> Result<Loaded, LoadError> {
    let file = read(path)?;
    let old = file.version < 2;
    let strokes = file
        .strokes
        .into_iter()
        .filter_map(|s| {
            let points: Vec<P> = s.p.into_iter().filter_map(sane_point).collect();
            if points.is_empty() {
                return None;
            }
            let width = if s.w.is_finite() { s.w.clamp(1.0, MAX_WIDTH) } else { 3.0 };
            // В старой доске чёрный был обратным цветом, им он и остаётся.
            let color = if old && s.c == Color32::BLACK { INK_BW } else { normalize_color(s.c) };
            Some(Arc::new(Ink::new(points, color, width)))
        })
        .collect();
    let pictures = file
        .images
        .into_iter()
        .map(|f| {
            let src = Arc::new(Source::from_board(f.data));
            let natural = src.pixels.resolution();
            let side = |v: f32, natural: usize| {
                if v.is_finite() { v.clamp(1.0, MAX_SIDE as f32) } else { natural.min(MAX_SIDE) as f32 }
            };
            let size = [side(f.w, natural[0]), side(f.h, natural[1])];
            Picture::new(sane_point([f.x, f.y]).unwrap_or_default(), size, src)
        })
        .collect();
    Ok(Loaded {
        doc: Doc { strokes, pictures, sheet: file.sheet.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default() },
        pan: file.pan.filter(|p| p.iter().all(|v| v.is_finite())),
        zoom: file.zoom.filter(|z| z.is_finite() && *z > 0.0),
        file: file.file.map(PathBuf::from),
    })
}

/// Есть ли на доске хоть что-нибудь (картинки не раскодируются).
pub fn has_content(path: &Path) -> bool {
    read(path).is_ok_and(|f| f.strokes.iter().any(|s| !s.p.is_empty()) || !f.images.is_empty())
}

/// Почему доска не открылась.
#[derive(Debug, PartialEq)]
pub enum LoadError {
    /// Файл не прочитать; текст от системы (см. `io_text`).
    Io(String),
    /// Файл прочитан, но это не доска Paint+.
    NotABoard,
}

fn read(path: &Path) -> Result<BoardIn, LoadError> {
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        // Не UTF-8: картинка или другой двоичный файл.
        std::io::ErrorKind::InvalidData => LoadError::NotABoard,
        _ => LoadError::Io(io_text(&e)),
    })?;
    serde_json::from_str(&text).map_err(|_| LoadError::NotABoard)
}

/// Текст ошибки системы для уведомления вида «Не удалось …: {}»: без «(os error N)»,
/// без точки в конце и со строчной буквы.
pub fn io_text(e: &std::io::Error) -> String {
    let full = e.to_string();
    let text = full.split(" (os error ").next().unwrap_or_default().trim_end_matches('.');
    let mut rest = text.chars();
    match (rest.next(), rest.clone().next()) {
        // Аббревиатуру в начале не трогаем.
        (Some(first), second) if !second.is_some_and(char::is_uppercase) => first.to_lowercase().chain(rest).collect(),
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{sample, TempDir};

    fn ink(c: Color32) -> Arc<Ink> {
        Arc::new(Ink::new(vec![[1.0, 1.0], [5.0, 5.0]], c, 3.0))
    }

    #[test]
    fn old_boards_keep_black_inverting_new_boards_keep_black_black() {
        let dir = TempDir::new("board-version");
        // Старая доска (версия 1): чёрный → инвертивный, остальные цвета как есть.
        let old = dir.join("old.ppb");
        std::fs::write(&old, r#"{"version":1,"strokes":[{"c":[0,0,0,255],"w":3,"p":[[1,1],[5,5]]},{"c":[255,255,255,255],"w":3,"p":[[1,1],[5,5]]}]}"#).unwrap();
        let doc = load(&old).unwrap().doc;
        assert_eq!(doc.strokes[0].color, INK_BW);
        assert_eq!(doc.strokes[1].color, Color32::WHITE);
        // Новая доска: чёрный из своего слота так и остаётся чёрным.
        let new = dir.join("new.ppb");
        save(&new, &Doc { strokes: vec![ink(Color32::BLACK), ink(INK_BW)], ..Doc::default() }, [0.0, 0.0], 1.0, None).unwrap();
        let doc = load(&new).unwrap().doc;
        assert_eq!(doc.strokes[0].color, Color32::BLACK);
        assert_eq!(doc.strokes[1].color, INK_BW);
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = TempDir::new("board-roundtrip");
        let path = dir.join("t.ppb");
        let strokes = vec![
            Arc::new(Ink::new(vec![[0.0, 0.0], [10.0, 5.0]], Color32::RED, 3.0)),
            Arc::new(Ink::new(vec![[20.0, 20.0]], Color32::BLUE, 6.0)),
        ];
        let file = dir.join("mine.ppb");
        save(&path, &Doc { strokes: strokes.clone(), ..Doc::default() }, [1.0, 2.0], 1.5, Some(&file)).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.doc.strokes.len(), 2);
        assert_eq!(loaded.doc.strokes[0].points, strokes[0].points);
        assert_eq!(loaded.doc.strokes[1].color, Color32::BLUE);
        assert_eq!((loaded.pan, loaded.zoom, loaded.file), (Some([1.0, 2.0]), Some(1.5), Some(file)));
        assert!(!path.with_extension("tmp").exists(), "временный файл переименован");
    }

    #[test]
    fn pictures_survive_save_and_load() {
        let dir = TempDir::new("board-v3");
        let path = dir.join("pictures.ppb");
        let img = sample(30, 12);
        let src = Arc::new(Source::from_pixels(&img).unwrap());
        let doc = Doc {
            strokes: vec![Arc::new(Ink::new(vec![[5.0, 5.0], [50.0, 9.0]], INK_BW, 3.0))],
            pictures: vec![Picture::new([100.0, 1100.0], [60.0, 24.0], src.clone())], ..Default::default()
        };
        save(&path, &doc, [0.0, 16.0], 1.0, None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\"version\":4,\"strokes\":"), "новый формат");
        let loaded = load(&path).unwrap().doc;
        assert_eq!(loaded.strokes.len(), 1);
        let pic = &loaded.pictures[0];
        assert_eq!((pic.pos, pic.size), ([100.0, 1100.0], [60.0, 24.0]));
        assert_eq!(pic.src.pixels.pixels(), img.pixels(), "пиксели те же");
        assert_eq!(pic.src.data, src.data, "картинка сохранена как есть");
        assert_eq!(loaded.bottom(), 1124.0, "картинка учитывается в высоте доски");
    }

    #[test]
    fn version_2_board_without_pictures_still_loads() {
        let dir = TempDir::new("board-v2");
        let path = dir.join("v2.ppb");
        std::fs::write(&path, r#"{"version":2,"strokes":[{"c":[0,0,0,255],"w":3,"p":[[1,1],[5,5]]}],"pan":[0,16],"zoom":1}"#).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.doc.strokes.len(), 1);
        assert_eq!(loaded.doc.strokes[0].color, Color32::BLACK, "в версии 2 чёрный — это чёрный");
        assert!(loaded.doc.pictures.is_empty());
        assert_eq!(loaded.zoom, Some(1.0));
        assert_eq!(loaded.doc.sheet, Sheet::Portrait, "старые доски — A4 стоя");
    }

    #[test]
    fn sheet_format_is_saved_and_junk_reads_as_portrait() {
        let dir = TempDir::new("board-sheet");
        let path = dir.join("sheet.ppb");
        for sheet in Sheet::ALL {
            save(&path, &Doc { sheet, ..Doc::default() }, [0.0, 0.0], 1.0, None).unwrap();
            assert_eq!(load(&path).unwrap().doc.sheet, sheet);
        }
        std::fs::write(&path, r#"{"version":9,"strokes":[],"sheet":"Hexagon"}"#).unwrap();
        assert_eq!(load(&path).unwrap().doc.sheet, Sheet::Portrait, "непонятный формат не ломает доску");
    }

    #[test]
    fn hostile_board_is_tamed_on_load() {
        let dir = TempDir::new("board-hostile");
        let path = dir.join("evil.ppb");
        // 1e300 в f32 — бесконечность; 1e30 — конечное, но за краем доски.
        let good = Source::from_pixels(&sample(4, 4)).unwrap().data;
        std::fs::write(
            &path,
            format!(
                r#"{{"version":3,"strokes":[
                    {{"c":[10,20,30,7],"w":1e9,"p":[[1e300,5],[10,1e30],[20,30]]}},
                    {{"c":[0,0,0,255],"w":-5,"p":[[1e300,1e300]]}},
                    {{"c":[0,0,0,0],"w":1e300,"p":[[3,4]]}}],
                  "images":[{{"x":1e30,"y":-1e30,"w":1e9,"h":1e300,"data":"{good}"}}],
                  "pan":[1e300,0],"zoom":-2}}"#
            ),
        )
        .unwrap();
        let loaded = load(&path).unwrap();
        let s = &loaded.doc.strokes;
        assert_eq!(s.len(), 2, "штрих без единой нормальной точки выброшен");
        assert_eq!(s[0].points, vec![[10.0, crate::doc::LIMIT], [20.0, 30.0]], "бесконечные точки выброшены, далёкие прижаты");
        assert_eq!(s[0].width, MAX_WIDTH);
        assert_eq!(s[0].color, Color32::from_rgb(10, 20, 30), "полупрозрачных чернил не бывает");
        assert_eq!(s[1].width, 3.0, "бесконечная толщина — обычная");
        let pic = &loaded.doc.pictures[0];
        assert_eq!(pic.pos, [crate::doc::LIMIT, -crate::doc::LIMIT]);
        assert_eq!(pic.size, [MAX_SIDE as f32, 4.0], "огромная сторона урезана, бесконечная — по самой картинке");
        assert_eq!((loaded.pan, loaded.zoom), (None, None));
        assert!(loaded.doc.bottom() <= crate::doc::LIMIT + MAX_WIDTH);
    }

    #[test]
    fn unreadable_picture_is_kept_and_saved_back_unchanged() {
        let dir = TempDir::new("board-broken-picture");
        let path = dir.join("broken.ppb");
        let junk = "SGVsbG8sIHdvcmxkIQ=="; // «Hello, world!» — не картинка
        std::fs::write(&path, format!(r#"{{"version":3,"strokes":[],"images":[{{"x":10,"y":20,"w":30,"h":40,"data":"{junk}"}}]}}"#)).unwrap();
        let loaded = load(&path).unwrap().doc;
        assert_eq!(loaded.pictures.len(), 1, "картинка не пропала");
        assert_eq!(loaded.pictures[0].src.pixels.pixels(), &crate::doc::picture::PLACEHOLDER[..], "рисуется заглушкой");
        assert!(has_content(&path));
        save(&path, &loaded, [0.0, 0.0], 1.0, None).unwrap();
        let again = load(&path).unwrap().doc;
        assert_eq!(again.pictures[0].src.data, junk, "данные записаны обратно как были");
        assert_eq!((again.pictures[0].pos, again.pictures[0].size), ([10.0, 20.0], [30.0, 40.0]));
    }

    #[test]
    fn errors_read_well_after_a_colon() {
        let dir = TempDir::new("board-errors");
        let png = dir.join("picture.ppb");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0xFF, 0xFE]).unwrap();
        assert_eq!(load(&png).err(), Some(LoadError::NotABoard), "двоичный файл");
        let json = dir.join("other.ppb");
        std::fs::write(&json, r#"{"name": "not a board"}"#).unwrap();
        assert_eq!(load(&json).err(), Some(LoadError::NotABoard), "чужой JSON");
        let missing = load(&dir.join("missing.ppb")).err();
        assert!(matches!(&missing, Some(LoadError::Io(t)) if !t.is_empty() && !t.contains("os error") && !t.ends_with('.')), "{missing:?}");
        assert_eq!(io_text(&std::io::Error::other("Access is denied.")), "access is denied");
        assert_eq!(io_text(&std::io::Error::other("NTFS is busy")), "NTFS is busy");
    }

    #[test]
    fn empty_board_has_no_content() {
        let dir = TempDir::new("board-empty");
        let path = dir.join("empty.ppb");
        save(&path, &Doc::default(), [0.0, 0.0], 1.0, None).unwrap();
        assert!(!has_content(&path));
        assert!(!has_content(&dir.join("missing.ppb")));
    }
}
