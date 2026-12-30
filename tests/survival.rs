//! Tests using the same action API as the TCP server.
use out_of_bounds::{
    content::{ARMOR, BAG},
    protocol::Action,
    server::{Game, Save},
    shared::{Location, Pos, Zone},
};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

const ALICE: &str = "Alice";
const LEO: &str = "Leo";

fn game() -> Game {
    let mut save = Save::new(1);
    // Interaction tests need a scenario without random encounters.
    save.rules.mob_limit = 0;
    let mut g = Game::new(save, false).unwrap();
    g.join(ALICE).unwrap();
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
    g.join(ALICE).unwrap();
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
    let expected = g.state.players[ALICE].loc.pos.offset(x, y);
    g.act(ALICE, Action::Move(x, y)).unwrap();
    assert_eq!(g.state.players[ALICE].loc.pos, expected);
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
    g.state.players[ALICE].bag.count(id)
}

fn select(g: &mut Game, id: &str) -> usize {
    let slot = g.state.players[ALICE]
        .bag
        .slots
        .iter()
        .position(|s| s.as_ref().is_some_and(|s| s.id == id))
        .unwrap();
    g.act(ALICE, Action::Select(slot)).unwrap();
    slot
}

fn place(g: &mut Game, id: &str, p: Pos) {
    select(g, id);
    g.act(ALICE, Action::Place(p)).unwrap();
}

fn craft(g: &mut Game, id: &str) -> Result<(), String> {
    let i = g.data.recipes.iter().position(|r| r.out.0 == id).unwrap();
    g.act(ALICE, Action::Craft(i))
}

fn harvest(g: &mut Game, p: Pos) {
    g.act(ALICE, Action::Hit(p)).unwrap();
    seconds(g, 4);
}

#[test]
fn from_empty_hands_to_stone_tools() {
    let mut g = game();
    let tree = surface(3, -1);
    assert!(g.act(ALICE, Action::Hit(tree.pos)).is_err());
    step(&mut g, 1, 0);
    harvest(&mut g, tree.pos);
    assert_eq!(g.tile(tree).object, None);
    harvest(&mut g, Pos::new(3, 1));
    craft(&mut g, "wood_pick").unwrap();
    craft(&mut g, "bench").unwrap();

    step(&mut g, -1, 0);
    step(&mut g, -1, 0);
    let rock = Pos::new(-3, 1);
    g.act(ALICE, Action::Select(8)).unwrap();
    assert!(g.act(ALICE, Action::Hit(rock)).is_err());
    let pick = select(&mut g, "wood_pick");
    harvest(&mut g, rock);
    assert!(count(&g, "stone") > 0);
    let tool = g.state.players[ALICE].bag.slots[pick].as_ref().unwrap();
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
    give(&mut g, ALICE, "door", 1);
    let door = Pos::new(1, 0);
    assert!(g.act(ALICE, Action::Place(Pos::new(0, 0))).is_err());
    assert!(g.act(ALICE, Action::Place(Pos::new(8, 0))).is_err());
    place(&mut g, "door", door);
    for delta in [(1, 0), (1, 1), (1, -1), (i32::MIN, 0)] {
        assert!(g.act(ALICE, Action::Move(delta.0, delta.1)).is_err());
    }
    g.act(ALICE, Action::Use(door)).unwrap();
    step(&mut g, 1, 0);
    assert!(g.act(ALICE, Action::Use(door)).is_err());
    step(&mut g, -1, 0);
    g.act(ALICE, Action::Use(door)).unwrap();
    assert_eq!(g.tile(surface(1, 0)).object.as_deref(), Some("door"));

    step(&mut g, -1, 1);
    // An axial step's delay is still insufficient after a diagonal step.
    g.act(ALICE, Action::Move(0, -1)).unwrap();
    assert_eq!(g.state.players[ALICE].loc, surface(-1, 1));
    seconds(&mut g, 1);
    step(&mut g, 0, -1);
}

