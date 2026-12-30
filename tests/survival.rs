//! Pruebas a través de la misma API de acciones que consume el servidor TCP.
use out_of_bounds::{
    content::{ARMOR, BAG},
    protocol::Action,
    server::{Game, Save},
    shared::{Location, Pos, Zone},
};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

const ANA: &str = "Ana";
const LEO: &str = "Leo";

fn game() -> Game {
    let mut save = Save::new(1);
    // Las pruebas de interacción necesitan un escenario sin encuentros aleatorios.
    save.rules.mob_limit = 0;
    let mut g = Game::new(save, false).unwrap();
    g.join(ANA).unwrap();
    g
}

fn reload(g: Game) -> Game {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("out-of-bounds-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("world.json");
    g.state.store(&path).unwrap();
    let save = Save::load(&path).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
    let mut g = Game::new(save, g.pvp).unwrap();
    g.join(ANA).unwrap();
    g
}

fn surface(x: i32, y: i32) -> Location {
    Location {
        zone: Zone::Surface,
        pos: Pos::new(x, y),
    }
}

fn ticks(g: &mut Game, n: u64) {
    for _ in 0..n {
        g.tick();
    }
}

fn seconds(g: &mut Game, n: u64) {
    ticks(g, n * g.state.rules.hz);
}

fn step(g: &mut Game, x: i32, y: i32) {
    let expected = g.state.players[ANA].loc.pos.offset(x, y);
    g.act(ANA, Action::Move(x, y)).unwrap();
    assert_eq!(g.state.players[ANA].loc.pos, expected);
    let delay = (g.state.rules.hz as f32 / g.state.rules.speed).ceil() as u64;
    ticks(g, delay);
}

fn give(g: &mut Game, player: &str, id: &str, count: u16) {
    let stack = g.data.stack(id, count);
    g.state
        .players
        .get_mut(player)
        .unwrap()
        .bag
        .add(&g.data, stack)
        .unwrap();
}

fn count(g: &Game, id: &str) -> u16 {
    g.state.players[ANA].bag.count(id)
}

fn select(g: &mut Game, id: &str) -> usize {
    let slot = g.state.players[ANA]
        .bag
        .slots
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| s.id == id))
        .unwrap();
    g.act(ANA, Action::Select(slot)).unwrap();
    slot
}

fn place(g: &mut Game, id: &str, p: Pos) {
    select(g, id);
    g.act(ANA, Action::Place(p)).unwrap();
}

fn craft(g: &mut Game, id: &str) -> Result<(), String> {
    let i = g.data.recipes.iter().position(|r| r.out.0 == id).unwrap();
    g.act(ANA, Action::Craft(i))
}

fn harvest(g: &mut Game, p: Pos) {
    g.act(ANA, Action::Hit(p)).unwrap();
    seconds(g, 4);
}

#[test]
fn from_empty_hands_to_stone_tools() {
    let mut g = game();
    let tree = surface(3, -1);
    assert!(g.act(ANA, Action::Hit(tree.pos)).is_err());
    step(&mut g, 1, 0);
    harvest(&mut g, tree.pos);
    assert_eq!(g.tile(tree).object, None);
    harvest(&mut g, Pos::new(3, 1));
    craft(&mut g, "wood_pick").unwrap();
    craft(&mut g, "bench").unwrap();

    step(&mut g, -1, 0);
    step(&mut g, -1, 0);
    let rock = Pos::new(-3, 1);
    g.act(ANA, Action::Select(8)).unwrap();
    assert!(g.act(ANA, Action::Hit(rock)).is_err());
    let pick = select(&mut g, "wood_pick");
    harvest(&mut g, rock);
    assert!(count(&g, "stone") > 0);
    let tool = g.state.players[ANA].bag.slots[pick].as_ref().unwrap();
    assert_eq!(tool.wear, g.data.items["wood_pick"].durability - 1);
    assert!(craft(&mut g, "stone_pick").is_err());
    place(&mut g, "bench", Pos::new(0, 0));
    craft(&mut g, "stone_pick").unwrap();
    assert_eq!(count(&g, "stone_pick"), 1);
    harvest(&mut g, Pos::new(0, 0));
    assert_eq!(count(&g, "bench"), 1);
    assert_eq!(g.tile(surface(0, 0)).object, None);
}

