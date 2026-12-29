use crate::shared::{Pos, Rgb};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub pos: Pos,
    pub radius: f32,
    pub intensity: f32,
    pub color: Rgb,
    pub grants_vision: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LitCell {
    pub color: Rgb,
    /// Una fuente con visión alcanza la casilla sin obstáculos.
    pub in_sight: bool,
}

/// Recorrido de la rejilla desde el centro de una casilla al de otra.
/// La primera pared se ve, lo que hay detrás queda oculto.
pub fn visible(from: Pos, to: Pos, mut opaque: impl FnMut(Pos) -> bool) -> bool {
    let dx = u64::from(from.x.abs_diff(to.x));
    let dy = u64::from(from.y.abs_diff(to.y));
    let sx = to.x.cmp(&from.x) as i32;
    let sy = to.y.cmp(&from.y) as i32;
    let mut p = from;
    // Distancia al próximo cruce de cada eje, multiplicada por 2*dx*dy
    // para no dividir ni acumular errores de redondeo en las esquinas.
    let mut tx = dy;
    let mut ty = dx;
    while p != to {
        match tx.cmp(&ty) {
            std::cmp::Ordering::Less => {
                p = p.offset(sx, 0);
                tx += 2 * dy;
            }
            std::cmp::Ordering::Greater => {
                p = p.offset(0, sy);
                ty += 2 * dx;
            }
            std::cmp::Ordering::Equal => {
                if opaque(p.offset(sx, 0)) && opaque(p.offset(0, sy)) {
                    return false;
                }
                p = p.offset(sx, sy);
                tx += 2 * dy;
                ty += 2 * dx;
            }
        }
        if p != to && opaque(p) {
            return false;
        }
    }
    true
}

/// Intensidad RGB en el cuadrado de interés. También admite luces cuyo
/// origen quede fuera de la vista. Solo se trazan rayos dentro de su radio.
pub fn lighting(
    center: Pos,
    radius: i32,
    ambient: Rgb,
    lights: &[Light],
    mut opaque: impl FnMut(Pos) -> bool,
) -> HashMap<Pos, LitCell> {
    let mut field = HashMap::with_capacity((2 * radius + 1).pow(2) as usize);
    let min = center.offset(-radius, -radius);
    let max = center.offset(radius, radius);
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            field.insert(
                Pos::new(x, y),
                LitCell {
                    color: ambient,
                    in_sight: false,
                },
            );
        }
    }
    for source in lights {
        // A pleno sol seguimos trazando los rayos que aportan visión.
        if ambient == [255; 3] && !source.grants_vision {
            continue;
        }
        if source.radius <= 0.0 || source.intensity <= 0.0 {
            continue;
        }
        let reach = source.radius.ceil() as i32;
        let lo = source.pos.offset(-reach, -reach);
        let hi = source.pos.offset(reach, reach);
        for y in lo.y.max(min.y)..=hi.y.min(max.y) {
            for x in lo.x.max(min.x)..=hi.x.min(max.x) {
                let p = Pos::new(x, y);
                let t = source.pos.dist(p) / source.radius;
                if t >= 1.0 || !visible(source.pos, p, &mut opaque) {
                    continue;
                }
                let intensity = (1.0 - t * t * (3.0 - 2.0 * t)) * source.intensity;
                if let Some(cell) = field.get_mut(&p) {
                    for (channel, power) in cell.color.iter_mut().zip(source.color) {
                        let amount = (f32::from(power) * intensity).round() as u8;
                        *channel = channel.saturating_add(amount);
                        cell.in_sight |= source.grants_vision && amount > 0;
                    }
                }
            }
        }
    }
    field
}

/// Fracción de día, con medianoche en 0 y mediodía en 0.5.
pub fn daylight(phase: f32) -> Rgb {
    const SKY: [(f32, Rgb); 8] = [
        (0.0, [22, 30, 48]),
        (0.19, [22, 30, 48]),
        (0.25, [228, 155, 108]),
        (0.32, [255; 3]),
        (0.68, [255; 3]),
        (0.75, [255, 139, 86]),
        (0.81, [22, 30, 48]),
        (1.0, [22, 30, 48]),
    ];
    let phase = phase.rem_euclid(1.0);
    for [(start, a), (end, b)] in SKY.array_windows() {
        if phase <= *end {
            let t = (phase - start) / (end - start);
            return std::array::from_fn(|i| {
                (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8
            });
        }
    }
    SKY[0].1
}
