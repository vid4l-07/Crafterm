use super::view::View;
use super::*;

mod sleep;

fn game() -> Game {
    let mut game = Game::new(Save::new(72), false).unwrap();
    game.join("Sun").unwrap();
    game
}
fn creature(g: &mut Game, kind: &str, x: i32, y: i32) {
    let loc = g.player("Sun").loc.at(Pos::new(x, y));
    g.state.mobs.push(Mob {
        loc,
        kind: kind.into(),
        hp: g.data.mobs[kind].hp,
        next: 0,
        attack: 0,
        flee: 0,
    })
}
fn cell(u: &Update, x: i32) -> &Cell {
    u.cells.iter().find(|c| c.pos == Pos::new(x, 0)).unwrap()
}

#[test]
fn masked_terrain_deltas_and_torch_behind_wall() {
    let mut g = game();
    g.state.tick = g.state.rules.hz * g.state.rules.day_seconds / 2;
    let at = |x| Location::default().at(Pos::new(x, 0));
    let mut view = View::default();
    g.edit(at(6)).tile.object = Some("iron_ore".into());
    g.drop_at(at(5), g.data.stack("wood", 3));
    creature(&mut g, "zombie", 5, 0);
    let dark = view.update(&mut g, "Sun").unwrap();
    assert!(cell(&dark, 6).tile.object.is_none());
    assert_eq!(cell(&dark, 5).light, world::daylight(0.));
    assert!(cell(&dark, 5).drop.is_none());
    assert_eq!(dark.actors.unwrap().len(), 1);
    assert!(view.update(&mut g, "Sun").is_none());

    g.edit(at(1)).tile.object = Some("wall".into());
    g.edit(at(4)).tile.object = Some("torch".into());
    let lit = view.update(&mut g, "Sun").unwrap();
    assert!(cell(&lit, 5).light[0] > 180);
    assert!(g.player("Sun").explored.contains_key(&at(5)));
    assert_eq!(cell(&lit, 6).tile.object.as_deref(), Some("iron_ore"));
    assert_eq!(cell(&lit, 5).drop.as_deref(), Some("wood"));
    assert_eq!(lit.actors.unwrap().len(), 2);
    assert!(lit.bag.is_none());
    g.edit(at(4)).tile.object = None;
    let again = view.update(&mut g, "Sun").unwrap();
    assert!(cell(&again, 6).tile.object.is_none() && cell(&again, 6).known);
    assert_eq!(again.actors.unwrap().len(), 1);
}

#[test]
fn torch_vision_respects_its_own_walls_even_in_daylight() {
    let mut g = game();
    let at = |x| Location::default().at(Pos::new(x, 0));
    g.edit(at(1)).tile.object = Some("wall".into());
    g.edit(at(4)).tile.object = Some("torch".into());
    g.edit(at(5)).tile.object = Some("wall".into());
    creature(&mut g, "zombie", 6, 0);
    let mut view = View::default();
    let blocked = view.update(&mut g, "Sun").unwrap();
    assert_eq!(blocked.actors.unwrap().len(), 1);
    assert!(!g.player("Sun").explored.contains_key(&at(6)));

    g.edit(at(5)).tile.object = None;
    let revealed = view.update(&mut g, "Sun").unwrap();
    assert_eq!(revealed.actors.unwrap().len(), 2);
    assert!(g.player("Sun").explored.contains_key(&at(6)));

    g.edit(at(4)).tile.object = Some("fire".into());
    let hidden = view.update(&mut g, "Sun").unwrap();
    assert_eq!(hidden.actors.unwrap().len(), 1);
}

#[test]
fn placing_a_torch_preserves_the_saved_personal_light_format() {
    let mut g = game();
    g.player_mut("Sun").bag.slots[0] = Some(g.data.stack("torch", 1));
    let pos = Pos::new(1, 0);
    g.act("Sun", Action::Place(pos)).unwrap();
    let saved = serde_json::to_string(&g.state).unwrap();
    assert!(!saved.contains("grants_vision"));
    let mut restored = Game::new(serde_json::from_str(&saved).unwrap(), false).unwrap();
    restored.join("Sun").unwrap();
    let wall = Location::default().at(Pos::new(0, 1));
    restored.edit(wall).tile.object = Some("wall".into());
    creature(&mut restored, "zombie", 1, 2);
    let u = View::default().update(&mut restored, "Sun").unwrap();
    assert_eq!(cell(&u, 1).tile.object.as_deref(), Some("torch"));
    assert_eq!(u.actors.unwrap().len(), 2);
}

