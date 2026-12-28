use crate::shared::Rgb;

/// Una etiqueta ocupa una columna y dos píxeles de alto.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Label {
    pub glyph: char,
    pub fg: Rgb,
    pub bg: Rgb,
}

/// Superficie RGB con una capa de texto para la interfaz. No emite secuencias ANSI.
pub struct Frame {
    pub(super) width: usize,
    pub(super) rows: usize,
    pub(super) pixels: Vec<Rgb>,
    pub(super) labels: Vec<Option<Label>>,
}

impl Frame {
    /// Recibe las dimensiones en celdas de la terminal.
    pub fn new(width: usize, rows: usize) -> Self {
        Self {
            width,
            rows,
            pixels: vec![[0; 3]; width * rows * 2],
            labels: vec![None; width * rows],
        }
    }

    pub fn clear(&mut self, color: Rgb) {
        self.pixels.fill(color);
        self.labels.fill(None);
    }

    pub fn pixel(&mut self, x: i32, y: i32, color: Rgb) {
        if (x as usize) < self.width && (y as usize) < self.rows * 2 {
            self.pixels[y as usize * self.width + x as usize] = color;
            self.labels[y as usize / 2 * self.width + x as usize] = None;
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb) {
        let left = x.max(0) as usize;
        let right = (x.saturating_add(w).max(0) as usize).min(self.width);
        if left >= right {
            return;
        }
        let bottom = (y.saturating_add(h).max(0) as usize).min(self.rows * 2);
        for row in y.max(0) as usize..bottom {
            let at = row * self.width;
            self.pixels[at + left..at + right].fill(color);
            let at = row / 2 * self.width;
            self.labels[at + left..at + right].fill(None);
        }
    }

    /// Interpola entre centros de casilla. Las muestras forman un cuadro
    /// de 3 × 3, con la luz de esta casilla en [1][1].
    pub fn shade(&mut self, x: i32, y: i32, size: i32, samples: [[Rgb; 3]; 3]) {
        let center = samples[1][1];
        if center == [255; 3] && samples.iter().flatten().all(|c| *c == center) {
            return;
        }
        let axis = |i: i32| {
            let d = 2 * i + 1 - size;
            (
                (1 + d.signum()) as usize,
                d.unsigned_abs() as f32 / (2 * size) as f32,
            )
        };
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        for dy in 0..size {
            let py = (y + dy) as usize;
            if py >= self.rows * 2 {
                continue;
            }
            let (j, v) = axis(dy);
            for dx in 0..size {
                let px = (x + dx) as usize;
                if px >= self.width {
                    continue;
                }
                let (i, u) = axis(dx);
                let pixel = &mut self.pixels[py * self.width + px];
                for (k, c) in pixel.iter_mut().enumerate() {
                    let row = |r: usize| mix(samples[r][1][k] as f32, samples[r][i][k] as f32, u);
                    *c = (*c as f32 * mix(row(1), row(j), v) / 255.).round() as u8;
                }
            }
        }
    }

    /// Coordenadas en celdas. Usar caracteres de una columna. Se filtran
    /// controles incluso para cadenas procedentes de un servidor remoto.
    pub fn text(&mut self, x: i32, row: i32, s: &str, fg: Rgb, bg: Rgb) {
        if row as usize >= self.rows || x >= self.width as i32 {
            return;
        }
        let start = row as usize * self.width;
        let target = &mut self.labels[start + x.max(0) as usize..start + self.width];
        for (slot, glyph) in target
            .iter_mut()
            .zip(s.chars().skip(x.saturating_neg().max(0) as usize))
        {
            let glyph = if glyph.is_control() { ' ' } else { glyph };
            *slot = Some(Label { glyph, fg, bg });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_on_clipped_sprite() {
        let mut frame = Frame::new(4, 1);
        frame.clear([255; 3]);
        frame.shade(0, -1, 4, [[[0; 3], [128; 3], [255; 3]]; 3]);
        assert!(frame.pixels[..4].windows(2).all(|p| p[0][0] < p[1][0]));
        assert_eq!(frame.pixels[..4], frame.pixels[4..]);
    }

    #[test]
    fn clips_both_layers_and_filters_controls() {
        let mut frame = Frame::new(4, 2);
        frame.rect(-2, -2, 4, 3, [4, 5, 6]);
        assert_eq!(frame.pixels[..2], [[4, 5, 6]; 2]);
        assert_eq!(frame.pixels[2..], [[0; 3]; 14]);
        frame.text(-1, 1, "ñé\x1b[A más", [3; 3], [2; 3]);
        assert_eq!(frame.labels[4].unwrap().glyph, 'é');
        assert_eq!(frame.labels[5].unwrap().glyph, ' ');
        frame.pixel(1, 3, [0; 3]);
        assert!(frame.labels[5].is_none());
        frame.clear([1; 3]);
        assert!(frame.labels.iter().all(Option::is_none));
    }
}
