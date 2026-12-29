use super::*;
use std::collections::{HashSet, VecDeque};

#[test]
fn negative_coordinates_and_chunk_borders_use_world_space() {
    assert_eq!(chunk(Pos::new(-1, -16), 16), Pos::new(-1, -1));
    assert_eq!(chunk(Pos::new(-17, 16), 16), Pos::new(-2, 1));
    let config = WorldConfig::default();
    let mut regular = World::new(92, config.clone());
    let mut odd = World::new(
        92,
        WorldConfig {
            chunk_size: 13,
            ..config.clone()
        },
    );
    // Elegir otros límites de chunks no debe alterar ni un solo píxel del terreno.
    for y in -37..=34 {
        for x in -35..=45 {
            let p = Pos::new(x, y);
            let expected = surface::generate_tile(92, &config, p);
            assert_eq!(regular.tile(Zone::Surface, p), &expected);
            assert_eq!(odd.tile(Zone::Surface, p), &expected);
        }
    }
}

#[test]
fn same_chunks_after_eviction_and_different_generation_order() {
    let points = [Pos::new(64, 83), Pos::new(-182, 0), Pos::new(64, -35)];
    let mut world = World::new(5, WorldConfig::default());
    for p in points {
        world.tile(Zone::Surface, p);
    }
    let expected = world.chunks.clone();
    world.retain(&[(Zone::Surface, points[0]), (Zone::Surface, points[1])]);
    assert_eq!(world.chunks.len(), 2);
    world.retain(&[]);
    assert!(world.chunks.is_empty());
    for p in points.into_iter().rev() {
        world.tile(Zone::Surface, p);
    }
    assert_eq!(world.chunks, expected);
    let mut other = World::new(6, WorldConfig::default());
    other.tile(Zone::Surface, points[0]);
    let key = chunk(points[0], 16);
    assert_ne!(other.chunks[&key], world.chunks[&key]);
}

#[test]
fn all_biomes_and_resources_occur() {
    let mut ground = HashSet::new();
    let mut objects = HashSet::new();
    let config = WorldConfig::default();
    config.validate().unwrap();
    for y in (-450..450).step_by(4) {
        for x in (-450..450).step_by(4) {
            let tile = surface::generate_tile(55, &config, Pos::new(x, y));
            ground.insert(tile.ground);
            objects.extend(tile.object);
        }
    }
    for id in ["grass", "forest", "rock", "sand", "water"] {
        assert!(ground.contains(id), "terreno ausente: {id}");
    }
    for id in [
        "tree",
        "iron_ore",
        "coal_ore",
        "grass_tuft",
        "boulder",
        "cactus",
        "bush",
        "entrance",
    ] {
        assert!(objects.contains(id), "recurso ausente: {id}");
    }
    assert!(!objects.contains("crystal_ore"));
}

fn reachable(cave: &Cave, pos: Pos) -> HashSet<Pos> {
    let mut seen = HashSet::from([pos]);
    let mut queue = VecDeque::from([pos]);
    while let Some(p) = queue.pop_front() {
        for q in p.neighbors().take(4) {
            if cave.get(q).is_some_and(|t| t.object.is_none()) && seen.insert(q) {
                queue.push_back(q);
            }
        }
    }
    seen
}

#[test]
fn caves_have_one_connected_region_and_accessible_ores() {
    for seed in 0..28 {
        let config = WorldConfig {
            cave_size: 44 + (seed % 2) as i32,
            cave_wall_probability: match seed {
                0 => 0.0,
                1 => 1.0,
                _ => 0.46,
            },
            ..WorldConfig::default()
        };
        let cave = Cave::generate(seed, Pos::new(-100, 4), &config);
        assert_eq!(
            cave.get(cave.spawn).unwrap().object.as_deref(),
            Some("exit")
        );
        let seen = reachable(&cave, cave.spawn);
        assert!(cave.spawn.neighbors().all(|p| seen.contains(&p)));
        let mut crystals = 0;
        for y in 0..config.cave_size {
            for x in 0..config.cave_size {
                let p = Pos::new(x, y);
                match cave.get(p).unwrap().object.as_deref() {
                    None => assert!(seen.contains(&p), "aislada {seed} {p:?}"),
                    Some("exit") => assert_eq!(cave.spawn, p),
                    Some(id) if id.ends_with("_ore") => {
                        assert!(p.neighbors().take(4).any(|q| seen.contains(&q)));
                        crystals += usize::from(id == "crystal_ore");
                    }
                    _ => {}
                }
            }
        }
        assert!(crystals > 0);
    }
}

#[test]
fn cave_depends_on_entrance_and_seed() {
    let mut world = World::new(828, WorldConfig::default());
    let entrance = Pos::new(12, 0);
    let zone = Zone::Cave(entrance);
    let spawn = world.cave_spawn(entrance);
    let row = |w: &mut World, z| {
        (0..63)
            .map(|x| w.tile(z, Pos::new(x, 14)).clone())
            .collect::<Vec<_>>()
    };
    let original = row(&mut world, zone);
    assert_ne!(original, row(&mut world, Zone::Cave(Pos::new(-12, 0))));
    world.retain(&[(zone, spawn)]);
    assert_eq!(world.caves.len(), 1);
    world.retain(&[]);
    assert!(world.caves.is_empty());
    assert_eq!(original, row(&mut world, zone));
    assert_ne!(
        original,
        row(&mut World::new(829, WorldConfig::default()), zone)
    );
    assert_eq!(
        world.tile(zone, Pos::new(-1, 0)).object.as_deref(),
        Some("bedrock")
    );
}

#[test]
fn walls_occlude_targets_symmetrically_but_the_wall_is_visible() {
    let start = Pos::default();
    let wall = Pos::new(1, 0);
    assert!(visible(start, wall, |p| p == wall));
    assert!(!visible(start, Pos::new(3, 0), |p| p == wall));
    assert!(!visible(start, Pos::new(2, 2), |p| p == wall || p == Pos::new(0, 1)));
    for y in -8..=8 {
        for x in -8..=8 {
            let end = Pos::new(x, y);
            let blocked = |p| p == wall || p == Pos::new(-1, -3);
            assert_eq!(visible(start, end, blocked), visible(end, start, blocked));
        }
    }
}

#[test]
fn lights_fade_mix_and_cast_shadows_independently_of_the_viewer() {
    let source = Light {
        pos: Pos::new(0, 0),
        radius: 5.0,
        intensity: 1.0,
        color: [255, 0, 0],
        grants_vision: false,
    };
    let blue = Light {
        color: [0, 0, 128],
        ..source
    };
    let ambient = [16; 3];
    let field = lighting(Pos::new(2, 0), 5, ambient, &[source, blue], |p| {
        p == Pos::new(-1, 0)
    });
    let sample = |x| field[&Pos::new(x, 0)].color;
    assert_eq!(sample(0), [255, 16, 144]);
    assert_eq!(sample(-2), ambient);
    assert_eq!(sample(-1), sample(1));
    for x in 0..5 {
        assert!(sample(x)[0] > sample(x + 1)[0]);
    }
    assert_eq!(sample(5), ambient);
    let outside = lighting(Pos::new(3, 0), 1, ambient, &[source], |_| false);
    assert_eq!(outside[&Pos::new(3, 0)].color[0], sample(3)[0]);
    assert_eq!(daylight(0.0), daylight(1.0));
    assert!(daylight(0.25)[0] > daylight(0.0)[0]);
    assert_eq!(daylight(0.5), [255; 3]);
}