#[test]
fn doors_block_diagonals_and_cannot_close_on_players() {
    let mut g = game();
    give(&mut g, ANA, "door", 1);
    let door = Pos::new(1, 0);
    assert!(g.act(ANA, Action::Place(Pos::new(0, 0))).is_err());
    assert!(g.act(ANA, Action::Place(Pos::new(8, 0))).is_err());
    place(&mut g, "door", door);
    for delta in [(1, 0), (1, 1), (1, -1), (i32::MIN, 0)] {
        assert!(g.act(ANA, Action::Move(delta.0, delta.1)).is_err());
    }
    g.act(ANA, Action::Use(door)).unwrap();
    step(&mut g, 1, 0);
    assert!(g.act(ANA, Action::Use(door)).is_err());
    step(&mut g, -1, 0);
    g.act(ANA, Action::Use(door)).unwrap();
    assert_eq!(g.tile(surface(1, 0)).object.as_deref(), Some("door"));

    step(&mut g, -1, 1);
    // El retardo de un paso axial aún no basta tras una diagonal.
    g.act(ANA, Action::Move(0, -1)).unwrap();
    assert_eq!(g.state.players[ANA].loc, surface(-1, 1));
    seconds(&mut g, 1);
    step(&mut g, 0, -1);
}

#[test]
fn crops_grow_after_reload_and_feed_the_player() {
    let mut g = game();
    g.state.rules.crop_seconds = 3;
    g.state.rules.hunger_seconds = 1;
    give(&mut g, ANA, "seed", 1);
    give(&mut g, ANA, "wood_hoe", 1);
    give(&mut g, ANA, "fire", 1);
    let field = surface(1, 0);
    assert!(g.act(ANA, Action::Place(field.pos)).is_err());
    place(&mut g, "wood_hoe", field.pos);
    place(&mut g, "seed", field.pos);
    let mut g = reload(g);
    assert_eq!(g.tile(field).object.as_deref(), Some("crop"));
    seconds(&mut g, 3);
    assert_eq!(g.tile(field).object.as_deref(), Some("wheat"));
    g.act(ANA, Action::Use(field.pos)).unwrap();
    seconds(&mut g, 1);
    assert!(count(&g, "seed") > 0);
    assert_eq!(g.tile(field).floor.as_deref(), Some("farmland"));
    place(&mut g, "fire", Pos::new(-1, 0));
    craft(&mut g, "bread").unwrap();
    select(&mut g, "bread");
    assert!(g.state.players[ANA].food < 100);
    g.act(ANA, Action::Eat).unwrap();
    assert_eq!(g.state.players[ANA].food, 100);
    assert_eq!(count(&g, "bread"), 0);
}

#[test]
fn chest_and_furnace_survive_a_server_restart() {
    let mut g = game();
    for (id, n) in [("chest", 1), ("furnace", 1), ("raw_iron", 4), ("coal", 2)] {
        give(&mut g, ANA, id, n);
    }
    let chest = Pos::new(1, 0);
    let oven = Pos::new(-1, 0);
    place(&mut g, "chest", chest);
    place(&mut g, "furnace", oven);
    let raw = select(&mut g, "raw_iron");
    let store = || Action::Transfer {
        from: raw,
        to: BAG + ARMOR,
        count: 2,
    };
    assert!(g.act(ANA, store()).is_err());
    g.act(ANA, Action::Use(chest)).unwrap();
    g.act(ANA, store()).unwrap();
    assert_eq!(count(&g, "raw_iron"), 2);
    craft(&mut g, "iron").unwrap();
    assert_eq!(count(&g, "raw_iron"), 0);
    assert_eq!(count(&g, "coal"), 1);
    let mut g = reload(g);
    let retrieve = || Action::Transfer {
        from: BAG + ARMOR,
        to: raw,
        count: 0,
    };
    assert!(g.act(ANA, retrieve()).is_err());
    g.act(ANA, Action::Use(chest)).unwrap();
    g.act(ANA, retrieve()).unwrap();
    assert_eq!(count(&g, "raw_iron"), 2);
    assert!(craft(&mut g, "iron").is_err());
    assert_eq!(count(&g, "iron"), 0);
    seconds(&mut g, 6);
    g.act(ANA, Action::Use(oven)).unwrap();
    assert_eq!(count(&g, "iron"), 2);
    assert_eq!(count(&g, "raw_iron"), 2);
    assert_eq!(count(&g, "coal"), 1);
}

