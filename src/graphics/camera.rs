use crate::shared::Pos;

/// El centro lógico se conserva al redimensionar la ventana. El margen se
/// recorta para que siempre quepa el sprite entero, incluso con zoom grande.
#[derive(Default)]
pub struct Camera {
    center: Option<Pos>,
    origin: (i32, i32),
    size: i32,
}

impl Camera {
    /// Ancho y alto en píxeles, tamaño en píxeles por casilla, margen en casillas.
    pub fn follow(&mut self, pos: Pos, width: i32, height: i32, size: i32, margin: i32) {
        let size = size.max(1);
        let x = (width - size).div_euclid(2);
        // Alinear la primera fila con una celda completa evita clics ambiguos.
        let y = (height - size).div_euclid(4) * 2;
        let mx = margin.max(0).min(x.max(0) / size);
        let my = margin.max(0).min(y.max(0) / size);
        let center = self.center.get_or_insert(pos);
        center.x = center
            .x
            .clamp(pos.x.saturating_sub(mx), pos.x.saturating_add(mx));
        center.y = center
            .y
            .clamp(pos.y.saturating_sub(my), pos.y.saturating_add(my));
        self.origin = (x, y);
        self.size = size;
    }

    /// Esquina superior izquierda del sprite en píxeles.
    pub fn screen(&self, p: Pos) -> (i32, i32) {
        let center = self.center.unwrap_or_default();
        let axis = |v: i32, c: i32, origin: i32| {
            v.saturating_sub(c)
                .saturating_mul(self.size)
                .saturating_add(origin)
        };
        (
            axis(p.x, center.x, self.origin.0),
            axis(p.y, center.y, self.origin.1),
        )
    }

    /// Para el ratón, convertir antes la fila de terminal en píxeles (fila × 2).
    pub fn world(&self, x: i32, y: i32) -> Pos {
        let center = self.center.unwrap_or_default();
        let axis = |v: i32, c: i32, origin: i32| {
            c.saturating_add(v.saturating_sub(origin).div_euclid(self.size.max(1)))
        };
        Pos::new(
            axis(x, center.x, self.origin.0),
            axis(y, center.y, self.origin.1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_only_outside_the_dead_zone() {
        let mut camera = Camera::default();
        let start = Pos::new(-8, -20);
        camera.follow(start, 80, 60, 8, 2);
        let before = camera.screen(start);
        camera.follow(start.offset(2, -2), 80, 60, 8, 2);
        assert_eq!(camera.screen(start), before);
        camera.follow(start.offset(3, -2), 80, 60, 8, 2);
        assert_eq!(camera.screen(start), (before.0 - 8, before.1));
    }

    #[test]
    fn mouse_and_sprite_agree_across_zoom_and_resize() {
        let mut camera = Camera::default();
        for (size, width, height) in [(8, 117, 78), (6, 70, 42), (2, 47, 38), (12, 30, 18)] {
            camera.follow(Pos::new(-5, 7), width, height, size, 4);
            for row in 0..height / 2 {
                for col in 0..width {
                    let tile = camera.world(col, row * 2);
                    let (x, y) = camera.screen(tile);
                    assert!((x..x + size).contains(&col));
                    assert!((y..y + size).contains(&(row * 2)));
                    assert_eq!(tile, camera.world(col, row * 2 + 1));
                }
            }
        }
    }
}
