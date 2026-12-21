//! Файлы: последняя доска при запуске, открыть, сохранить, экспорт в JPG, автосохранение.

use super::PaintPlus;
use crate::doc::file::{self, io_text, LoadError, Loaded};
use crate::doc::Items;
use crate::i18n::{fill, Tr};
use crate::render::export::{export_jpg, ExportError, MAX_PAGES};
use crate::view::nearest_zoom;
use eframe::egui::{self, Vec2};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const FILE_EXT: &str = "ppb";
/// Пауза после последнего изменения доски или настроек.
const AUTOSAVE_DELAY: Duration = Duration::from_millis(1500);
/// Как часто проверять, закончилась ли фоновая запись.
const POLL: Duration = Duration::from_millis(100);

/// Доска копируется (дёшево: штрихи и картинки общие), а файл пишет отдельный поток,
/// чтобы запись больших картинок не тормозила рисование.
#[derive(Default)]
pub struct Autosave {
    /// Когда появилось несохранённое изменение.
    changed: Option<Instant>,
    writing: Option<JoinHandle<Result<(), String>>>,
    /// Ту же ошибку второй раз подряд не показываем: иначе диск только для чтения
    /// давал бы уведомление каждые полторы секунды.
    last_error: Option<String>,
}

/// Имя файла без папки — для уведомлений.
fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

fn load_error(tr: &Tr, e: LoadError) -> String {
    match e {
        LoadError::Io(text) => text,
        LoadError::NotABoard => tr.not_a_board.to_owned(),
    }
}

impl Autosave {
    pub fn touch(&mut self) {
        self.changed = Some(Instant::now());
    }
}

impl PaintPlus {
    /// Открывает последнюю доску. Если это выключено в настройках, начинается новая доска,
    /// а прошлая сохраняется копией в saves.
    pub(super) fn restore_last_board(&mut self) {
        let tr = self.tr();
        let Some(path) = self.paths.last_board() else { return };
        if !self.settings.restore_last {
            let Some(dir) = self.paths.saves.clone().or_else(|| path.parent().map(Path::to_path_buf)) else { return };
            match archive_board(&path, &dir, tr.default_board) {
                Ok(Some(kept)) => self.set_toast(fill(tr.restored_clean, &[&file_name(&kept)])),
                Ok(None) => {}
                Err(e) => self.set_toast(fill(tr.archive_failed, &[&e])),
            }
            return;
        }
        match file::load(&path) {
            Ok(loaded) => {
                self.file = loaded.file.clone();
                self.apply_loaded(loaded);
            }
            Err(e) => self.set_toast(fill(tr.restore_failed, &[&load_error(tr, e)])),
        }
    }

    fn apply_loaded(&mut self, loaded: Loaded) {
        self.doc = loaded.doc;
        self.bottom = self.doc.bottom();
        if let Some([x, y]) = loaded.pan {
            self.cam.pan = Vec2::new(x, y);
        }
        if let Some(z) = loaded.zoom {
            self.cam.zoom_idx = nearest_zoom(z);
        }
        self.pages.invalidate_all();
    }

    pub(super) fn open(&mut self) {
        if let Some(path) = self.file_dialog().pick_file() {
            self.open_path(path);
        }
    }

    /// История отмены начинается заново: если бы открытие можно было отменить,
    /// Ctrl+S записал бы в открытый файл прошлую доску.
    pub(super) fn open_path(&mut self, path: PathBuf) {
        let tr = self.tr();
        match file::load(&path) {
            Ok(loaded) => {
                self.apply_loaded(loaded);
                self.history.clear();
                self.select(Items::default());
                self.clamp_view();
                self.set_toast(fill(tr.opened, &[&file_name(&path)]));
                self.file = Some(path);
                self.doc_changed();
            }
            Err(e) => self.set_toast(fill(tr.open_failed, &[&load_error(tr, e)])),
        }
    }

    pub(super) fn save(&mut self) {
        match self.file.clone() {
            Some(path) => self.save_to(path),
            None => self.save_as(),
        }
    }

    pub(super) fn save_as(&mut self) {
        let name = format!("{}.{FILE_EXT}", self.tr().default_board);
        if let Some(mut path) = self.file_dialog().set_file_name(name).save_file() {
            if path.extension().is_none() {
                path.set_extension(FILE_EXT);
            }
            self.save_to(path);
        }
    }