#[test]
fn pvp_checks_armor_cooldown_and_recovers_death_loot() {
    let mut g = game();
    g.join(LEO).unwrap();
    g.state.players.get_mut(LEO).unwrap().loc = surface(1, 0);
    give(&mut g, LEO, "crystal_sword", 1);
    give(&mut g, ANA, "bed", 1);
    give(&mut g, ANA, "iron_helmet", 1);
    give(&mut g, ANA, "wood", 8);
    let bed = surface(-1, 0);
    place(&mut g, "bed", bed.pos);
    g.act(ANA, Action::Use(bed.pos)).unwrap();
    let from = select(&mut g, "iron_helmet");
    g.act(
        ANA,
        Action::Transfer {
            from,
            to: BAG,
            count: 0,
        },
    )
    .unwrap();
    let death = g.state.players[ANA].loc;
    let _ = g.act(LEO, Action::Hit(death.pos));
    assert_eq!(g.state.players[ANA].hp, 100);
    seconds(&mut g, 1);

    g.pvp = true;
    g.act(LEO, Action::Hit(death.pos)).unwrap();
    let damaged = g.state.players[ANA].hp;
    assert!((1..g.data.items["crystal_sword"].damage).contains(&(100 - damaged)));
    assert!(g.act(LEO, Action::Hit(death.pos)).is_err());
    assert_eq!(g.state.players[ANA].hp, damaged);
    for _ in 0..10 {
        if g.state.players[ANA].hp == 0 {
            break;
        }
        seconds(&mut g, 1);
        g.act(LEO, Action::Hit(death.pos)).unwrap();
    }
    let player = &g.state.players[ANA];
    assert_eq!(player.hp, 0);
    assert_eq!(player.death, Some(death));
    assert!(player.bag.slots.iter().all(Option::is_none));
    assert_eq!(g.state.drops[&death].len(), 2);
    assert!(g.act(ANA, Action::Pickup).is_err());
    g.act(ANA, Action::Respawn).unwrap();
    assert_eq!(g.state.players[ANA].loc, bed);
    step(&mut g, 1, 0);
    assert_eq!(count(&g, "wood"), 8);
    assert_eq!(count(&g, "iron_helmet"), 1);
    assert!(!g.state.drops.contains_key(&death));
}

#[test]
fn projectile_hits_a_wall_built_after_firing() {
    let mut g = game();
    g.join(LEO).unwrap();
    g.pvp = true;
    let target = Pos::new(4, 0);
    g.state.players.get_mut(LEO).unwrap().loc = surface(4, 0);
    give(&mut g, LEO, "wall", 1);
    give(&mut g, ANA, "bow", 1);
    give(&mut g, ANA, "arrow", 2);
    assert!(g.act(ANA, Action::Hit(Pos::new(32, 0))).is_err());
    g.act(ANA, Action::Hit(target)).unwrap();
    g.tick();
    let barrier = Pos::new(2, 0);
    g.act(LEO, Action::Place(barrier)).unwrap();
    seconds(&mut g, 1);
    assert_eq!(g.state.players[LEO].hp, 100);
    assert_eq!(count(&g, "arrow"), 1);

    g.act(ANA, Action::Select(8)).unwrap();
    harvest(&mut g, barrier);
    select(&mut g, "bow");
    g.act(ANA, Action::Hit(target)).unwrap();
    assert_eq!(g.state.players[LEO].hp, 100);
    seconds(&mut g, 1);
    assert!(g.state.players[LEO].hp < 100);
    assert_eq!(count(&g, "arrow"), 0);
    assert!(g.act(ANA, Action::Hit(target)).is_err());
}

