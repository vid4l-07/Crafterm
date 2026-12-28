use std::{collections::HashMap, io};

use super::Frame;
use crate::shared::Rgb;

const SIDE: usize = 8;
type Palette = HashMap<u8, Rgb>;

#[derive(Clone)]
struct Pattern {
    colors: Palette,
    keys: [u8; SIDE * SIDE],
}

#[derive(Default, Clone, Copy)]
struct Texel {
    rgb: Rgb,
    alpha: u8,
}

struct Sprite {
    original: [Texel; 64],
    half: [Texel; 16],
    quarter: [Texel; 4],
}

/// Para 2×2 y 4×4 promediamos bloques de píxeles al cargar el atlas. Un
/// muestreo puntual perdería detalles finos como las flechas y las antorchas.
fn reduce<const N: usize>(source: &[Texel; 64], side: usize) -> [Texel; N] {
    let factor = SIDE / side;
    std::array::from_fn(|index| {
        let start = (index / side * SIDE + index % side) * factor;
        let mut sum = [0; 3];
        let mut count = 0;
        for dy in 0..factor {
            for dx in 0..factor {
                let t = source[start + dy * SIDE + dx];
                if t.alpha != 0 {
                    for (total, color) in sum.iter_mut().zip(t.rgb) {
                        *total += color as usize;
                    }
                    count += 1;
                }
            }
        }
        if count == 0 {
            return Texel::default();
        }
        Texel {
            rgb: sum.map(|v| (v / count) as u8),
            alpha: (255 * count / (factor * factor)) as u8,
        }
    })
}

pub struct Sprites(HashMap<String, Sprite>);

impl Sprites {
    pub fn load() -> io::Result<Self> {
        Self::parse(include_str!("../../assets/sprites.txt"))
            .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))
    }

    fn parse(source: &str) -> Result<Self, String> {
        let mut lines = source
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with(';'));
        let mut palette = Palette::new();
        let mut patterns: HashMap<&str, Pattern> = HashMap::new();
        let mut sprites = HashMap::new();
        while let Some(header) = lines.next() {
            let mut fields = header.split_whitespace().peekable();
            let id = fields.next().unwrap();
            let template = fields.peek().and_then(|v| v.strip_prefix('@'));
            let mut pattern = if let Some(name) = template {
                fields.next();
                patterns
                    .get(name)
                    .ok_or_else(|| format!("{id}: plantilla desconocida {name}"))?
                    .clone()
            } else {
                Pattern {
                    keys: [b'.'; 64],
                    colors: palette.clone(),
                }
            };
            for entry in fields {
                let invalid = || format!("{id}: color inválido {entry}");
                let (key, hex) = entry.split_once('=').ok_or_else(invalid)?;
                if key.len() != 1
                    || key == "."
                    || hex.len() != 6
                    || !hex.bytes().all(|c| c.is_ascii_hexdigit())
                {
                    return Err(invalid());
                }
                let [_, r, g, b] = u32::from_str_radix(hex, 16)
                    .map_err(|_| invalid())?
                    .to_be_bytes();
                pattern.colors.insert(key.as_bytes()[0], [r, g, b]);
            }
            if id == "palette" {
                palette = pattern.colors;
                continue;
            }
            if template.is_none() {
                for (row, target) in pattern.keys.chunks_exact_mut(SIDE).enumerate() {
                    let line = lines.next().unwrap_or_default();
                    if line.len() != SIDE || !line.is_ascii() {
                        return Err(format!(
                            "{id}: la fila {} debe tener {SIDE} símbolos ASCII",
                            row + 1
                        ));
                    }
                    target.copy_from_slice(line.as_bytes());
                }
            }
            let mut original = [Texel::default(); 64];
            for (pixel, key) in original.iter_mut().zip(pattern.keys) {
                if key != b'.' {
                    pixel.rgb = *pattern
                        .colors
                        .get(&key)
                        .ok_or_else(|| format!("{id}: color sin definir '{}'", key as char))?;
                    pixel.alpha = 255;
                }
            }
            if patterns.insert(id, pattern).is_some() {
                return Err(format!("Sprite duplicado: {id}"));
            }
            sprites.insert(
                id.to_owned(),
                Sprite {
                    half: reduce(&original, 4),
                    quarter: reduce(&original, 2),
                    original,
                },
            );
        }
        Ok(Self(sprites))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }

    pub fn draw(&self, frame: &mut Frame, id: &str, x: i32, y: i32, size: i32, light: Rgb) {
        let Some(sprite) = self.0.get(id) else {
            return;
        };
        let (source, side): (&[Texel], i32) = match size {
            2 => (&sprite.quarter, 2),
            4 => (&sprite.half, 4),
            _ => (&sprite.original, 8),
        };
        let sample = |d: i32| (2 * d + 1) * side / (size * 2);
        for dy in 0..size {
            let py = y + dy;
            if py as usize >= frame.rows * 2 {
                continue;
            }
            for dx in 0..size {
                let px = x + dx;
                if px as usize >= frame.width {
                    continue;
                }
                let texel = source[(sample(dy) * side + sample(dx)) as usize];
                if texel.alpha == 0 {
                    continue;
                }
                let bg = frame.pixels[py as usize * frame.width + px as usize];
                let alpha = texel.alpha as u16;
                let rgb = std::array::from_fn(|i| {
                    let color = (u16::from(texel.rgb[i]) * u16::from(light[i]) + 127) / 255;
                    ((color * alpha + u16::from(bg[i]) * (255 - alpha) + 127) / 255) as u8
                });
                frame.pixel(px, py, rgb);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_patterns() {
        for source in [
            "player\n...",
            "bad @absent",
            "palette T=abcdefg",
            "palette R=#rrggb",
        ] {
            assert!(Sprites::parse(source).is_err());
        }
    }

    #[test]
    fn assets_scale_recolor_and_clip() {
        let sprites = Sprites::load().unwrap();
        for material in ["wood", "stone", "iron", "crystal"] {
            for tool in ["axe", "pick", "sword", "hoe", "shovel"] {
                assert!(sprites.contains(&format!("{material}_{tool}")));
            }
        }
        for size in [2, 4, 6, 8, 10, 12] {
            let mut frame = Frame::new(size as usize, size as usize / 2);
            sprites.draw(&mut frame, "arrow", 0, 0, size, [255, 0, 0]);
            assert!(frame.pixels.iter().any(|rgb| rgb[0] > 0));
            assert!(frame.pixels.iter().all(|rgb| rgb[1..] == [0, 0]));
            sprites.draw(&mut frame, "grass", -1, 0, size, [255; 3]);
            assert!(frame.pixels[0][1] > 0);
        }
        let mut a = Frame::new(8, 4);
        let mut b = Frame::new(8, 4);
        sprites.draw(&mut a, "iron_sword", 0, 0, 8, [255; 3]);
        sprites.draw(&mut b, "crystal_sword", 0, 0, 8, [255; 3]);
        assert_ne!(a.pixels, b.pixels);
    }
}
