<div align="center">

# Out of Bounds

</div>

A real-time survival sandbox for the Linux terminal. Start empty-handed in a meadow. Hunt, grow crops, build bridges and a home, or venture into caves with an iron pickaxe and a handful of torches. The world follows a day and night cycle and supports multiple players on the same network.

Try the game directly over SSH without building or installing it locally.

```bash
ssh nl-ams05.altare.global -p 32388
```

https://github.com/user-attachments/assets/97280a72-fafd-4f77-8fa8-d05f08787c19



The top-down view combines 8 × 8 sprites, RGB lighting, shadows, and a camera dead zone. Explore grasslands, forests, deserts, mountains, rivers, lakes, and independent dungeons. The initial catalog contains 49 items, 26 blocks, 39 recipes, and eight creature species.

## Build and play

You need Linux, a recent Rust compiler with Cargo, a system linker, and a terminal supporting UTF-8, True Color, and the `▀` character. The project has been built with Rust 1.96.1 on Fedora. Kitty, a monospace font, and a window of at least 110 × 36 cells are recommended. The client minimum is 64 × 24. Local games use TCP over loopback.

On Fedora, the required compiler and terminal packages are `rust`, `cargo`, `gcc`, and `kitty`. Install them with `sudo dnf install rust cargo gcc kitty` if needed. `rustfmt` and `clippy` are also useful for development. Cargo downloads Rust dependencies on the first build.

Run from the project directory:

```bash
cargo build --release --workspace
./target/release/out-of-bounds
```

You can also use `cargo run --release`. The binary embeds the catalog and sprites. Settings and saves are read and written **relative to the working directory**. Running from a different directory shows a different world list.

## Unsaved demo

After building in release mode, jump straight into a new world:

```bash
./target/release/out-of-bounds --demo
```

You can also use `cargo run --release -- --demo`. Each run generates a new seed and uses the default controls. The game exists only in memory. Demo mode neither reads nor writes worlds or settings. Press **Esc**, then **Q** to exit and discard progress.

## Your first game

1. Choose **Single player → Create world**. Enter a name and press Enter. Names accept letters, numbers, hyphens, and underscores, up to 32 bytes. Press ↓ to keep a random seed, or Enter to type a decimal unsigned 64-bit integer. Confirm **Create and play**.
2. Move one tile right with D. Aim at the tree northeast of you at `(3, -1)`. Left-click once and wait 1.8 seconds without moving. With the keyboard, from `(1, 0)`, press X, →, →, ↑, then Space. Five wood go into your inventory. Moving or changing tools interrupts harvesting.
3. Press C and Enter to craft a wooden pickaxe. Use the remaining three wood to craft a workbench. Esc returns to the world. Select the workbench on the hotbar and place it on a nearby empty tile with right-click or V.
4. Find boulders to the west, such as `(-3, 1)`. Equip the pickaxe. Collect more wood and stone and craft a stone pickaxe near the workbench. Green recipes have the required materials and station available. Ingredient counts show how much you have and how much you need.
5. Iron is at `(0, -4)` and coal at `(1, -4)`. Iron requires a stone pickaxe. Craft and place a furnace, then choose the iron ingot recipe nearby. The furnace consumes two raw iron and one coal. After about five seconds, two ingots appear on the furnace. Aim at it and press F to collect them.
6. Bring an iron pickaxe to mine abyssal crystal. The first cave entrance is east at `(12, 0)`. Press F to enter. In the arrival room, X then F lets you return when standing on the exit. Other surface entrances lead to different caves. Place torches to reveal veins, creatures, and items nearby.

## Default controls

| Control | Action |
|---|---|
| WASD | Walk and orient the target |
| Y, U, B, N | Northwest, northeast, southwest, southeast movement |
| Arrows / X | Move the target / center it on your feet |
| Space / left-click | Attack, shoot, or start harvesting |
| V / right-click | Place the selected item or till soil with a hoe |
| F / right-click on an object | Use, open, collect, harvest, enter, or leave |
| 1–9, wheel, or click on hotbar | Select a hotbar slot |
| E / C | Inventory / crafting |
| R / G / Q | Eat / pick up at your feet / drop one item |
| M | Map of the current area. Arrows pan; Home centers on the player |
| T | Chat. Enter sends; Esc cancels |
| + or = / - | Zoom in / out |
| Esc | Close a panel or open the pause menu |
| Enter / Q while paused | Resume / save the local game and return to the menu |
| Enter on the death screen | Respawn |
| Ctrl+C | Exit the process. The local server saves before shutting down |

Kitty supports holding two movement keys together. In other terminals, movement relies on key repeat. The gold marker identifies the action tile. Normal interaction range is 2.4 tiles and requires line of sight. The minimap sits in the upper-right corner. On the full map, white marks your position, gold marks the map center, and red marks your last death in that area.

**Inventory and chests.** The first nine slots form the hotbar. Use arrows and Enter, or left-click, to select a source and destination. H or right-click on the source takes half a stack, rounded up. Combine stacks, swap them, or place a helmet and chestplate in the two equipment slots. Opening a chest shows its 27 slots below. Yellow numbers on tools show remaining uses. Q drops one item from your bag or equipment.

