use super::{Pos, Tile, WorldConfig, random, select, tile};

pub(super) fn generate_chunk(seed: u64, config: &WorldConfig, key: Pos) -> Vec<Tile> {
    let n = config.chunk_size;
    let mut tiles = Vec::with_capacity((n * n) as usize);
    // The first or last chunk can exceed i32 when n is not a power of two.
    let world_coord =
        |key: i32, index: i32| (i64::from(key) * i64::from(n) + i64::from(index)) as i32;
    for y in 0..n {
        for x in 0..n {
            let p = Pos::new(world_coord(key.x, x), world_coord(key.y, y));
            tiles.push(generate_tile(seed, config, p));
        }
    }
    tiles
}

pub(super) fn generate_tile(seed: u64, config: &WorldConfig, p: Pos) -> Tile {
    // Guarantee an exit and the initial crafting progression for every seed.
    let starter = match (p.x, p.y) {
        (3, -1 | 1) | (1, 4) => "tree",
        (-3, -1) => "bush",
        (-3, 1) | (-4, 0) | (-4, 2) => "boulder",
        (0, -4) => "iron_ore",
        (1, -4) => "coal_ore",
        (2, 2) => "grass_tuft",
        (12, 0) => "entrance",
        _ => "",
    };
    if !starter.is_empty() {
        return tile("grass", Some(starter));
    }

    // Sample noise in world coordinates, never chunk-local coordinates. A low
    // elevation threshold creates lakes; an isoline in another field forms rivers.
    let climate = |salt| {
        0.75 * noise(seed, p, config.biome_scale, salt)
            + 0.25 * noise(seed, p, config.biome_scale / 4, salt + 1)
    };
    let height = climate(1);
    let moisture = climate(3);
    let river = 0.85 * noise(seed, p, config.river_scale, 5)
        + 0.15 * noise(seed, p, config.river_scale / 4, 6);
    let start_distance = Pos::new(p.x.clamp(0, 12), 0).dist(p);
    if start_distance <= 2.5 {
        return tile("grass", None);
    }
    if start_distance > 5.0 + noise(seed, p, 4, 7) as f32 * 3.0
        && (height < config.lake_threshold || (river - 0.5).abs() < config.river_width)
    {
        return tile("water", None);
    }

    // Classify by distance to biome climate centers.
    // Small local variations break up transition boundaries.
    let jitter = (random(seed, p, 8) - 0.5) * 0.048;
    let score = |biome: &super::Biome| {
        let error =
            (height + jitter - biome.height).powi(2) + (moisture - jitter - biome.moisture).powi(2);
        if biome.ground == "grass" {
            // Gradually transition from the starting meadow to the seed's climate.
            error * f64::from(((start_distance - 3.0) / 8.0).clamp(0.0, 1.0))
        } else {
            error
        }
    };
    let biome = config
        .biomes
        .iter()
        .min_by(|a, b| score(a).total_cmp(&score(b)))
        .expect("At least one biome is required");
    let object = if start_distance > 10.0 && random(seed, p, 9) < config.entrance_probability {
        Some("entrance")
    } else {
        select(&biome.objects, random(seed, p, 10))
    };
    tile(&biome.ground, object)
}

// Interpolated value noise with zero derivative at grid nodes.
fn noise(seed: u64, p: Pos, period: i32, salt: u64) -> f64 {
    fn smooth(t: f64) -> f64 {
        t * t * (3.0 - 2.0 * t)
    }
    let origin = super::chunk(p, period);
    let x = smooth(f64::from(p.x.rem_euclid(period)) / f64::from(period));
    let y = smooth(f64::from(p.y.rem_euclid(period)) / f64::from(period));
    let row = |dy| {
        (1.0 - x) * random(seed, origin.offset(0, dy), salt)
            + x * random(seed, origin.offset(1, dy), salt)
    };
    (1.0 - y) * row(0) + y * row(1)
}
