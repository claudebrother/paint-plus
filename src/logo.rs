//! Логотип Paint+: жёлтый пиксельный карандаш на сетке 16×16, плоские цвета, прозрачный фон.
//! Используется программой (значок окна) и build.rs (значок .exe).

pub type Rgba = [u8; 4];

const GRID: i32 = 16;
const CLEAR: Rgba = [0, 0, 0, 0];

const BODY_LIGHT: Rgba = [255, 224, 128, 255];
const BODY_MID: Rgba = [252, 196, 64, 255];
const BODY_DARK: Rgba = [222, 156, 40, 255];
const METAL: Rgba = [196, 196, 202, 255];
const METAL_DARK: Rgba = [150, 150, 158, 255];
const PINK: Rgba = [246, 150, 180, 255];
const PINK_DARK: Rgba = [222, 112, 150, 255];
const WOOD: Rgba = [246, 212, 156, 255];
const LEAD: Rgba = [64, 58, 56, 255];

/// Цвет клетки (x, y) сетки 16×16.
/// Карандаш лежит по диагонали: грифель в левом нижнем углу, ластик — в правом верхнем;
/// `s` — отклонение от оси поперёк карандаша, `u` — положение вдоль него.
pub fn cell(x: i32, y: i32) -> Rgba {
    let s = x + y - 15;
    let u = x - y;
    let a = s.abs();
    if (-15..=-8).contains(&u) {
        // Заточка сужается к грифелю.
        let half = (u + 15).div_euclid(2).min(2);
        if a <= half {
            return if u <= -12 { LEAD } else { WOOD };
        }
        return CLEAR;
    }
    if a > 2 {
        return CLEAR;
    }
    match u {
        ..=7 => match s.signum() {
            -1 => BODY_LIGHT,
            0 => BODY_MID,
            _ => BODY_DARK,
        },
        8..=9 => if s > 0 { METAL_DARK } else { METAL },
        10..=13 => if s > 0 { PINK_DARK } else { PINK },
        _ => CLEAR,
    }
}

/// Значок size×size (RGBA): рисунок 16×16, увеличенный в целое число раз (пиксели ровные),
/// по центру, вокруг — прозрачно.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let n = size as i32;
    let scale = (n / GRID).max(1);
    let off = (n - GRID * scale) / 2;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..n {
        for px in 0..n {
            let (gx, gy) = ((px - off).div_euclid(scale), (py - off).div_euclid(scale));
            let c = if px >= off && py >= off && gx < GRID && gy < GRID { cell(gx, gy) } else { CLEAR };
            out.extend_from_slice(&c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PALETTE: [Rgba; 10] =
        [CLEAR, BODY_LIGHT, BODY_MID, BODY_DARK, METAL, METAL_DARK, PINK, PINK_DARK, WOOD, LEAD];

    #[test]
    fn icon_is_crisp_flat_and_transparent() {
        for size in [16u32, 20, 24, 32, 40, 48, 64, 256] {
            let img = icon_rgba(size);
            assert_eq!(img.len(), (size * size * 4) as usize);
            for c in img.chunks(4) {
                let c = [c[0], c[1], c[2], c[3]];
                assert!(PALETTE.contains(&c), "{size}px: лишний цвет {c:?} (полутона или тень)");
            }
            // Углы прозрачные: никакой плитки и тени.
            let at = |x: u32, y: u32| &img[((y * size + x) * 4) as usize..((y * size + x) * 4 + 4) as usize];
            assert_eq!(at(size - 1, size - 1), &CLEAR);
            assert_eq!(at(0, 0), &CLEAR);
        }
    }

    #[test]
    fn is_just_a_pencil() {
        assert_eq!(cell(7, 8), BODY_MID); // середина корпуса
        assert_eq!(cell(3, 3), CLEAR); // угол
        assert_eq!(cell(9, 6), BODY_MID);
        assert_eq!(cell(1, 14), LEAD);
        assert!([PINK, PINK_DARK].contains(&cell(13, 1)));
    }
}
