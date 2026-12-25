use crate::battery::WholePercent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconShape {
    Wide,
    Square,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthIcon {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

type Glyph = [&'static str; 5];

const HEART: Glyph = [".#.#.", "#####", "#####", ".###.", "..#.."];
const DIGITS: [Glyph; 10] = [
    ["###", "#.#", "#.#", "#.#", "###"],
    ["#", "#", "#", "#", "#"],
    ["###", "..#", "###", "#..", "###"],
    ["###", "..#", "###", "..#", "###"],
    ["#.#", "#.#", "###", "..#", "..#"],
    ["###", "#..", "###", "..#", "###"],
    ["###", "#..", "###", "#.#", "###"],
    ["###", "..#", "..#", "..#", "..#"],
    ["###", "#.#", "###", "#.#", "###"],
    ["###", "#.#", "###", "..#", "###"],
];

const HEALTHY: [u8; 4] = [0x3d, 0xdc, 0x84, 255];
const WORN: [u8; 4] = [0xf5, 0xb8, 0x3d, 255];
const FAILING: [u8; 4] = [0xff, 0x5c, 0x5c, 255];

pub fn health_icon(health: WholePercent, shape: IconShape) -> HealthIcon {
    let (size, scale) = match shape {
        IconShape::Wide => (16, 2),
        IconShape::Square => (64, 8),
    };
    let digits = health.get().to_string();
    let glyphs: Vec<Glyph> = std::iter::once(HEART)
        .chain(digits.bytes().map(|digit| DIGITS[usize::from(digit - b'0')]))
        .collect();
    let columns: usize = glyphs.iter().map(|glyph| glyph[0].len()).sum::<usize>() + glyphs.len() - 1;
    let drawn_width = columns * scale;
    let (width, height) = match shape {
        IconShape::Wide => (drawn_width.max(narrowest_width_gnome_keeps_wide(size)), size),
        IconShape::Square => (drawn_width.max(size), drawn_width.max(size)),
    };
    let color = match health.get() {
        80.. => HEALTHY,
        60.. => WORN,
        _ => FAILING,
    };

    let top = (height - HEART.len() * scale) / 2;
    let mut left = (width - drawn_width) / 2;
    let mut rgba = vec![0; width * height * 4];
    for glyph in glyphs {
        for y in 0..glyph.len() * scale {
            let row = glyph[y / scale].as_bytes();
            for x in (0..row.len() * scale).filter(|x| row[x / scale] == b'#') {
                let at = ((top + y) * width + left + x) * 4;
                rgba[at..at + 4].copy_from_slice(&color);
            }
        }
        left += (glyph[0].len() + 1) * scale;
    }
    HealthIcon { width, height, rgba }
}

const fn narrowest_width_gnome_keeps_wide(height: usize) -> usize {
    (height * 3).div_ceil(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Drawn {
        icon: HealthIcon,
        left: usize,
        top: usize,
        right: usize,
        bottom: usize,
        color: [u8; 4],
    }

    fn drawn(health: u8, shape: IconShape) -> Drawn {
        let icon = health_icon(WholePercent::try_from(health).unwrap(), shape);
        let lit: Vec<_> = icon
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, pixel)| pixel[3] != 0)
            .map(|(index, _)| (index % icon.width, index / icon.width))
            .collect();
        let (columns, rows) = (|| lit.iter().map(|at| at.0), || lit.iter().map(|at| at.1));
        let first = (lit[0].1 * icon.width + lit[0].0) * 4;
        Drawn {
            left: columns().min().unwrap(),
            right: columns().max().unwrap(),
            top: rows().min().unwrap(),
            bottom: rows().max().unwrap(),
            color: icon.rgba[first..first + 4].try_into().unwrap(),
            icon,
        }
    }

    fn assert_centered(drawn: &Drawn) {
        assert!(drawn.left.abs_diff(drawn.icon.width - 1 - drawn.right) <= 1);
        assert!(drawn.top.abs_diff(drawn.icon.height - 1 - drawn.bottom) <= 1);
    }

    #[test]
    fn colors_the_health_by_wear() {
        let colors = [100, 80, 79, 60, 59, 0].map(|health| drawn(health, IconShape::Wide).color);
        assert_eq!(colors, [HEALTHY, HEALTHY, WORN, WORN, FAILING, FAILING]);
    }

    #[test]
    fn keeps_every_wide_icon_one_height_and_wide_enough_for_gnome() {
        for health in 0..=100 {
            let drawn = drawn(health, IconShape::Wide);
            assert_eq!(drawn.icon.height, 16);
            assert!(drawn.icon.width * 2 >= drawn.icon.height * 3);
            assert_centered(&drawn);
        }
    }

    #[test]
    fn centers_every_width_of_reading_inside_a_square() {
        for health in [1, 42, 100] {
            let drawn = drawn(health, IconShape::Square);
            assert_eq!(drawn.icon.width, drawn.icon.height);
            assert_centered(&drawn);
        }
    }
}
