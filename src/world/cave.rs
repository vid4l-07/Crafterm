use super::{Pos, Tile, WorldConfig, hash, random, select, tile};

pub(super) struct Cave {
    size: i32,
    tiles: Vec<Tile>,
    pub spawn: Pos,
}

impl Cave {
    pub fn generate(world_seed: u64, entrance: Pos, config: &WorldConfig) -> Self {
        let seed = hash(world_seed, entrance, 11);
        let size = config.cave_size;
        let n = size as usize;
        let position = |i: usize| Pos::new((i % n) as i32, (i / n) as i32);
        let mut open = vec![false; n * n];
        for i in interior(n) {
            open[i] = random(seed, position(i), 12) >= config.cave_wall_probability;
        }
        for _ in 0..config.cave_iterations {
            smooth(&mut open, n);
        }

        // Una pequeña sala central garantiza espacio de llegada incluso
        // cuando se configura una densidad extrema de paredes.
        let spawn = Pos::new(size / 2, size / 2);
        let center = n / 2 * n + n / 2;
        for i in interior(n) {
            if spawn.dist(position(i)) <= 4.0 {
                open[i] = true;
            }
        }
        connect_to_spawn(&mut open, n, center);

        let mut tiles = vec![tile("cave", Some("bedrock")); n * n];
        let mut has_crystal = false;
        let mut far_wall = None;
        for i in interior(n) {
            let object = if open[i] {
                (i == center).then_some("exit")
            } else if adjacent(i, n).iter().any(|&neighbor| open[neighbor]) {
                // Solo en paredes alcanzables desde una casilla de suelo.
                let distance = spawn.dist(position(i));
                if far_wall.is_none_or(|(best, _)| distance > best) {
                    far_wall = Some((distance, i));
                }
                let ore = select(&config.cave_ores, random(seed, position(i), 13));
                has_crystal |= ore == Some("crystal_ore");
                ore.or(Some("cave_wall"))
            } else {
                Some("cave_wall")
            };
            tiles[i] = tile("cave", object);
        }
        if !has_crystal
            && config
                .cave_ores
                .get("crystal_ore")
                .is_some_and(|p| *p > 0.0)
        {
            let index = far_wall.map_or(center + 5, |(_, i)| i);
            tiles[index].object = Some("crystal_ore".into());
        }
        Self { size, tiles, spawn }
    }

    pub fn get(&self, p: Pos) -> Option<&Tile> {
        let bounds = 0..self.size;
        if bounds.contains(&p.x) && bounds.contains(&p.y) {
            self.tiles.get((p.y * self.size + p.x) as usize)
        } else {
            None
        }
    }
}

fn interior(n: usize) -> impl Iterator<Item = usize> {
    (1..n - 1).flat_map(move |y| (1..n - 1).map(move |x| y * n + x))
}

// Mayoría en la ventana 3×3 contando la propia casilla. Se lee siempre la
// generación anterior para no sesgar el resultado en el sentido del barrido.
fn smooth(open: &mut Vec<bool>, n: usize) {
    let mut next = vec![false; n * n];
    for i in interior(n) {
        let mut count = 0;
        for row in [i - n, i, i + n] {
            count += open[row - 1..=row + 1].iter().filter(|&&b| b).count();
        }
        next[i] = count >= 5;
    }
    *open = next;
}

fn adjacent(i: usize, n: usize) -> [usize; 4] {
    [i - n, i + n, i - 1, i + 1]
}

// Las diagonales libres no son garantía de paso. Etiquetar las componentes
// por cuatro vecinos y unir las de tamaño útil a la sala central.
fn connect_to_spawn(open: &mut [bool], n: usize, center: usize) {
    let mut unexplored = open.to_vec();
    let mut anchors = Vec::new();
    for start in interior(n) {
        if !unexplored[start] {
            continue;
        }
        let mut region = vec![start];
        unexplored[start] = false;
        let mut cursor = 0;
        while cursor < region.len() {
            for j in adjacent(region[cursor], n) {
                if unexplored[j] {
                    unexplored[j] = false;
                    region.push(j);
                }
            }
            cursor += 1;
        }
        if region.contains(&center) {
            continue;
        }
        if region.len() < 24 {
            for i in region {
                open[i] = false;
            }
            continue;
        }
        let distance = |i: &usize| (i / n).abs_diff(center / n) + (i % n).abs_diff(center % n);
        anchors.push(*region.iter().min_by_key(|i| distance(i)).unwrap());
    }

    // Abrir los pasillos al final evita que al eliminar una región pequeña
    // se vuelva a cerrar un tramo de un pasillo que la atraviesa.
    for mut i in anchors {
        while i != center {
            let dx = (i % n).abs_diff(center % n);
            let dy = (i / n).abs_diff(center / n);
            if dx > dy {
                if i % n < center % n { i += 1 } else { i -= 1 }
            } else if i < center {
                i += n;
            } else {
                i -= n;
            }
            open[i] = true;
        }
    }
}