**Crafting.** Press **/** or **Tab**, or click the search bar. Type part of a name to filter recipes: `iron pickaxe` finds the iron pickaxe. Esc clears the filter; pressing it again closes the menu. Navigate with ↑ and ↓, Page Up and Page Down, or the wheel. Enter crafts the active recipe. Clicking selects a recipe; clicking it again crafts it. F on a station opens the menu near its recipes. Stations work while within reach. If an item lies on top, F collects it first.

## Survival and building

- A full day lasts 12 minutes by default. Hunger decreases by one every ten seconds. With at least 65 food, you regenerate two health every five seconds. With no food, you lose five health in that interval.
- Pick berries, hunt sheep and rabbits, cook meat at a campfire, or make bread. Use a hoe on clear ground, plant seeds, and wait about 100 seconds. Harvest ripe wheat with F. Grass tufts, berry bushes, and wheat provide seeds.
- Axes speed up logging, shovels remove floors, and pickaxes break rocks and ore. Progress through wood, stone, iron, and crystal. To fight, select a sword or a bow with arrows in your bag. Aim at the enemy's tile. Arrows take time to travel and obstacles stop them.
- Wooden floors let you cross water. Place walls, doors, fences, workbenches, chests, furnaces, beds, torches, or campfires on floors. Use F to open and close doors. To dismantle a floor, first remove anything on top of it. Empty chests first if you want to choose where to store their contents.
- **Sleeping.** Aim at a bed and press F or right-click. This always sets your spawn point. On the surface, between 18:00 and before 06:00, sleeping also advances the clock to 08:00. Hunger, crop, furnace, and combat timers keep their existing deadlines.
- In multiplayer, every living, connected surface player must sleep. Move or use the bed again to get up. Damage or losing access to the bed cancels sleep. Dungeon beds only set your spawn point.
- Death drops your entire inventory and equipment at the death location. Return and walk over the items or press F. Other players can collect them too.
- You can see and shine light through trees, boulders, surface ore, and furnaces. They still block movement and arrows. Walls, closed doors, and cave walls block sight and light.
- Torches extend your vision. You can see enemies, trees, and loot on tiles they illuminate, even if a wall blocks your own view. Opaque obstacles block vision from the torch. Cave silhouettes remain visible in dim light. You remember structures you placed or saw even after turning a corner. Interacting still requires direct sight. The map records terrain you have seen.

## Save and load

Select an existing world in **Single player** or **Host LAN game**. Personal progress is identified by player name. Use the same name to recover your character. The server saves every 45 seconds and on normal shutdown. Esc pauses a single-player game. Inventory and crafting panels keep time running.

Each world lives in `saves/NAME.json`, including its seed, clock, rules, changes, items, creatures, players, and maps. An adjacent `.lock` file prevents opening the same world twice. It may remain after shutdown. To make a backup, stop the server and copy the JSON file. Do not edit a running world.

## Play over LAN

Use the same build and **different player names**. Set names in Settings.

- **Host LAN game** opens a new or saved world. Configure the TCP port, optional password, and PvP. Confirm to connect your client automatically. Returning to the menu shuts down that server.
- **Find LAN games** sends UDP queries on port 42618. An asterisk marks password-protected games. Choose a server and confirm your name and password in the form.
- **Direct connection** accepts addresses such as `192.168.1.25:42617` or `computer.local:42617`. Use it when discovery is blocked or multiple servers share a machine. The network must allow TCP traffic on the selected port.
- Client pause menus keep LAN games running. Disconnect and reconnect with the same name while the server is active.

### Dedicated server

To keep a world running after closing your client, start a separate process from the saves directory's parent:

```bash
./target/release/out-of-bounds --server Valley --bind 0.0.0.0:42617 --seed 123
```

`--server Valley` is sufficient with default settings. The seed applies when creating the world. Add `--pvp` to enable damage between players. The server reads its optional password from `OUT_OF_BOUNDS_PASSWORD`. Stop with Ctrl+C or SIGTERM to save. Clients may join and leave without stopping the process.

**Use trusted local networks only.** The protocol sends chat, names, and passwords in plaintext. The password is shared, and anyone who knows a disconnected player's name can use that character. The server accepts up to 16 connections. To listen on this machine only, use `--bind 127.0.0.1:42617`. Internet hosting would require authenticated encryption, individual identities, admission controls, and a review of the protocol and its limits.

## Settings and limitations

- The client creates `settings.json` on startup. Settings lets you edit your name, FPS (5–120), zoom (2, 4, 6, 8, 10, or 12 pixels per tile), camera margin (0–10 tiles), port, and PvP. Select a field, press Enter, type the full new value, and confirm with Enter.
- With the game closed, edit `keys` in that file to change gameplay bindings. For example, swap the values of `bag` and `craft`. Use lowercase letters or names such as `Left`, `Esc`, and `Enter`. Avoid duplicate bindings. Form navigation and mouse buttons are fixed.
- The catalog, sprites, survival rules, and world generation settings live in [assets](assets/). Rebuild after editing them. Existing worlds retain their original rules and generation parameters.
- At minimum zoom in very large windows, the synchronized area limit can leave empty margins. Exploration history and modifications grow with use. Saving large worlds can cause pauses.
- Discovery between physical machines and the experience in a real Kitty window still need manual verification. Loopback clients and pseudoterminal keyboard and mouse sequences have been tested.

See [DEVELOPMENT.md](DEVELOPMENT.md) for the architecture, content extension examples, and tests. The unchanged Spanish reference documents are in [es/](es/).