#[test]
fn arrows_travel_hit_and_collide_with_new_obstacles() {
    let mut g = game();
    creature(&mut g, "rabbit", 4, 0);
    g.state.mobs[0].next = 100;
    for (i, id) in ["bow", "arrow"].into_iter().enumerate() {
        g.player_mut("Sun").bag.slots[i] = Some(g.data.stack(id, i as u16 + 1));
    }
    let target = Pos::new(4, 0);
    g.act("Sun", Action::Hit(target)).unwrap();
    assert!(g.act("Sun", Action::Hit(target)).is_err());
    g.tick();
    assert_eq!(g.shots[0].loc.pos, Pos::new(1, 0));
    let obstacle = Location::default().at(Pos::new(2, 0));
    g.edit(obstacle).tile.object = Some("wall".into());
    for _ in 0..18 {
        g.tick()
    }
    assert!(g.shots.is_empty());
    assert_eq!(g.state.mobs[0].hp, g.data.mobs["rabbit"].hp);
    g.edit(obstacle).tile.object = None;
    g.act("Sun", Action::Hit(target)).unwrap();
    for _ in 0..15 {
        g.tick()
    }
    assert!(g.state.mobs.is_empty());
    assert_eq!(g.player("Sun").bag.count("arrow"), 0);
    assert_eq!(g.state.drops[&obstacle.at(target)][0].id, "meat")
}

#[test]
fn hostile_walks_around_barrier_and_animals_flee() {
    let mut g = game();
    g.state.rules.mob_limit = 0;
    let wall = Location::default().at(Pos::new(1, 0));
    g.edit(wall).tile.object = Some("wall".into());
    creature(&mut g, "zombie", 2, 0);
    for _ in 0..120 {
        g.tick();
        assert_ne!(g.state.mobs[0].loc, wall);
    }
    assert!(g.player("Sun").hp < 100);
    g.state.mobs.clear();
    creature(&mut g, "sheep", 0, 1);
    g.act("Sun", Action::Hit(Pos::new(0, 1))).unwrap();
    g.tick();
    assert!(g.state.mobs[0].loc.pos.dist(Pos::default()) > 1.);
}

#[test]
fn obsolete_content_is_rejected_before_startup() {
    let mut state = Save::new(10);
    state.generation.cave_ores.clear();
    state.generation.cave_ores.insert("absent".into(), 0.1);
    assert!(Game::new(state, false).is_err());
}

#[test]
fn protocol_round_trip_and_maximum_view() {
    let mut g = game();
    g.state.rules.vision = 64;
    let mut view = View::default();
    view.resize(i32::MAX, i32::MAX);
    let packet = Reply::State(Box::new(view.update(&mut g, "Sun").unwrap()));
    let wire = serde_json::to_vec(&packet).unwrap();
    assert!(wire.len() <= MAX_UPDATE);
    let Reply::State(update) = serde_json::from_slice(&wire).unwrap() else {
        panic!()
    };
    assert_eq!(update.cells.len(), 129 * 97);
    assert_eq!(update.status.unwrap().hp, 100);
}

#[test]
fn dusk_allows_hostiles_even_when_animals_filled_their_quota() {
    let mut g = game();
    g.state.rules.mob_limit = 4;
    g.state.rules.spawn_seconds = 1;
    g.data
        .mobs
        .retain(|id, _| matches!(id.as_str(), "sheep" | "zombie"));
    for _ in 0..g.state.rules.hz * 5 {
        g.tick()
    }
    assert_eq!(g.state.mobs.len(), 2);
    assert!(g.state.mobs.iter().all(|m| m.kind == "sheep"));
    g.state.tick = g.state.rules.hz * g.state.rules.day_seconds / 2;
    for _ in 0..g.state.rules.hz * 3 {
        g.tick()
    }
    assert!(g.state.mobs.iter().any(|m| m.kind == "zombie"));
}

#[test]
fn underground_encounters_and_clocks_are_independent() {
    let mut g = game();
    g.join("Moon").unwrap();
    let entrance = Pos::new(12, 0);
    let at = Location {
        zone: Zone::Cave(entrance),
        pos: g.world.cave_spawn(entrance),
    };
    g.player_mut("Sun").loc = at;
    g.state.rules.spawn_seconds = 1;
    g.data.mobs.retain(|id, _| id == "wraith");
    let ambient = g.light_at(at.at(at.pos.offset(8, 0)));
    for _ in 0..g.state.rules.hz * 4 {
        g.tick()
    }
    assert!(g.state.mobs.iter().any(|m| m.loc.zone == at.zone));
    assert!(g.state.mobs.iter().all(|m| m.loc.zone == at.zone));
    let before = g.light_at(Location::default().at(Pos::new(8, 0)));
    g.state.tick = g.state.rules.hz * g.state.rules.day_seconds / 2;
    assert_ne!(before, g.light_at(Location::default().at(Pos::new(8, 0))));
    assert_eq!(ambient, g.light_at(at.at(at.pos.offset(8, 0))));
}

