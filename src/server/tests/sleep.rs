use super::*;

#[test]
fn sleep_skips_to_morning_without_advancing_simulation_timers() {
    for (hour, expected_day) in [(12, 1), (18, 2), (23, 2), (0, 2), (5, 2), (6, 2)] {
        let mut g = game();
        let bed = Location::default().at(Pos::new(1, 0));
        g.edit(bed).tile.object = Some("bed".into());
        let period = g.state.rules.day_seconds * g.state.rules.hz;
        let now = period * (if hour < 8 { hour + 24 } else { hour }) / 24 - period * 34 / 100;
        g.state.tick = now;
        g.session("Sol").attack = now + 5;
        let mut view = View::default();
        let before = view.update(&mut g, "Sol").unwrap().status.unwrap();
        assert_eq!(before.minute, hour as u16 * 60);
        g.act("Sol", Action::Use(bed.pos)).unwrap();
        let after = view.update(&mut g, "Sol").unwrap().status.unwrap();
        assert_eq!(after.spawn, bed);
        assert_eq!(after.day, expected_day);
        if (6..18).contains(&hour) {
            assert_eq!(after.minute, before.minute);
        } else {
            assert_eq!(after.minute, 8 * 60);
            assert_eq!(g.light_at(bed.at(Pos::new(6, 0))), [255; 3]);
        }
        assert_eq!(g.state.tick, now);
        assert_eq!(g.online["Sol"].attack, now + 5);
        let saved = serde_json::to_string(&g.state).unwrap();
        let mut restored = Game::new(serde_json::from_str(&saved).unwrap(), false).unwrap();
        restored.join("Sol").unwrap();
        let loaded = View::default()
            .update(&mut restored, "Sol")
            .unwrap()
            .status
            .unwrap();
        assert_eq!(
            (loaded.day, loaded.minute, loaded.spawn),
            (after.day, after.minute, bed)
        );
    }
}

fn night_with_two_players() -> Game {
    let mut g = game();
    g.join("Luna").unwrap();
    g.state.tick = g.state.rules.day_seconds * g.state.rules.hz / 2;
    for x in [-1, 1] {
        g.edit(Location::default().at(Pos::new(x, 0))).tile.object = Some("bed".into());
    }
    g
}

#[test]
fn everyone_on_surface_must_sleep_and_can_get_up() {
    let mut g = night_with_two_players();
    let before = g.clock();
    let sol = Pos::new(1, 0);
    let luna = Pos::new(-1, 0);
    g.act("Sol", Action::Use(sol)).unwrap();
    assert_eq!(g.clock(), before);
    assert!(g.online["Luna"].notice.as_deref().unwrap().contains("1/2"));
    g.act("Sol", Action::Move(0, -1)).unwrap();
    g.act("Luna", Action::Use(luna)).unwrap();
    assert!(!g.online["Sol"].sleeping);
    assert_eq!(g.clock(), before);
    g.act("Sol", Action::Use(sol)).unwrap();
    assert_eq!(g.clock(), (2, 480));
    for name in ["Sol", "Luna"] {
        assert!(!g.online[name].sleeping);
        let status = View::default()
            .update(&mut g, name)
            .unwrap()
            .status
            .unwrap();
        assert_eq!((status.day, status.minute), (2, 480));
    }
}

#[test]
fn lost_bed_damage_and_sunrise_cancel_pending_sleep() {
    let mut g = night_with_two_players();
    let bed = Location::default().at(Pos::new(1, 0));
    g.act("Sol", Action::Use(bed.pos)).unwrap();
    g.damage("Sol", 1, false);
    assert!(!g.online["Sol"].sleeping);
    g.act("Sol", Action::Use(bed.pos)).unwrap();
    g.edit(bed).tile.object = None;
    g.tick();
    assert!(!g.online["Sol"].sleeping);
    g.act("Luna", Action::Use(Pos::new(-1, 0))).unwrap();
    let day = g.state.rules.hz * g.state.rules.day_seconds;
    g.state.tick = day * 91 / 100 - 1;
    g.tick();
    assert_eq!(g.clock(), (2, 360));
    assert!(!g.online["Luna"].sleeping);
    assert_eq!(g.state.skipped_ticks, 0);
}

#[test]
fn disconnected_dead_and_underground_players_do_not_block_sleep() {
    let mut g = night_with_two_players();
    g.act("Sol", Action::Use(Pos::new(1, 0))).unwrap();
    g.leave("Luna");
    g.tick();
    assert_eq!(g.clock(), (2, 480));

    let mut g = night_with_two_players();
    let cave = Zone::Cave(Pos::new(12, 0));
    let bed = Location {
        zone: cave,
        pos: Pos::new(31, 32),
    };
    g.player_mut("Luna").loc = bed;
    g.edit(bed).tile.object = Some("bed".into());
    g.act("Luna", Action::Use(bed.pos)).unwrap();
    assert_eq!(g.player("Luna").spawn, bed);
    assert!(!g.online["Luna"].sleeping);
    assert_eq!(g.state.skipped_ticks, 0);
    g.join("Mar").unwrap();
    g.damage("Mar", 100, true);
    g.act("Sol", Action::Use(Pos::new(1, 0))).unwrap();
    assert_eq!(g.clock(), (2, 480));
}

#[test]
fn old_saves_start_without_skipped_time() {
    let mut value = serde_json::to_value(Save::new(5)).unwrap();
    value.as_object_mut().unwrap().remove("skipped_ticks");
    let g = Game::new(serde_json::from_value(value).unwrap(), false).unwrap();
    assert_eq!(g.state.skipped_ticks, 0);
    assert_eq!(g.clock(), (1, 489));
}