    pub(super) fn save_to(&mut self, path: PathBuf) {
        match file::save(&path, &self.doc, self.cam.pan.into(), self.cam.zoom(), None) {
            Ok(()) => {
                self.set_toast(fill(self.tr().saved, &[&file_name(&path)]));
                self.file = Some(path);
                self.start_autosave();
            }
            Err(e) => self.set_toast(fill(self.tr().save_failed, &[&e])),
        }
    }

    pub(super) fn export(&mut self) {
        let tr = self.tr();
        if self.doc.is_empty() {
            self.set_toast(tr.export_empty);
            return;
        }
        let name = self.file.as_ref().and_then(|p| p.file_stem()).map_or_else(|| tr.default_board.into(), |s| s.to_string_lossy());
        let mut dialog = rfd::FileDialog::new().add_filter(tr.filter_jpg, &["jpg", "jpeg"]).set_file_name(format!("{name}.jpg"));
        if let Some(dir) = self.dialog_dir() {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut path) = dialog.save_file() else { return };
        if path.extension().is_none() {
            path.set_extension("jpg");
        }
        match export_jpg(&path, &self.doc, self.settings.bg, self.num_pages() - 1) {
            Ok(()) => self.set_toast(fill(tr.exported, &[&file_name(&path)])),
            Err(e) => {
                let why = match e {
                    ExportError::TooManyPages => fill(tr.export_too_many, &[&MAX_PAGES]),
                    ExportError::Io(s) => s,
                };
                self.set_toast(fill(tr.export_failed, &[&why]));
            }
        }
    }

    fn file_dialog(&self) -> rfd::FileDialog {
        let d = rfd::FileDialog::new().add_filter(self.tr().filter_board, &[FILE_EXT]);
        match self.dialog_dir() {
            Some(dir) => d.set_directory(dir),
            None => d,
        }
    }

    /// Папка открытого файла, иначе папка сохранений.
    fn dialog_dir(&self) -> Option<PathBuf> {
        self.file.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).or_else(|| self.paths.saves.clone())
    }

    // -------------------------------------------------------- автосохранение

    /// Раз в кадр. Не посреди жеста и не пока пишется предыдущее сохранение.
    pub(super) fn autosave_tick(&mut self, ctx: &egui::Context) {
        self.finish_writing(false);
        if self.autosave.writing.is_some() {
            ctx.request_repaint_after(POLL);
        }
        if self.settings != self.saved_settings && self.autosave.changed.is_none() {
            self.autosave.touch();
        }
        let Some(at) = self.autosave.changed else { return };
        if self.gesture.is_some() {
            return;
        }
        let left = AUTOSAVE_DELAY.saturating_sub(at.elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
        } else if self.autosave.writing.is_none() {
            self.start_autosave();
            ctx.request_repaint_after(POLL);
        }
    }

    /// Сохраняет настройки и начинает фоновое сохранение доски.
    pub(super) fn start_autosave(&mut self) {
        self.finish_writing(true);
        self.autosave.changed = None;
        self.save_settings();
        let Some(path) = self.paths.autosave() else { return };
        let (doc, pan, zoom, file) = (self.doc.clone(), self.cam.pan.into(), self.cam.zoom(), self.file.clone());
        self.autosave.writing = Some(std::thread::spawn(move || file::save(&path, &doc, pan, zoom, file.as_deref())));
    }

    /// Забирает результат фоновой записи; `wait` — дождаться, если она ещё идёт.
    pub(super) fn finish_writing(&mut self, wait: bool) {
        let Some(writing) = self.autosave.writing.take_if(|w| wait || w.is_finished()) else { return };
        let result = writing.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        self.report_save(result);
    }

    fn save_settings(&mut self) {
        let Some(dir) = &self.paths.data else { return };
        if self.settings != self.saved_settings {
            let result = self.settings.save(dir);
            self.saved_settings = self.settings.clone();
            self.report_save(result);
        }
    }

    fn report_save(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.autosave.last_error = None,
            Err(e) if self.autosave.last_error.as_ref() != Some(&e) => {
                self.set_toast(fill(self.tr().autosave_failed, &[&e]));
                self.autosave.last_error = Some(e);
            }
            Err(_) => {}
        }
    }

    /// Сохранить всё и дождаться записи (выход из программы, тесты).
    pub(super) fn autosave_now(&mut self) {
        self.start_autosave();
        self.finish_writing(true);
    }

    pub(super) fn save_on_exit(&mut self) {
        self.autosave_now();
    }
}