// Busca un cristal sin depender del relieve concreto de una versión del generador.
// La ruta solo incluye pasos cardinales por casillas abiertas.
fn crystal_route(g: &mut Game, start: Location) -> (Vec<(i32, i32)>, Location) {
    let mut pending = VecDeque::from([(start, Vec::new())]);
    let mut seen = HashSet::from([start]);
    while let Some((loc, path)) = pending.pop_front() {
        for (x, y) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let neighbor = loc.at(loc.pos.offset(x, y));
            if !seen.insert(neighbor) {
                continue;
            }
            match g.tile(neighbor).object.as_deref() {
                Some("crystal_ore") => return (path, neighbor),
                None | Some("torch") => {
                    let mut next = path.clone();
                    next.push((x, y));
                    pending.push_back((neighbor, next));
                }
                _ => {}
            }
        }
    }
    panic!("No hay un cristal alcanzable desde la entrada")
}

#[test]
fn cave_round_trip_keeps_construction_and_mined_crystals() {
    let mut g = game();
    give(&mut g, ANA, "torch", 1);
    give(&mut g, ANA, "floor", 1);
    give(&mut g, ANA, "iron_pick", 1);
    let entrance = surface(12, 0);
    for _ in 0..10 {
        step(&mut g, 1, 0)
    }
    g.act(ANA, Action::Use(entrance.pos)).unwrap();
    let exit = g.state.players[ANA].loc;
    assert_eq!(exit.zone, Zone::Cave(entrance.pos));
    let lamp = exit.at(exit.pos.offset(1, 0));
    place(&mut g, "floor", lamp.pos);
    place(&mut g, "torch", lamp.pos);
    let (path, ore) = crystal_route(&mut g, exit);
    for &(x, y) in &path {
        step(&mut g, x, y)
    }
    assert!(g.act(ANA, Action::Hit(ore.pos)).is_err());
    select(&mut g, "iron_pick");
    harvest(&mut g, ore.pos);
    assert!(count(&g, "crystal") > 0);
    for (x, y) in path.into_iter().rev() {
        step(&mut g, -x, -y)
    }
    g.act(ANA, Action::Use(exit.pos)).unwrap();
    assert_eq!(g.state.players[ANA].loc, entrance);

    let mut g = reload(g);
    g.act(ANA, Action::Use(entrance.pos)).unwrap();
    assert_eq!(g.state.players[ANA].loc, exit);
    assert_eq!(g.tile(lamp).floor.as_deref(), Some("floor"));
    assert_eq!(g.tile(lamp).object.as_deref(), Some("torch"));
    assert_eq!(g.tile(ore).object, None);
    assert!(count(&g, "crystal") > 0);
}

#[test]
fn shared_chest_rechecks_quantities_and_closes_on_destruction() {
    let mut g = game();
    g.join(LEO).unwrap();
    let chest = Pos::new(0, -1);
    give(&mut g, ANA, "chest", 1);
    give(&mut g, ANA, "wood", 4);
    place(&mut g, "chest", chest);
    for name in [ANA, LEO] {
        g.act(name, Action::Use(chest)).unwrap();
    }
    let from = select(&mut g, "wood");
    let storage = BAG + ARMOR;
    g.act(
        ANA,
        Action::Transfer {
            from,
            to: storage,
            count: 0,
        },
    )
    .unwrap();
    let take = |count| Action::Transfer {
        from: storage,
        to: 0,
        count,
    };
    g.act(LEO, take(2)).unwrap();
    assert!(g.act(ANA, take(4)).is_err());
    harvest(&mut g, chest);
    assert!(g.act(LEO, take(1)).is_err());
    assert_eq!(count(&g, "chest"), 1);
    assert_eq!(count(&g, "wood"), 2);
    assert_eq!(g.state.players[LEO].bag.count("wood"), 2);
}

#[test]
fn starvation_and_recovery_follow_the_server_clock() {
    let mut g = game();
    g.state.rules.hunger_seconds = 1;
    g.state.rules.heal_seconds = 1;
    g.state.players.get_mut(ANA).unwrap().food = 1;
    seconds(&mut g, 1);
    let hp = g.state.players[ANA].hp;
    assert_eq!(hp, 100 - g.state.rules.starve_damage);
    give(&mut g, ANA, "roast", 2);
    g.act(ANA, Action::Eat).unwrap();
    seconds(&mut g, 1);
    assert_eq!(g.state.players[ANA].hp, hp);
    g.act(ANA, Action::Eat).unwrap();
    seconds(&mut g, 1);
    assert!(g.state.players[ANA].hp > hp);
}