#[test]
fn walking_past_trees_and_rocks_keeps_resources_loot_and_creatures_visible() {
    let mut g = game();
    let at = |x| Location::default().at(Pos::new(x, 0));
    for (x, id) in [(1, "tree"), (2, "boulder"), (3, "tree"), (4, "iron_ore")] {
        g.edit(at(x)).tile.object = Some(id.into());
    }
    g.drop_at(at(4), g.data.stack("wood", 1));
    creature(&mut g, "rabbit", 5, 0);
    let mut view = View::default();
    let first = view.update(&mut g, "Sun").unwrap();
    assert_eq!(cell(&first, 4).drop.as_deref(), Some("wood"));
    assert_eq!(first.actors.as_ref().unwrap().len(), 2);
    assert!(g.player("Sun").explored.contains_key(&at(5)));
    g.state.mobs[0].next = 100;
    let mut cells: HashMap<_, _> = first.cells.into_iter().map(|c| (c.pos, c)).collect();
    for dy in [1, 1, -1, -1] {
        g.act("Sun", Action::Move(0, dy)).unwrap();
        for _ in 0..4 {
            g.tick()
        }
        let delta = view.update(&mut g, "Sun").unwrap();
        cells.extend(delta.cells.into_iter().map(|c| (c.pos, c)));
        assert_eq!(cells[&at(4).pos].drop.as_deref(), Some("wood"));
        assert!(delta.actors.is_none_or(|actors| actors.len() == 2));
        for x in 1..=4 {
            assert_eq!(cells[&at(x).pos].tile.object, g.tile(at(x)).object, "x={x}");
        }
    }

    g.edit(at(1)).tile.object = Some("wall".into());
    let blocked = view.update(&mut g, "Sun").unwrap();
    assert!(cell(&blocked, 2).tile.object.is_none());
    assert!(cell(&blocked, 4).drop.is_none());
    assert_eq!(blocked.actors.unwrap().len(), 1);
    for x in 1..=4 {
        g.edit(at(x)).tile.object = None;
    }
    g.edit(at(6)).tile.object = Some("tree".into());
    let day = view.update(&mut g, "Sun").unwrap();
    assert_eq!(cell(&day, 6).tile.object.as_deref(), Some("tree"));
    g.state.tick = g.state.rules.hz * g.state.rules.day_seconds / 2;
    let night = view.update(&mut g, "Sun").unwrap();
    assert!(cell(&night, 6).tile.object.is_none());
}

#[test]
fn only_barriers_block_sight_and_torchlight_on_the_surface() {
    let mut g = game();
    g.state.tick = g.state.rules.hz * g.state.rules.day_seconds / 2;
    let at = |x| Location::default().at(Pos::new(x, 0));
    g.edit(at(1)).tile.object = Some("torch".into());
    let obstacle = at(2);
    let target = at(4);
    let unobstructed = g.light_at(target);
    assert!(unobstructed[0] > g.state.rules.threshold);

    for id in [
        "tree", "boulder", "iron_ore", "coal_ore", "furnace", "cactus", "fence",
    ] {
        g.edit(obstacle).tile.object = Some(id.into());
        assert!(g.solid(obstacle), "{id}");
        assert!(g.sight(at(0), target), "{id}");
        assert_eq!(g.light_at(target), unobstructed, "{id}");
    }
    for id in ["wall", "door"] {
        g.edit(obstacle).tile.object = Some(id.into());
        assert!(!g.sight(at(0), target), "{id}");
        assert_eq!(g.light_at(target), world::daylight(0.), "{id}");
    }
    g.edit(obstacle).tile.object = Some("open_door".into());
    assert!(g.sight(at(0), target));
    assert_eq!(g.light_at(target), unobstructed);
}

#[test]
fn cave_veins_still_form_an_opaque_wall() {
    let mut g = game();
    let zone = Zone::Cave(Pos::new(12, 0));
    let from = Location {
        zone,
        pos: Pos::new(30, 31),
    };
    let middle = from.at(from.pos.offset(1, 0));
    let to = from.at(from.pos.offset(2, 0));
    for id in [
        "iron_ore", "coal_ore", "crystal_ore", "cave_wall", "bedrock",
    ] {
        g.edit(middle).tile.object = Some(id.into());
        assert!(!g.sight(from, to), "{id}");
    }
    g.edit(middle).tile.object = None;
    assert!(g.sight(from, to));
}