/// Копирует доску `path` в папку `dir` под первым свободным именем «доска N.ppb» и
/// возвращает путь к копии. Пустую доску не копирует (Ok(None)).
fn archive_board(path: &Path, dir: &Path, prefix: &str) -> Result<Option<PathBuf>, String> {
    if !file::has_content(path) {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).map_err(|e| io_text(&e))?;
    let Some(target) = (1..10_000).map(|n| dir.join(format!("{prefix} {n}.{FILE_EXT}"))).find(|p| !p.exists()) else {
        return Ok(None);
    };
    std::fs::copy(path, &target).map_err(|e| io_text(&e))?;
    Ok(Some(target))
}

#[cfg(test)]
mod tests {
    use super::super::actions::Action;
    use super::*;
    use crate::doc::{Doc, Ink};
    use crate::i18n::{Lang, RU};
    use crate::settings::{Paths, AUTOSAVE_NAME};
    use crate::testkit::*;
    use eframe::egui::Color32;
    use std::sync::Arc;

    fn toast(app: &PaintPlus) -> String {
        app.toast.as_ref().map(|t| t.text.clone()).unwrap_or_default()
    }

    fn board(n: usize) -> Doc {
        let strokes = (0..n).map(|i| Arc::new(Ink::new(vec![[10.0, 10.0 + i as f32], [50.0, 20.0]], Color32::BLACK, 3.0))).collect();
        Doc { strokes, pictures: Vec::new() }
    }

    fn dirs(root: &TempDir) -> Paths {
        let paths = Paths { data: Some(root.join("appdata")), saves: Some(root.join("saves")) };
        for d in [&paths.data, &paths.saves].into_iter().flatten() {
            std::fs::create_dir_all(d).unwrap();
        }
        paths
    }

    #[test]
    fn autosave_goes_to_saves_folder_and_old_board_is_picked_up() {
        let root = TempDir::new("autosave");
        let paths = dirs(&root);
        // Старая доска лежит в папке настроек — её надо подхватить.
        file::save(&paths.data.as_ref().unwrap().join("autosave.ppb"), &board(1), [0.0, 24.0], 1.0, None).unwrap();
        let mut app = PaintPlus::with_paths(paths.clone(), Lang::Ru);
        assert_eq!(app.doc.strokes.len(), 1, "старая доска подхвачена");
        app.autosave_now();
        let saved = file::load(&paths.saves.as_ref().unwrap().join(AUTOSAVE_NAME)).unwrap();
        assert_eq!(saved.doc.strokes.len(), 1, "теперь доска сохраняется в папку сохранений");
        assert_eq!(app.dialog_dir(), paths.saves, "диалоги открываются в папке сохранений");
    }

