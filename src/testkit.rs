//! Общее для тестов: временные папки, образцы, «мышь» и «клавиатура» для окна программы.

use crate::app::PaintPlus;
use crate::doc::P;
use crate::i18n::Lang;
use crate::settings::Paths;
use eframe::egui::{self, Color32, ColorImage, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2};
use egui_kittest::Harness;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

pub type App = Harness<'static, PaintPlus>;

/// Своя временная папка для каждого теста и запуска: тесты не мешают друг другу,
/// даже если два `cargo test` идут одновременно. Удаляется в конце теста.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("paint-plus-test-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl std::ops::Deref for TempDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Картинка-образец: слева красная половина, справа синяя.
pub fn sample(w: usize, h: usize) -> ColorImage {
    let px = (0..w * h).map(|i| if i % w < w / 2 { Color32::RED } else { Color32::BLUE }).collect();
    ColorImage::new([w, h], px)
}

/// Зигзаг «туда-обратно» по горизонтали поверх области x∈[x0,x1], y∈[y0,y1].
pub fn zigzag(x0: f32, x1: f32, y0: f32, y1: f32, passes: usize) -> Vec<P> {
    let mut pts = Vec::new();
    for i in 0..=passes {
        let y = y0 + (y1 - y0) * i as f32 / passes as f32;
        let (a, b) = if i % 2 == 0 { (x0, x1) } else { (x1, x0) };
        for j in 0..=20 {
            pts.push([a + (b - a) * j as f32 / 20.0, y]);
        }
    }
    pts
}

/// Программа без окна и без папок (ничего не сохраняет), язык — русский.
pub fn app() -> PaintPlus {
    PaintPlus::with_paths(Paths::default(), Lang::Ru)
}

/// Окно программы 1200×800 — с настоящим шрифтом и стилем.
pub fn harness() -> App {
    harness_sized(Vec2::new(1200.0, 800.0), Paths::default())
}

pub fn harness_sized(size: Vec2, paths: Paths) -> App {
    let mut h = Harness::builder().with_size(size).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::ui::theme::install(&cc.egui_ctx);
        PaintPlus::with_paths(paths, Lang::Ru)
    });
    h.run_steps(3);
    h
}

fn settle(h: &mut App) {
    h.step();
    h.run_steps(2);
}

/// Нажать левую кнопку в первой точке и провести через остальные (не отпуская).
pub fn press_and_move(h: &mut App, pts: &[Pos2]) {
    h.hover_at(pts[0]);
    h.drag_at(pts[0]);
    for p in pts {
        h.hover_at(*p);
    }
    settle(h);
}

pub fn release(h: &mut App, at: Pos2) {
    h.drop_at(at);
    settle(h);
}

pub fn drag(h: &mut App, pts: &[Pos2]) {
    press_and_move(h, pts);
    release(h, *pts.last().unwrap());
}

/// Щелчок как у человека: нажатие, пара кадров, отпускание.
pub fn click(h: &mut App, at: Pos2) {
    h.hover_at(at);
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    h.step();
    h.step();
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    settle(h);
}

/// Нажать и отпустить кнопку мыши в одном кадре (боковые кнопки).
pub fn tap(h: &mut App, at: Pos2, button: PointerButton) {
    h.hover_at(at);
    h.event(Event::PointerButton { pos: at, button, pressed: true, modifiers: Modifiers::NONE });
    h.event(Event::PointerButton { pos: at, button, pressed: false, modifiers: Modifiers::NONE });
    settle(h);
}

pub fn right_double_click(h: &mut App, at: Pos2) {
    h.hover_at(at);
    for _ in 0..2 {
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
        }
    }
    settle(h);
}

pub fn key(h: &mut App, modifiers: Modifiers, k: Key) {
    h.key_press_modifiers(modifiers, k);
    settle(h);
}

pub fn wheel(h: &mut App, lines: f32, modifiers: Modifiers) {
    h.hover_at(Pos2::new(600.0, 400.0));
    h.event(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: Vec2::new(0.0, lines), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers });
    h.step();
    h.run_steps(30);
}

/// Лассо вокруг прямоугольника (обход по углам; замыкается само).
pub fn lasso(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Pos2> {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| Pos2::new(x, y)).to_vec()
}

/// «Слово» — волнистая линия, как рукописный текст.
pub fn word(x0: f32, y0: f32) -> Vec<Pos2> {
    (0..=47).map(|i| Pos2::new(x0 + i as f32 * 3.0, y0 + 14.0 * (i as f32 * 3.0 / 9.0).sin())).collect()
}

/// Энергичное зачёркивание туда-обратно (8 проходов).
pub fn scribble(x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<Pos2> {
    zigzag(x0, x1, y0, y1, 8).into_iter().map(|[x, y]| Pos2::new(x, y)).collect()
}

/// Файл, брошенный в окно (в настоящей программе такие даёт eframe).
#[derive(Debug)]
pub struct TestFile(pub PathBuf);

impl egui::DroppedFile for TestFile {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}