#[test]
fn crops_grow_after_reload_and_feed_the_player() {
    let mut g = game();
    g.state.rules.crop_seconds = 3;
    g.state.rules.hunger_seconds = 1;
    give(&mut g, ALICE, "seed", 1);
    give(&mut g, ALICE, "wood_hoe", 1);
    give(&mut g, ALICE, "fire", 1);
    let field = surface(1, 0);
    assert!(g.act(ALICE, Action::Place(field.pos)).is_err());
    place(&mut g, "wood_hoe", field.pos);
    place(&mut g, "seed", field.pos);
    let mut g = reload(g);
    assert_eq!(g.tile(field).object.as_deref(), Some("crop"));
    seconds(&mut g, 3);
    assert_eq!(g.tile(field).object.as_deref(), Some("wheat"));
    g.act(ALICE, Action::Use(field.pos)).unwrap();
    seconds(&mut g, 1);
    assert!(count(&g, "seed") > 0);
    assert_eq!(g.tile(field).floor.as_deref(), Some("farmland"));
    place(&mut g, "fire", Pos::new(-1, 0));
    craft(&mut g, "bread").unwrap();
    select(&mut g, "bread");
    assert!(g.state.players[ALICE].food < 100);
    g.act(ALICE, Action::Eat).unwrap();
    assert_eq!(g.state.players[ALICE].food, 100);
    assert_eq!(count(&g, "bread"), 0);
}

#[test]
fn chest_and_furnace_survive_a_server_restart() {
    let mut g = game();
    for (id, n) in [("chest", 1), ("furnace", 1), ("raw_iron", 4), ("coal", 2)] {
        give(&mut g, ALICE, id, n);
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
    assert!(g.act(ALICE, store()).is_err());
    g.act(ALICE, Action::Use(chest)).unwrap();
    g.act(ALICE, store()).unwrap();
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
    assert!(g.act(ALICE, retrieve()).is_err());
    g.act(ALICE, Action::Use(chest)).unwrap();
    g.act(ALICE, retrieve()).unwrap();
    assert_eq!(count(&g, "raw_iron"), 2);
    assert!(craft(&mut g, "iron").is_err());
    assert_eq!(count(&g, "iron"), 0);
    seconds(&mut g, 6);
    g.act(ALICE, Action::Use(oven)).unwrap();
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
    give(&mut g, ALICE, "bed", 1);
    give(&mut g, ALICE, "iron_helmet", 1);
    give(&mut g, ALICE, "wood", 8);
    let bed = surface(-1, 0);
    place(&mut g, "bed", bed.pos);
    g.act(ALICE, Action::Use(bed.pos)).unwrap();
    let from = select(&mut g, "iron_helmet");
    g.act(
        ALICE,
        Action::Transfer {
            from,
            to: BAG,
            count: 0,
        },
    )
    .unwrap();
    let death = g.state.players[ALICE].loc;
    let _ = g.act(LEO, Action::Hit(death.pos));
    assert_eq!(g.state.players[ALICE].hp, 100);
    seconds(&mut g, 1);

    g.pvp = true;
    g.act(LEO, Action::Hit(death.pos)).unwrap();
    let damaged = g.state.players[ALICE].hp;
    assert!((1..g.data.items["crystal_sword"].damage).contains(&(100 - damaged)));
    assert!(g.act(LEO, Action::Hit(death.pos)).is_err());
    assert_eq!(g.state.players[ALICE].hp, damaged);
    for _ in 0..10 {
        if g.state.players[ALICE].hp == 0 {
            break;
        }
        seconds(&mut g, 1);
        g.act(LEO, Action::Hit(death.pos)).unwrap();
    }
    let player = &g.state.players[ALICE];
    assert_eq!(player.hp, 0);
    assert_eq!(player.death, Some(death));
    assert!(player.bag.slots.iter().all(Option::is_none));
    assert_eq!(g.state.drops[&death].len(), 2);
    assert!(g.act(ALICE, Action::Pickup).is_err());
    g.act(ALICE, Action::Respawn).unwrap();
    assert_eq!(g.state.players[ALICE].loc, bed);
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
    give(&mut g, ALICE, "bow", 1);
    give(&mut g, ALICE, "arrow", 2);
    assert!(g.act(ALICE, Action::Hit(Pos::new(32, 0))).is_err());
    g.act(ALICE, Action::Hit(target)).unwrap();
    g.tick();
    let barrier = Pos::new(2, 0);
    g.act(LEO, Action::Place(barrier)).unwrap();
    seconds(&mut g, 1);
    assert_eq!(g.state.players[LEO].hp, 100);
    assert_eq!(count(&g, "arrow"), 1);

    g.act(ALICE, Action::Select(8)).unwrap();
    harvest(&mut g, barrier);
    select(&mut g, "bow");
    g.act(ALICE, Action::Hit(target)).unwrap();
    assert_eq!(g.state.players[LEO].hp, 100);
    seconds(&mut g, 1);
    assert!(g.state.players[LEO].hp < 100);
    assert_eq!(count(&g, "arrow"), 0);
    assert!(g.act(ALICE, Action::Hit(target)).is_err());
}

// Find a crystal without relying on a particular generator version's layout.
// The path contains only cardinal steps through open tiles.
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
    panic!("No crystal reachable from the entrance")
}

