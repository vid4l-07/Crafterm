use super::*;

fn recipe(data: &Data, id: &str) -> usize {
    data.recipes.iter().position(|r| r.out.0 == id).unwrap()
}

#[test]
fn rejects_broken_references() {
    let mut data = Data::load().unwrap();
    data.items.remove("wood");
    assert!(data.validate().is_err());

    let mut data = Data::load().unwrap();
    data.recipes[0].station = Some("missing".into());
    assert!(data.validate().is_err());
}

#[test]
fn pickup_fills_partial_stacks_and_is_atomic() {
    let data = Data::load().unwrap();
    let mut bag = Inventory::default();
    let max = data.items["wood"].stack;
    bag.add(&data, data.stack("wood", max + 1)).unwrap();
    assert_eq!(bag.slots[0], Some(data.stack("wood", max)));
    assert_eq!(bag.slots[1], Some(data.stack("wood", 1)));
    assert_eq!(bag.take(0, 0).unwrap().count, max);
    bag.add(&data, data.stack("wood", 5)).unwrap();
    assert!(bag.slots[0].is_none());
    assert_eq!(bag.slots[1], Some(data.stack("wood", 6)));
    bag.add(&data, data.stack("stone", BAG as u16 - 1)).unwrap();
    for slot in &mut bag.slots[2..BAG] {
        *slot = Some(data.stack("wood_pick", 1));
    }
    let before = bag.clone();
    assert!(bag.add(&data, data.stack("wood", max)).is_err());
    assert!(bag.add(&data, data.stack("unknown", 1)).is_err());
    assert!(bag.take(1, u16::MAX).is_err());
    assert!(bag.remove("wood", 7).is_err());
    assert_eq!(bag, before);
}

#[test]
fn split_merge_and_swap_across_chest() {
    let data = Data::load().unwrap();
    let mut bag = Inventory::default();
    let mut chest = Inventory::chest();
    let max = data.items["wood"].stack;
    bag.add(&data, data.stack("wood", max)).unwrap();
    bag.add(&data, data.stack("stone", 1)).unwrap();
    bag.transfer(&data, None, 0, 2, 10).unwrap();
    assert_eq!(bag.slots[2], Some(data.stack("wood", 10)));
    let last = BAG * 2 + ARMOR - 1;
    bag.transfer(&data, Some(&mut chest), 2, last, 0).unwrap();
    bag.add(&data, data.stack("wood", 3)).unwrap();
    bag.transfer(&data, Some(&mut chest), last, 0, 0).unwrap();
    assert_eq!(bag.count("wood"), max);
    assert_eq!(chest.count("wood"), 3);
    bag.transfer(&data, Some(&mut chest), 1, last, 0).unwrap();
    assert_eq!(bag.count("wood"), max + 3);
    assert_eq!(chest.count("stone"), 1);
    assert_eq!(bag.count("stone"), 0);
}

#[test]
fn transfer_checks_both_armor_directions_and_indices() {
    let data = Data::load().unwrap();
    let mut bag = Inventory::default();
    bag.add(&data, data.stack("iron_helmet", 1)).unwrap();
    bag.add(&data, data.stack("wood", 8)).unwrap();
    bag.transfer(&data, None, 0, BAG, 0).unwrap();
    assert_eq!(bag.count("iron_helmet"), 0);
    let before = bag.clone();
    for (from, to, n) in [
        (1, 0, u16::MAX),
        (BAG, 1, 0),
        (1, BAG, 0),
        (BAG, BAG + 1, 0),
        (1, 1, 1),
        (1, BAG + ARMOR, 1),
        (1, usize::MAX, 1),
        (usize::MAX, 0, 1),
    ] {
        assert!(bag.transfer(&data, None, from, to, n).is_err());
        assert_eq!(bag, before);
    }
    bag.transfer(&data, None, BAG, 0, 0).unwrap();
    assert_eq!(bag.count("iron_helmet"), 1);
}

#[test]
fn failed_recipe_preserves_every_slot() {
    let data = Data::load().unwrap();
    let mut bag = Inventory::default();
    bag.add(&data, data.stack("wood", 5)).unwrap();
    let before = bag.clone();
    let stone_pick = recipe(&data, "stone_pick");
    assert!(bag.craft(&data, stone_pick, &["bench".into()]).is_err());
    assert!(bag.craft(&data, usize::MAX, &[]).is_err());
    assert_eq!(bag, before);
    bag.slots[1..BAG].fill(Some(data.stack("wood_pick", 1)));
    let before = bag.clone();
    assert!(bag.craft(&data, recipe(&data, "bench"), &[]).is_err());
    assert_eq!(bag, before);
}

#[test]
fn tool_progression_uses_resources_stations_and_fuel() {
    let data = Data::load().unwrap();
    let mut bag = Inventory::default();
    let mut stations = vec![];
    for (resource, out, station) in [
        ("tree", "wood_pick", None),
        ("tree", "bench", None),
        ("boulder", "stone_pick", Some("bench")),
        ("boulder", "furnace", Some("bench")),
        ("iron_ore", "iron", Some("furnace")),
        ("tree", "iron_pick", Some("bench")),
        ("crystal_ore", "crystal_pick", Some("bench")),
    ] {
        let block = &data.blocks[resource];
        if block.tier > 0 {
            assert!(bag.slots.iter().flatten().any(|stack| {
                let item = &data.items[&stack.id];
                item.tool == block.tool && item.tier >= block.tier
            }));
        }
        for (id, count) in &block.drops {
            bag.add(&data, data.stack(id, *count)).unwrap();
        }
        let index = recipe(&data, out);
        if let Some(id) = station {
            assert!(bag.craft(&data, index, &[]).is_err());
            if !stations.iter().any(|s| s == id) {
                bag.remove(id, 1).unwrap();
                stations.push(id.to_owned());
            }
        }
        if out == "iron" {
            assert!(bag.craft(&data, index, &stations).is_err());
            bag.add(&data, data.stack("coal", 1)).unwrap();
        }
        if station == Some("furnace") {
            let result = bag.consume(&data, index, &stations).unwrap();
            assert_eq!(bag.count("iron"), 0);
            assert_eq!(result, data.stack("iron", 2));
            bag.add(&data, result).unwrap();
        } else {
            bag.craft(&data, index, &stations).unwrap();
        }
        assert!(bag.count(out) > 0);
    }
    assert_eq!(bag.count("coal"), 0);
    assert_eq!(bag.count("crystal_pick"), 1);
}

#[test]
fn atlas_covers_all_visible_content() {
    let data = Data::load().unwrap();
    let sprites = crate::graphics::Sprites::load().unwrap();
    for id in data
        .items
        .keys()
        .chain(data.blocks.keys())
        .chain(data.mobs.keys())
    {
        assert!(sprites.contains(id), "Missing sprite for {id}");
    }
}
