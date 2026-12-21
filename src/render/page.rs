//! Лист целиком или его часть: бумага, картинки, штрихи.

use super::brush::Brush;
use super::{Background, PageStyle, PixRect};
use crate::doc::{Doc, Items, Picture, P};
use eframe::egui::{pos2, Color32, ColorImage, Rect};

/// Запас вокруг габаритов штриха: отпечаток кисти выходит за них не больше чем на пиксель.
const PAD: f32 = 2.0;

/// Штрих, который рисуется прямо сейчас (его ещё нет в доске).
#[derive(Clone, Copy)]
pub struct Live<'a> {
    pub pts: &'a [P],
    pub width: f32,
    /// Цвет на листе (уже с учётом темы).
    pub color: Color32,
}

/// Всё, от чего зависят пиксели листа.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub doc: &'a Doc,
    pub style: PageStyle,
    /// Штрихи, которые сотрутся зачёркиванием (рисуются бледно); по возрастанию.
    pub faded: &'a [usize],
    /// Что не рисовать (выделение, которое сейчас тащат отдельным слоем).
    pub hidden: &'a Items,
    pub live: Option<Live<'a>>,
}

impl<'a> Scene<'a> {
    /// Доска как есть, без того, что сейчас делает мышь.
    pub fn plain(doc: &'a Doc, style: PageStyle) -> Self {
        const NOTHING: &Items = &Items { strokes: Vec::new(), pictures: Vec::new() };
        Self { doc, style, faded: &[], hidden: NOTHING, live: None }
    }
}

/// Лист `i` целиком.
pub fn render_page(i: usize, scene: &Scene) -> ColorImage {
    let size = scene.doc.sheet.size();
    let mut img = ColorImage::filled(size, Color32::TRANSPARENT);
    render_region(&mut img, i, PixRect::full(size), scene);
    img
}

/// Перерисовывает часть `r` листа `i` в его картинке `img`. Каждый пиксель выходит ровно
/// таким же, как при полной отрисовке: рисуется всё, что его касается, в том же порядке.
pub fn render_region(img: &mut ColorImage, i: usize, r: PixRect, scene: &Scene) {
    let style = &scene.style;
    fill_paper(img, r, style);
    let origin = [0.0, scene.doc.sheet.top(i)];
    let world = Rect::from_min_max(pos2(r.x0 as f32, origin[1] + r.y0 as f32), pos2(r.x1 as f32, origin[1] + r.y1 as f32));
    for (k, pic) in scene.doc.pictures.iter().enumerate() {
        if pic.rect().intersects(world) && !scene.hidden.has_picture(k) {
            draw_picture(img, pic, origin, 1.0, r);
        }
    }
    let mut brush = BrushCache::default();
    let reach = world.expand(PAD);
    for (k, s) in scene.doc.strokes.iter().enumerate() {
        if !s.rect().intersects(reach) || scene.hidden.has_stroke(k) {
            continue;
        }
        let c = style.ink(s.color);
        let c = if scene.faded.binary_search(&k).is_ok() { style.faded(c) } else { c };
        brush.get(s.width).ink(img, &s.points, origin, c, r);
    }
    if let Some(live) = scene.live {
        brush.get(live.width).ink(img, live.pts, origin, live.color, r);
    }
}

/// Последняя кисть: у штрихов подряд толщина обычно одна и та же.
#[derive(Default)]
struct BrushCache(Option<(f32, Brush)>);

impl BrushCache {
    fn get(&mut self, width: f32) -> &Brush {
        if self.0.as_ref().is_none_or(|(w, _)| *w != width) {
            self.0 = Some((width, Brush::new(width)));
        }
        &self.0.as_ref().unwrap().1
    }
}

/// Бумага с разлиновкой в части `r` листа (клетка/линейка/точки на шаге 24 px от края).
pub fn fill_paper(img: &mut ColorImage, r: PixRect, style: &PageStyle) {
    let (paper, g) = (style.paper, style.grid);
    // Красная линия полей у линейки, как в тетради.
    let margin = Color32::from_rgb((g.r() as u16 + 90).min(255) as u8, g.g().saturating_sub(20), g.b().saturating_sub(20));
    let [w, h] = img.resolution();
    let px = img.pixels_mut();
    for y in r.y0..r.y1 {
        let row = &mut px[y * w + r.x0..y * w + r.x1];
        let set = |row: &mut [Color32], x: usize, c: Color32| {
            if (r.x0..r.x1).contains(&x) {
                row[x - r.x0] = c;
            }
        };
        match style.bg {
            Background::Plain => row.fill(paper),
            Background::Grid => {
                if y >= 24 && y % 24 == 0 {
                    row.fill(g);
                } else {
                    row.fill(paper);
                    for x in (24..w).step_by(24) {
                        set(row, x, g);
                    }
                }
            }
            Background::Lines => {
                row.fill(if y >= 48 && (y - 48) % 32 == 0 { g } else { paper });
                set(row, 72, margin);
            }
            Background::Dots => {
                row.fill(paper);
                // Точки 2×2 в узлах клетки.
                if y >= 24 && y % 24 <= 1 && y - y % 24 < h {
                    for x in (24..w).step_by(24) {
                        set(row, x, g);
                        set(row, x + 1, g);
                    }
                }
            }
        }
    }
}