#[test]
fn cave_round_trip_keeps_construction_and_mined_crystals() {
    let mut g = game();
    give(&mut g, ALICE, "torch", 1);
    give(&mut g, ALICE, "floor", 1);
    give(&mut g, ALICE, "iron_pick", 1);
    let entrance = surface(12, 0);
    for _ in 0..10 {
        step(&mut g, 1, 0)
    }
    g.act(ALICE, Action::Use(entrance.pos)).unwrap();
    let exit = g.state.players[ALICE].loc;
    assert_eq!(exit.zone, Zone::Cave(entrance.pos));
    let lamp = exit.at(exit.pos.offset(1, 0));
    place(&mut g, "floor", lamp.pos);
    place(&mut g, "torch", lamp.pos);
    let (path, ore) = crystal_route(&mut g, exit);
    for &(x, y) in &path {
        step(&mut g, x, y)
    }
    assert!(g.act(ALICE, Action::Hit(ore.pos)).is_err());
    select(&mut g, "iron_pick");
    harvest(&mut g, ore.pos);
    assert!(count(&g, "crystal") > 0);
    for (x, y) in path.into_iter().rev() {
        step(&mut g, -x, -y)
    }
    g.act(ALICE, Action::Use(exit.pos)).unwrap();
    assert_eq!(g.state.players[ALICE].loc, entrance);

    let mut g = reload(g);
    g.act(ALICE, Action::Use(entrance.pos)).unwrap();
    assert_eq!(g.state.players[ALICE].loc, exit);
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
    give(&mut g, ALICE, "chest", 1);
    give(&mut g, ALICE, "wood", 4);
    place(&mut g, "chest", chest);
    for name in [ALICE, LEO] {
        g.act(name, Action::Use(chest)).unwrap();
    }
    let from = select(&mut g, "wood");
    let storage = BAG + ARMOR;
    g.act(
        ALICE,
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
    assert!(g.act(ALICE, take(4)).is_err());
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
    g.state.players.get_mut(ALICE).unwrap().food = 1;
    seconds(&mut g, 1);
    let hp = g.state.players[ALICE].hp;
    assert_eq!(hp, 100 - g.state.rules.starve_damage);
    give(&mut g, ALICE, "roast", 2);
    g.act(ALICE, Action::Eat).unwrap();
    seconds(&mut g, 1);
    assert_eq!(g.state.players[ALICE].hp, hp);
    g.act(ALICE, Action::Eat).unwrap();
    seconds(&mut g, 1);
    assert!(g.state.players[ALICE].hp > hp);
}