    #[test]
    fn start_with_clean_page_keeps_previous_board() {
        let root = TempDir::new("restore");
        let paths = dirs(&root);
        let saves = paths.saves.clone().unwrap();
        file::save(&saves.join(AUTOSAVE_NAME), &board(1), [0.0, 24.0], 1.0, None).unwrap();

        // Включено (по умолчанию) — открывается последняя доска.
        assert_eq!(PaintPlus::with_paths(paths.clone(), Lang::Ru).doc.strokes.len(), 1);

        // Выключено — чистый лист, а прошлая доска отложена в saves как «доска 1.ppb».
        std::fs::write(paths.data.as_ref().unwrap().join("settings.json"), r#"{"restore_last": false}"#).unwrap();
        let app = PaintPlus::with_paths(paths, Lang::Ru);
        assert_eq!(app.doc.strokes.len(), 0, "чистый лист");
        let kept = saves.join(format!("{} 1.{FILE_EXT}", crate::i18n::RU.default_board));
        assert_eq!(file::load(&kept).unwrap().doc.strokes.len(), 1, "прошлая доска не потерялась");
        assert!(app.toast.as_ref().is_some_and(|t| t.text.contains("доска 1")));
    }

    #[test]
    fn pictures_are_autosaved_and_restored() {
        let root = TempDir::new("pictures-autosave");
        let paths = dirs(&root);
        let mut app = PaintPlus::with_paths(paths.clone(), Lang::Ru);
        app.insert_image(&sample(64, 32), None);
        app.autosave_now();
        let again = PaintPlus::with_paths(paths, Lang::Ru);
        assert_eq!(again.doc.pictures.len(), 1);
        assert_eq!(again.doc.pictures[0].pos, app.doc.pictures[0].pos);
        assert!(again.selected.is_empty(), "выделение не сохраняется");
    }

    #[test]
    fn opening_a_board_starts_undo_afresh() {
        let root = TempDir::new("open-undo");
        let opened = root.join("лекция.ppb");
        file::save(&opened, &board(3), [0.0, 16.0], 1.0, None).unwrap();
        let mut app = app();
        app.add_ink(Ink::new(vec![[1.0, 1.0]], Color32::RED, 3.0));
        app.open_path(opened.clone());
        assert_eq!(app.doc.strokes.len(), 3);
        assert_eq!(toast(&app), fill(RU.opened, &[&"лекция.ppb"]), "в уведомлении имя файла, без папки");
        // Ctrl+Z после открытия ничего не возвращает — и Ctrl+S пишет в файл именно его.
        app.run_action(Action::Undo);
        assert_eq!(app.doc.strokes.len(), 3, "открытую доску не отменить");
        assert!(!app.history.can_undo());
        app.save_to(opened.clone());
        assert_eq!(file::load(&opened).unwrap().doc.strokes.len(), 3);
        assert_eq!(app.file.as_deref(), Some(opened.as_path()));
    }

    #[test]
    fn opening_something_else_says_it_is_not_a_board() {
        let root = TempDir::new("open-junk");
        let junk = root.join("notes.ppb");
        std::fs::write(&junk, "просто текст").unwrap();
        let mut app = app();
        app.open_path(junk);
        assert_eq!(toast(&app), fill(RU.open_failed, &[&RU.not_a_board]));
        assert!(app.file.is_none());
    }

    #[test]
    fn failed_copy_of_the_previous_board_is_reported() {
        let root = TempDir::new("archive-fail");
        let data = root.join("appdata");
        std::fs::create_dir_all(&data).unwrap();
        // «saves» — файл, а не папка: копию туда не положить.
        std::fs::write(root.join("saves"), "").unwrap();
        file::save(&data.join("autosave.ppb"), &board(1), [0.0, 24.0], 1.0, None).unwrap();
        std::fs::write(data.join("settings.json"), r#"{"restore_last": false}"#).unwrap();
        let app = PaintPlus::with_paths(Paths { data: Some(data), saves: Some(root.join("saves")) }, Lang::Ru);
        assert!(toast(&app).starts_with(&fill(RU.archive_failed, &[&""])), "{}", toast(&app));
    }

    #[test]
    fn autosave_waits_for_the_pause_and_runs_in_background() {
        let root = TempDir::new("autosave-delay");
        let paths = dirs(&root);
        let target = paths.saves.as_ref().unwrap().join(AUTOSAVE_NAME);
        let mut h = harness_sized(Vec2::new(1200.0, 800.0), paths);
        drag(&mut h, &word(300.0, 300.0));
        assert!(!target.exists(), "сразу после штриха — ещё не пишем");
        std::thread::sleep(AUTOSAVE_DELAY);
        h.run_steps(2);
        assert!(h.state().autosave.changed.is_none(), "сохранение началось");
        h.state_mut().finish_writing(true);
        assert_eq!(file::load(&target).unwrap().doc.strokes.len(), 1);
    }

    #[test]
    fn the_same_save_error_is_shown_once() {
        let mut app = app();
        let fail = || Err::<(), _>("диск только для чтения".to_owned());
        app.report_save(fail());
        assert!(app.toast.take().is_some());
        app.report_save(fail());
        assert!(app.toast.is_none(), "та же ошибка — без нового уведомления");
        app.report_save(Ok(()));
        app.report_save(fail());
        assert!(app.toast.is_some(), "после удачной записи — снова");
    }

    #[test]
    fn exit_saves_the_current_view() {
        let root = TempDir::new("exit");
        let paths = dirs(&root);
        let mut app = PaintPlus::with_paths(paths.clone(), Lang::Ru);
        app.cam.pan.y = -300.0;
        app.save_on_exit();
        let saved = file::load(&paths.autosave().unwrap()).unwrap();
        assert_eq!(saved.pan, Some([app.cam.pan.x, -300.0]));
    }
}