#[test]
fn walking_around_a_corner_preserves_the_visible_house_but_not_station_access() {
    let mut g = game();
    let door = Pos::new(2, 0);
    let bench = Pos::new(2, 1);
    let wall = Pos::new(1, 0);
    for (id, pos) in [("door", door), ("bench", bench), ("wall", wall)] {
        g.player_mut("Sun").bag.slots[0] = Some(g.data.stack(id, 1));
        g.act("Sun", Action::Place(pos)).unwrap();
    }
    let mut view = View::default();
    let mut tiles = HashMap::new();
    for (dx, dy) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
        g.act("Sun", Action::Move(dx, dy)).unwrap();
        for _ in 0..4 {
            g.tick();
        }
        let delta = view.update(&mut g, "Sun").unwrap();
        tiles.extend(delta.cells.into_iter().map(|c| (c.pos, c.tile.object)));
        for (pos, id) in [(door, "door"), (bench, "bench"), (wall, "wall")] {
            assert_eq!(
                g.tile(Location::default().at(pos)).object.as_deref(),
                Some(id)
            );
            assert_eq!(
                tiles[&pos].as_deref(),
                Some(id),
                "from {:?}",
                g.player("Sun").loc.pos
            );
        }
    }
    assert!(g.stations(g.player("Sun").loc).is_empty());
    assert!(g.act("Sun", Action::Use(bench)).is_err());
    assert!(g.act("Sun", Action::Use(door)).is_err());
}

#[test]
fn remembered_buildings_survive_reload_and_are_private_to_each_observer() {
    let mut g = game();
    let at = |x| Location::default().at(Pos::new(x, 0));
    // A save predating known_as. Seeing the workbench records its appearance.
    g.edit(at(2)).tile.object = Some("bench".into());
    let saved = serde_json::to_string(&g.state).unwrap();
    assert!(!saved.contains("known_as"));
    let mut g = Game::new(serde_json::from_str(&saved).unwrap(), false).unwrap();
    g.join("Sun").unwrap();
    let visible = View::default().update(&mut g, "Sun").unwrap();
    assert_eq!(cell(&visible, 2).tile.object.as_deref(), Some("bench"));

    g.edit(at(1)).tile.object = Some("wall".into());
    g.drop_at(at(2), g.data.stack("wood", 1));
    let saved = serde_json::to_string(&g.state).unwrap();
    let mut g = Game::new(serde_json::from_str(&saved).unwrap(), false).unwrap();
    g.join("Sun").unwrap();
    g.join("Moon").unwrap();
    g.player_mut("Moon").loc = at(-1);
    let known = View::default().update(&mut g, "Sun").unwrap();
    let unknown = View::default().update(&mut g, "Moon").unwrap();
    assert_eq!(cell(&known, 2).tile.object.as_deref(), Some("bench"));
    assert!(cell(&known, 2).drop.is_none());
    assert!(cell(&unknown, 2).tile.object.is_none());
    assert!(cell(&unknown, 2).drop.is_none());
}

#[test]
fn door_memory_tracks_observed_toggles_and_is_cleared_on_dismantling() {
    let mut g = game();
    let at = |x| Location::default().at(Pos::new(x, 0));
    let door = at(2);
    g.player_mut("Sun").bag.slots[0] = Some(g.data.stack("door", 1));
    g.act("Sun", Action::Place(door.pos)).unwrap();
    g.edit(at(1)).tile.object = Some("wall".into());
    g.join("Moon").unwrap();
    g.player_mut("Moon").loc = at(3);
    g.act("Moon", Action::Use(door.pos)).unwrap();
    let hidden = View::default().update(&mut g, "Sun").unwrap();
    assert_eq!(cell(&hidden, 2).tile.object.as_deref(), Some("door"));
    g.edit(at(1)).tile.object = None;
    let visible = View::default().update(&mut g, "Sun").unwrap();
    assert_eq!(cell(&visible, 2).tile.object.as_deref(), Some("open_door"));
    g.edit(at(1)).tile.object = Some("wall".into());
    let hidden = View::default().update(&mut g, "Sun").unwrap();
    assert_eq!(cell(&hidden, 2).tile.object.as_deref(), Some("open_door"));
    g.act("Moon", Action::Hit(door.pos)).unwrap();
    for _ in 0..g.state.rules.hz * 2 {
        g.tick()
    }
    assert!(g.tile(door).object.is_none());
    let removed = View::default().update(&mut g, "Sun").unwrap();
    assert!(cell(&removed, 2).tile.object.is_none());
    g.player_mut("Moon").bag.slots[0] = Some(g.data.stack("chest", 1));
    g.act("Moon", Action::Place(door.pos)).unwrap();
    let replaced = View::default().update(&mut g, "Sun").unwrap();
    assert!(cell(&replaced, 2).tile.object.is_none());
}