/// Цвет `top` поверх `under` (альфа уже умножена, как везде в egui).
fn over(top: Color32, under: Color32) -> Color32 {
    match top.a() {
        255 => top,
        0 => under,
        a => {
            let k = 255 - a as u32;
            let mix = |t: u8, u: u8| (t as u32 + (u as u32 * k + 127) / 255).min(255) as u8;
            Color32::from_rgba_premultiplied(mix(top.r(), under.r()), mix(top.g(), under.g()), mix(top.b(), under.b()), mix(a, under.a()))
        }
    }
}

/// Картинка с доски в `img`, только внутри `clip`. `origin` — мировые координаты левого
/// верхнего пикселя `img`, `scale` — пикселей `img` на мировой пиксель (у листа 1).
fn draw_picture(img: &mut ColorImage, pic: &Picture, origin: P, scale: f32, clip: PixRect) {
    let x0 = ((pic.pos[0] - origin[0]) * scale).round() as i64;
    let y0 = ((pic.pos[1] - origin[1]) * scale).round() as i64;
    let w = ((pic.size[0] * scale).round() as usize).max(1);
    let h = ((pic.size[1] * scale).round() as usize).max(1);
    let iw = img.width();
    let (cx0, cy0) = (x0.max(clip.x0 as i64), y0.max(clip.y0 as i64));
    let (cx1, cy1) = ((x0 + w as i64).min(clip.x1 as i64), (y0 + h as i64).min(clip.y1 as i64));
    if cx0 >= cx1 || cy0 >= cy1 {
        return;
    }
    let src = pic.src.scaled([w, h]);
    let (sp, dst) = (src.pixels(), img.pixels_mut());
    for y in cy0..cy1 {
        let srow = (y - y0) as usize * w;
        let drow = y as usize * iw;
        for x in cx0..cx1 {
            let d = &mut dst[drow + x as usize];
            *d = over(sp[srow + (x - x0) as usize], *d);
        }
    }
}

