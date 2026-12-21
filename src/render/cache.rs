//! Листы на экране: картинка в памяти и текстура на видеокарте. Перерисовывается и
//! отправляется на видеокарту только изменившаяся часть листа.

use super::brush::Brush;
use super::page::{render_page, render_region, Scene};
use super::{page_top, PixRect, PAGE_H, PAGE_W};
use crate::doc::P;
use eframe::egui::{Color32, ColorImage, Context, Rect, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode};
use std::collections::HashMap;
use std::ops::RangeInclusive;

const PAGE_TEX: TextureOptions = TextureOptions {
    magnification: TextureFilter::Nearest, // при приближении — крупные пиксели
    minification: TextureFilter::Linear,
    wrap_mode: TextureWrapMode::ClampToEdge,
    mipmap_mode: None,
};

/// Запас вокруг изменившейся области: отпечаток кисти выходит за габариты штриха.
const PAD: f32 = 2.0;

struct Page {
    img: ColorImage,
    tex: TextureHandle,
    /// Что надо перерисовать из доски.
    stale: Option<PixRect>,
    /// Что изменилось в `img` и ещё не отправлено на видеокарту.
    upload: Option<PixRect>,
}

#[derive(Default)]
pub struct PageCache {
    pages: HashMap<usize, Page>,
    /// Сколько пикселей перерисовано с начала работы (для тестов).
    #[cfg(test)]
    pub rendered: usize,
}

impl PageCache {
    /// На листах изменилось то, что лежит в мировом прямоугольнике `r`.
    pub fn invalidate(&mut self, r: Rect) {
        let r = r.expand(PAD);
        for (&i, page) in &mut self.pages {
            let area = PixRect::covering(r, [0.0, page_top(i)], [PAGE_W, PAGE_H]);
            page.stale = PixRect::merge(page.stale, area);
        }
    }

    /// Изменилось всё (цвет листа, разлиновка).
    pub fn invalidate_all(&mut self) {
        for page in self.pages.values_mut() {
            page.stale = Some(PixRect::full([PAGE_W, PAGE_H]));
        }
    }

    /// Дорисовывает отрезок нового штриха прямо в картинки листов (без перерисовки).
    pub fn stamp(&mut self, a: P, b: P, brush: &Brush, color: Color32) {
        for (&i, page) in &mut self.pages {
            let top = page_top(i);
            let clip = PixRect::full([PAGE_W, PAGE_H]);
            let d = brush.line(&mut page.img, [a[0], a[1] - top], [b[0], b[1] - top], color, clip);
            page.upload = PixRect::merge(page.upload, d);
        }
    }

    /// Готовит листы `visible` к показу: новые рисует целиком, у остальных перерисовывает
    /// изменившееся, отправляет на видеокарту только изменённые части. Далёкие листы забывает.
    pub fn update(&mut self, ctx: &Context, visible: RangeInclusive<usize>, scene: &Scene) {
        let (first, last) = (*visible.start(), *visible.end());
        self.pages.retain(|&i, _| i + 2 >= first && i <= last + 2);
        for i in visible {
            match self.pages.get_mut(&i) {
                None => {
                    let img = render_page(i, scene);
                    #[cfg(test)]
                    {
                        self.rendered += PAGE_W * PAGE_H;
                    }
                    let tex = ctx.load_texture(format!("page-{i}"), img.clone(), PAGE_TEX);
                    self.pages.insert(i, Page { img, tex, stale: None, upload: None });
                }
                Some(page) => {
                    if let Some(r) = page.stale.take() {
                        render_region(&mut page.img, i, r, scene);
                        page.upload = PixRect::merge(page.upload, Some(r));
                        #[cfg(test)]
                        {
                            self.rendered += r.size()[0] * r.size()[1];
                        }
                    }
                    if let Some(r) = page.upload.take() {
                        let part = page.img.region_by_pixels([r.x0, r.y0], r.size());
                        page.tex.set_partial([r.x0, r.y0], part, PAGE_TEX);
                    }
                }
            }
        }
    }

    pub fn texture(&self, i: usize) -> Option<&TextureHandle> {
        self.pages.get(&i).map(|p| &p.tex)
    }

    /// Картинка листа (для тестов: то, что сейчас на экране).
    #[cfg(test)]
    pub fn image(&self, i: usize) -> Option<&ColorImage> {
        self.pages.get(&i).map(|p| &p.img)
    }

    #[cfg(test)]
    pub fn cached(&self) -> impl Iterator<Item = (usize, &ColorImage)> {
        self.pages.iter().map(|(&i, p)| (i, &p.img))
    }

    /// Есть ли неотрисованные изменения (для тестов).
    #[cfg(test)]
    pub fn is_settled(&self) -> bool {
        self.pages.values().all(|p| p.stale.is_none() && p.upload.is_none())
    }
}
