//! Стирание зачёркиванием: распознать зачёркивание и найти, что оно накрыло.

use super::ink::{bounds, cross, dist_point_seg, dot, sub, Ink, P};
use std::sync::Arc;

/// Точки ломаной через равные промежутки `spacing`, чтобы скорость мыши не влияла на анализ.
pub fn resample(points: &[P], spacing: f32) -> Vec<P> {
    let mut out = Vec::new();
    let Some(&first) = points.first() else { return out };
    out.push(first);
    let mut prev = first;
    let mut carry = 0.0;
    for &p in &points[1..] {
        let seg = sub(p, prev);
        let len = dot(seg, seg).sqrt();
        if len <= f32::EPSILON {
            continue;
        }
        let mut t = spacing - carry;
        while t <= len {
            out.push([prev[0] + seg[0] * t / len, prev[1] + seg[1] * t / len]);
            t += spacing;
        }
        carry = len - (t - spacing);
        prev = p;
    }
    out
}

/// Похож ли штрих на зачёркивание (а не на письмо).
///
/// Зачёркивание — это «туда-обратно» вдоль одной оси: рука проходит почти всю ширину
/// зачёркнутого, разворачивается и идёт назад, раз за разом. У письма развороты поперёк
/// строки (вверх-вниз у букв «и», «м», «ш»…), а вдоль строки рука идёт в одну сторону.
/// Поэтому берём главную ось росчерка и считаем длинные проходы вдоль неё:
/// нужно хотя бы 5 проходов, каждый ≥ 60% размаха, и росчерк вытянут вдоль оси.
/// `spacing` — шаг анализа в мировых единицах (≈ 6 экранных пикселей).
pub fn is_scribble(points: &[P], spacing: f32) -> bool {
    let rs = resample(points, spacing);
    if rs.len() < 10 {
        return false;
    }
    // Главная ось — по ковариации точек.
    let n = rs.len() as f32;
    let mean = rs.iter().fold([0.0, 0.0], |m, p| [m[0] + p[0] / n, m[1] + p[1] / n]);
    let (mut xx, mut xy, mut yy) = (0.0f32, 0.0f32, 0.0f32);
    for p in &rs {
        let d = sub(*p, mean);
        xx += d[0] * d[0];
        xy += d[0] * d[1];
        yy += d[1] * d[1];
    }
    let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
    let axis = [angle.cos(), angle.sin()];
    let perp = [-axis[1], axis[0]];
    let along: Vec<f32> = rs.iter().map(|p| dot(sub(*p, mean), axis)).collect();
    let span = |v: &mut dyn Iterator<Item = f32>| {
        let (lo, hi) = v.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)));
        hi - lo
    };
    let range = span(&mut along.iter().copied());
    let width = span(&mut rs.iter().map(|p| dot(sub(*p, mean), perp)));
    // Слишком маленькое (буква) или не вытянутое вдоль оси — не зачёркивание.
    if range < 6.0 * spacing || width > 0.6 * range {
        return false;
    }

    // Проходы вдоль оси: разворот засчитываем, только если откатились на 35% размаха —
    // мелкие петли букв («о», «а») так не считаются.
    let hysteresis = 0.35 * range;
    let mut sweeps: Vec<f32> = Vec::new();
    let (mut start, mut extreme, mut dir) = (along[0], along[0], 0i8);
    for &v in &along[1..] {
        match dir {
            0 => {
                if (v - start).abs() >= hysteresis {
                    dir = if v > start { 1 } else { -1 };
                    extreme = v;
                }
            }
            1 if v > extreme => extreme = v,
            -1 if v < extreme => extreme = v,
            _ => {
                if (v - extreme).abs() >= hysteresis {
                    sweeps.push((extreme - start).abs());
                    start = extreme;
                    extreme = v;
                    dir = -dir;
                }
            }
        }
    }
    if dir != 0 {
        sweeps.push((extreme - start).abs());
    }
    let long_sweeps = sweeps.iter().filter(|&&s| s >= 0.6 * range).count();

    let (min, max) = bounds(&rs);
    let diag = (max[0] - min[0]).hypot(max[1] - min[1]).max(f32::EPSILON);
    let length = (rs.len() - 1) as f32 * spacing;
    long_sweeps >= 5 && length > 3.0 * diag
}