/// Выбранное (`items`) на прозрачном фоне: слой, который тащат мышкой вместо перерисовки листов.
/// `origin` — мировые координаты левого верхнего угла, `scale` — пикселей слоя на мировой
/// пиксель (меньше 1 только у очень больших выделений).
pub fn render_items(doc: &Doc, items: &Items, origin: P, size: [usize; 2], scale: f32, style: &PageStyle) -> ColorImage {
    let mut img = ColorImage::filled(size, Color32::TRANSPARENT);
    let all = PixRect::full(size);
    for pic in items.pictures.iter().filter_map(|&k| doc.pictures.get(k)) {
        draw_picture(&mut img, pic, origin, scale, all);
    }
    for s in items.strokes.iter().filter_map(|&k| doc.strokes.get(k)) {
        let c = style.ink(s.color);
        if scale == 1.0 {
            Brush::new(s.width).ink(&mut img, &s.points, origin, c, all);
        } else {
            let pts: Vec<P> = s.points.iter().map(|p| [(p[0] - origin[0]) * scale, (p[1] - origin[1]) * scale]).collect();
            Brush::new((s.width * scale).max(1.0)).ink(&mut img, &pts, [0.0, 0.0], c, all);
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Ink, Source};
    use crate::render::{Sheet, PAGE_H, PAGE_W};
    use std::sync::Arc;

    fn count(img: &ColorImage, c: Color32) -> usize {
        img.pixels().iter().filter(|&&p| p == c).count()
    }

    fn ink(pts: Vec<P>, width: f32) -> Arc<Ink> {
        Arc::new(Ink::new(pts, Color32::BLACK, width))
    }

    fn picture(pos: P, size: [f32; 2], img: &ColorImage) -> Picture {
        Picture::new(pos, size, Arc::new(Source::from_pixels(img).unwrap()))
    }

    fn doc(strokes: Vec<Arc<Ink>>, pictures: Vec<Picture>) -> Doc {
        Doc { strokes, pictures, ..Default::default() }
    }

    const GRID: PageStyle = PageStyle { paper: Color32::WHITE, grid: Color32::LIGHT_GRAY, bg: Background::Grid, dark: false };
    const PLAIN: PageStyle = PageStyle { bg: Background::Plain, ..GRID };

    /// Прежний чистый лист — новая разлиновка обязана совпадать с ним пиксель в пиксель.
    fn old_blank_page(style: &PageStyle) -> ColorImage {
        let mut img = ColorImage::filled([PAGE_W, PAGE_H], style.paper);
        let (w, h) = (PAGE_W, PAGE_H);
        let g = style.grid;
        match style.bg {
            Background::Plain => {}
            Background::Grid => {
                for y in (24..h).step_by(24) {
                    img.pixels_mut()[y * w..(y + 1) * w].fill(g);
                }
                for x in (24..w).step_by(24) {
                    for y in 0..h {
                        img.pixels_mut()[y * w + x] = g;
                    }
                }
            }
            Background::Lines => {
                for y in (48..h).step_by(32) {
                    img.pixels_mut()[y * w..(y + 1) * w].fill(g);
                }
                let margin = Color32::from_rgb((g.r() as u16 + 90).min(255) as u8, g.g().saturating_sub(20), g.b().saturating_sub(20));
                for y in 0..h {
                    img.pixels_mut()[y * w + 72] = margin;
                }
            }
            Background::Dots => {
                for y in (24..h).step_by(24) {
                    for x in (24..w).step_by(24) {
                        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            img.pixels_mut()[(y + dy) * w + x + dx] = g;
                        }
                    }
                }
            }
        }
        img
    }

    #[test]
    fn paper_is_the_same_as_before() {
        for dark in [false, true] {
            for bg in Background::ALL {
                let style = PageStyle::new(dark, bg);
                let empty = Doc::default();
                assert!(render_page(0, &Scene::plain(&empty, style)).pixels() == old_blank_page(&style).pixels(), "{bg:?}, тёмный {dark}");
            }
        }
    }

    /// Псевдослучайные числа без зависимостей (xorshift).
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % 10_000) as f32 / 10_000.0
        }
    }

    #[test]
    fn region_render_equals_full_render() {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let red = ColorImage::filled([7, 5], Color32::from_rgba_unmultiplied(200, 0, 0, 160));
        let mut strokes = Vec::new();
        for k in 0..60 {
            let (x, y) = (rng.next() * 900.0 - 50.0, rng.next() * 2400.0 - 50.0);
            let pts: Vec<P> = (0..(1 + k % 9)).map(|_| [x + rng.next() * 160.0 - 80.0, y + rng.next() * 160.0 - 80.0]).collect();
            let width = [1.0, 2.0, 3.0, 5.0, 8.0, 14.0, 2.5][k % 7];
            let color = [Color32::BLACK, crate::doc::INK_BW, Color32::from_rgb(0, 162, 232)][k % 3];
            strokes.push(Arc::new(Ink::new(pts, color, width)));
        }
        let pictures = (0..6).map(|_| picture([rng.next() * 700.0, rng.next() * 2200.0], [rng.next() * 300.0, rng.next() * 300.0], &red)).collect();
        let doc = doc(strokes, pictures);
        let faded = [3, 10, 11, 40];
        let hidden = Items { strokes: vec![5, 6], pictures: vec![2] };
        let live: Vec<P> = vec![[100.0, 1100.0], [300.0, 1200.0], [320.0, 1180.0]];
        for dark in [false, true] {
            for bg in Background::ALL {
                let scene = Scene {
                    doc: &doc,
                    style: PageStyle::new(dark, bg),
                    faded: &faded,
                    hidden: &hidden,
                    live: Some(Live { pts: &live, width: 5.0, color: Color32::GREEN }),
                };
                for page in 0..2 {
                    let full = render_page(page, &scene);
                    // Испортить картинку и перерисовать её кусками разного размера.
                    let mut img = ColorImage::filled([PAGE_W, PAGE_H], Color32::from_rgb(1, 2, 3));
                    let mut y = 0;
                    while y < PAGE_H {
                        let h = 1 + (rng.next() * 300.0) as usize;
                        let mut x = 0;
                        while x < PAGE_W {
                            let w = 1 + (rng.next() * 400.0) as usize;
                            let r = PixRect { x0: x, y0: y, x1: (x + w).min(PAGE_W), y1: (y + h).min(PAGE_H) };
                            render_region(&mut img, page, r, &scene);
                            x += w;
                        }
                        y += h;
                    }
                    assert!(img.pixels() == full.pixels(), "лист {page}, {bg:?}, тёмный {dark}");
                }
            }
        }
    }

    #[test]
    fn incremental_equals_full_render() {
        let pts: Vec<P> = (0..60).map(|i| [100.0 + i as f32 * 2.3, 200.0 + (i as f32 / 5.0).sin() * 30.0]).collect();
        // «На ходу»: по отрезку за кадр.
        let empty = Doc::default();
        let mut live = render_page(0, &Scene::plain(&empty, GRID));
        let brush = Brush::new(3.0);
        for w in pts.windows(2) {
            brush.line(&mut live, w[0], w[1], Color32::BLACK, PixRect::full([PAGE_W, PAGE_H]));
        }
        // Отрисовка доски после отпускания.
        let d = doc(vec![ink(pts, 3.0)], Vec::new());
        assert!(live.pixels() == render_page(0, &Scene::plain(&d, GRID)).pixels(), "после отпускания штрих не должен меняться");
    }

    #[test]
    fn pictures_lie_on_the_paper_under_the_ink() {
        let red = ColorImage::filled([50, 50], Color32::RED);
        let d = doc(vec![ink(vec![[90.0, 120.0], [200.0, 120.0]], 3.0)], vec![picture([100.0, 100.0], [50.0, 50.0], &red)]);
        let img = render_page(0, &Scene::plain(&d, GRID));
        let at = |x: usize, y: usize| img.pixels()[y * PAGE_W + x];
        assert_eq!(at(110, 140), Color32::RED, "картинка закрывает клетку");
        assert_eq!(at(120, 120), Color32::BLACK, "штрих поверх картинки");
        assert_eq!(at(160, 140), Color32::WHITE, "за краем картинки — лист");
        // Спрятанная (её тащат мышкой) не рисуется.
        let hidden = Items { strokes: Vec::new(), pictures: vec![0] };
        let img = render_page(0, &Scene { hidden: &hidden, ..Scene::plain(&d, GRID) });
        assert_ne!(img.pixels()[140 * PAGE_W + 110], Color32::RED);
    }

    #[test]
    fn picture_across_two_pages_is_split_between_them() {
        let blue = ColorImage::filled([20, 80], Color32::BLUE);
        let d = doc(Vec::new(), vec![picture([10.0, PAGE_H as f32 - 40.0], [20.0, 80.0], &blue)]);
        assert_eq!(count(&render_page(0, &Scene::plain(&d, GRID)), Color32::BLUE), 20 * 40, "низ первого листа");
        // Промежуток между листами (32 px) не рисуется, остаётся 8 строк.
        assert_eq!(count(&render_page(1, &Scene::plain(&d, GRID)), Color32::BLUE), 20 * 8, "верх второго");
        assert_eq!(Sheet::Portrait.stride(), PAGE_H as f32 + 32.0);
    }

    #[test]
    fn semi_transparent_picture_blends_with_the_paper() {
        let glass = ColorImage::filled([4, 4], Color32::from_rgba_unmultiplied(0, 0, 0, 128));
        let d = doc(Vec::new(), vec![picture([300.0, 300.0], [4.0, 4.0], &glass)]);
        let c = render_page(0, &Scene::plain(&d, PLAIN)).pixels()[301 * PAGE_W + 301];
        assert!((120..=135).contains(&c.r()) && c.a() == 255, "полупрозрачный чёрный на белом — серый: {c:?}");
    }

    #[test]
    fn lifted_layer_matches_the_page() {
        let red = ColorImage::filled([30, 20], Color32::RED);
        let d = doc(
            vec![ink(vec![[105.0, 110.0], [160.0, 131.5]], 3.0), ink(vec![[400.0, 400.0]], 5.0)],
            vec![picture([100.0, 100.0], [30.0, 20.0], &red)],
        );
        let sel = Items { strokes: vec![0], pictures: vec![0] };
        let page = render_page(0, &Scene::plain(&d, PLAIN));
        let origin = [98.0, 97.0];
        let layer = render_items(&d, &sel, origin, [70, 40], 1.0, &PLAIN);
        for y in 0..40 {
            for x in 0..70 {
                let l = layer.pixels()[y * 70 + x];
                if l.a() > 0 {
                    assert_eq!(l, page.pixels()[(y + 97) * PAGE_W + x + 98], "({x}, {y})");
                }
            }
        }
        assert!(count(&layer, Color32::RED) + count(&layer, Color32::BLACK) > 600);
    }
}