/// Выпуклая оболочка точек (обход против часовой стрелки, алгоритм Эндрю).
fn convex_hull(points: &[P]) -> Vec<P> {
    let mut pts: Vec<P> = points.to_vec();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    // Нижняя половина оболочки, потом верхняя (те же точки в обратном порядке).
    fn half<'a>(hull: &mut Vec<P>, pts: impl Iterator<Item = &'a P>) {
        let start = hull.len();
        for &p in pts {
            while hull.len() >= start + 2 && cross(sub(hull[hull.len() - 1], hull[hull.len() - 2]), sub(p, hull[hull.len() - 2])) <= 0.0 {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    let mut hull: Vec<P> = Vec::with_capacity(pts.len() * 2);
    half(&mut hull, pts.iter());
    half(&mut hull, pts.iter().rev());
    hull
}

/// Внутри ли точка выпуклого многоугольника (или ближе `pad` к его краю).
fn near_hull(p: P, hull: &[P], pad: f32) -> bool {
    let n = hull.len();
    let inside = (0..n).all(|i| cross(sub(hull[(i + 1) % n], hull[i]), sub(p, hull[i])) >= 0.0);
    inside || (0..n).any(|i| dist_point_seg(p, hull[i], hull[(i + 1) % n]) <= pad)
}

/// Какие штрихи накрыты зачёркиванием (индексы в `strokes`, по возрастанию).
/// Область зачёркивания — его выпуклая оболочка (а не прямоугольник: так косое
/// зачёркивание не цепляет соседние слова). Стирается любой штрих, который хотя бы
/// краем задел эту область.
pub fn scribble_targets(scribble: &[P], width: f32, strokes: &[Arc<Ink>]) -> Vec<usize> {
    let hull = convex_hull(scribble);
    if hull.len() < 3 {
        return Vec::new();
    }
    let pad = width * 0.5 + 3.0;
    let (min, max) = bounds(&hull);
    let (min, max) = ([min[0] - pad, min[1] - pad], [max[0] + pad, max[1] + pad]);
    strokes
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            if s.max[0] < min[0] || s.min[0] > max[0] || s.max[1] < min[1] || s.min[1] > max[1] {
                return false;
            }
            // Равномерные точки вдоль штриха, чтобы не пропустить касание между точками мыши.
            let mut samples = resample(&s.points, 3.0);
            samples.extend(s.points.last());
            samples.iter().any(|&p| near_hull(p, &hull, pad))
        })
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::zigzag;
    use eframe::egui::Color32;

    fn ink(points: Vec<P>) -> Arc<Ink> {
        Arc::new(Ink::new(points, Color32::BLACK, 3.0))
    }

    #[test]
    fn scribble_detection() {
        assert!(is_scribble(&zigzag(0.0, 120.0, 0.0, 30.0, 6), 6.0), "энергичное зачёркивание");
        let line: Vec<P> = (0..50).map(|i| [i as f32 * 4.0, 0.0]).collect();
        assert!(!is_scribble(&line, 6.0), "прямая");
        let w = vec![[0.0, 0.0], [10.0, 40.0], [20.0, 10.0], [30.0, 40.0], [40.0, 0.0]];
        assert!(!is_scribble(&w, 6.0), "буква «w» (3 разворота)");
        let sine: Vec<P> = (0..200).map(|i| [i as f32 * 3.0, 40.0 * (i as f32 / 15.0).sin()]).collect();
        assert!(!is_scribble(&sine, 6.0), "синусоида");
    }

    #[test]
    fn scribble_erases_everything_it_touches() {
        let word = ink(vec![[10.0, 10.0], [30.0, 20.0], [50.0, 10.0], [70.0, 20.0]]);
        let far = ink(vec![[300.0, 10.0], [360.0, 20.0]]);
        let long = ink(vec![[0.0, 15.0], [1000.0, 15.0]]);
        let s = zigzag(0.0, 80.0, 5.0, 25.0, 6);
        assert!(is_scribble(&s, 6.0));
        // Стирается слово и длинная линия, которую зачёркивание задело краем; далёкий штрих — нет.
        assert_eq!(scribble_targets(&s, 3.0, &[word, far, long]), vec![0, 2]);
    }

    /// Ломаная по опорным точкам, по 8 промежуточных точек на отрезок (как мышь).
    fn polyline(keys: &[P]) -> Vec<P> {
        let mut pts = vec![keys[0]];
        for w in keys.windows(2) {
            for k in 1..=8 {
                let t = k as f32 / 8.0;
                pts.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
            }
        }
        pts
    }

    /// Наклон письма: верх буквы сдвинут вправо.
    fn slanted(pts: Vec<P>, slant: f32) -> Vec<P> {
        pts.into_iter().map(|[x, y]| [x - y * slant, y]).collect()
    }

    /// Письменные «и» подряд: у каждой буквы два штриха вверх-вниз (развороты поперёк строки).
    fn word_i(letters: usize, h: f32) -> Vec<P> {
        let w = h * 0.6;
        let mut keys = vec![[0.0, 0.0]];
        for i in 0..letters {
            let x = i as f32 * w;
            keys.extend([[x + 0.25 * w, -h], [x + 0.35 * w, 0.0], [x + 0.65 * w, -h], [x + 0.75 * w, 0.0], [x + w, -0.3 * h]]);
        }
        polyline(&keys)
    }

    /// Письменные «о» подряд: петли с откатом назад внутри каждой буквы.
    fn word_o(letters: usize, h: f32) -> Vec<P> {
        let r = h * 0.35;
        let w = h * 0.6;
        (0..=letters * 40)
            .map(|k| {
                let t = k as f32 / 40.0;
                let a = t * std::f32::consts::TAU;
                [t * w + r * a.sin(), -r + r * a.cos()]
            })
            .collect()
    }

    /// Смешанное слово: «л», «м», «ш» — разные высоты и развороты.
    fn word_mixed(letters: usize, h: f32) -> Vec<P> {
        let w = h * 0.6;
        let mut keys = vec![[0.0, 0.0]];
        for i in 0..letters {
            let x = i as f32 * w;
            match i % 3 {
                0 => keys.extend([[x + 0.3 * w, -h], [x + 0.6 * w, 0.0], [x + w, -0.2 * h]]),
                1 => keys.extend([[x + 0.1 * w, -h], [x + 0.4 * w, -0.4 * h], [x + 0.7 * w, -h], [x + 0.8 * w, 0.0], [x + w, -0.2 * h]]),
                _ => keys.extend([[x + 0.15 * w, -h], [x + 0.25 * w, 0.0], [x + 0.5 * w, -h], [x + 0.6 * w, 0.0], [x + 0.85 * w, -h], [x + w, 0.0]]),
            }
        }
        polyline(&keys)
    }

    #[test]
    fn handwriting_is_never_a_scribble() {
        for h in [20.0f32, 40.0, 70.0] {
            for letters in [1usize, 2, 3, 4, 6, 8] {
                for slant in [0.0f32, 0.3] {
                    for (name, word) in [("и", word_i(letters, h)), ("о", word_o(letters, h)), ("лмш", word_mixed(letters, h))] {
                        let pts = slanted(word, slant);
                        assert!(!is_scribble(&pts, 6.0), "слово «{name}» × {letters}, высота {h}, наклон {slant} принято за зачёркивание");
                    }
                }
            }
        }
    }

    #[test]
    fn real_scribbles_are_recognized() {
        for (w, h) in [(60.0f32, 20.0f32), (120.0, 30.0), (240.0, 60.0)] {
            for passes in [4usize, 6, 8] {
                assert!(is_scribble(&zigzag(0.0, w, 0.0, h, passes), 6.0), "зигзаг {w}×{h}, {passes} разворотов");
            }
        }
        let vertical: Vec<P> = zigzag(0.0, 100.0, 0.0, 30.0, 6).into_iter().map(|[x, y]| [y, x]).collect();
        assert!(is_scribble(&vertical, 6.0), "вертикальное");
        let shaky: Vec<P> =
            zigzag(0.0, 120.0, 0.0, 30.0, 6).into_iter().enumerate().map(|(i, [x, y])| [x, y + ((i * 7) % 5) as f32 - 2.0]).collect();
        assert!(is_scribble(&shaky, 6.0), "с дрожанием руки");
    }

    #[test]
    fn too_few_passes_or_a_single_letter_is_not_a_scribble() {
        // 4 прохода (3 разворота) — ещё не зачёркивание: так выглядят буквы «и», «м».
        assert!(!is_scribble(&zigzag(0.0, 120.0, 0.0, 30.0, 3), 6.0));
        let m = vec![[0.0, 40.0], [0.0, 0.0], [15.0, 25.0], [30.0, 0.0], [30.0, 40.0]];
        assert!(!is_scribble(&m, 6.0));
        assert!(!is_scribble(&word_i(1, 70.0), 6.0), "высокая узкая «и» из 4 штрихов");
    }

    #[test]
    fn diagonal_scribble_does_not_grab_neighbors() {
        // Два слова лесенкой: прямоугольник вокруг косого зачёркивания задел бы оба.
        let a = ink(vec![[0.0, 0.0], [20.0, 10.0], [40.0, 0.0], [60.0, 10.0]]);
        let b = ink(vec![[90.0, 70.0], [110.0, 80.0], [130.0, 70.0], [150.0, 80.0]]);
        let mut s = Vec::new();
        for i in 0..=6 {
            let t = i as f32;
            let (x0, x1) = (-5.0 + t * 4.0, 65.0 + t * 4.0);
            let y = -5.0 + t * 3.0;
            let (from, to) = if i % 2 == 0 { (x0, x1) } else { (x1, x0) };
            for j in 0..=10 {
                s.push([from + (to - from) * j as f32 / 10.0, y + j as f32 * 0.2]);
            }
        }
        assert!(is_scribble(&s, 6.0));
        assert_eq!(scribble_targets(&s, 3.0, &[a, b]), vec![0]);
    }

    #[test]
    fn partly_touched_word_is_erased() {
        // Слово длиной 200, зачёркнута только первая треть — всё равно стирается целиком.
        let word = ink((0..=40).map(|i| [i as f32 * 5.0, 10.0 + (i % 2) as f32 * 6.0]).collect());
        assert_eq!(scribble_targets(&zigzag(0.0, 60.0, 0.0, 25.0, 6), 3.0, &[word]), vec![0]);
    }
}
