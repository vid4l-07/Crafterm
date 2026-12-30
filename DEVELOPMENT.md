# Out of Bounds development

## Entry points

The `out-of-bounds` package contains a library and a binary, built in the same Cargo workspace. The library exports shared types, the content catalog, protocol, simulation, and graphics primitives. The binary contains command-line handling, the client, and the UI. This split lets tests exercise `Game` and `Server` without opening a terminal or duplicating rules.

To follow an action, start at [Play::key](src/client/play.rs), inspect [Action](src/protocol.rs), find its branch in [Game::act](src/server/actions.rs), and see how [View::update](src/server/view.rs) publishes the result. To change content, start in [assets](assets/).

| Path | Responsibility |
|---|---|
| `src/main.rs` | Signals, arguments, random seeds, world paths, startup |
| `src/shared.rs` | Coordinates, zones, terrain layers, name and text validation |
| `src/protocol.rs` | Message contract, limits, and `Wire` TCP transport |
| `src/content/mod.rs` | Catalog types, JSON loading, validation |
| `src/content/inventory.rs` | Stacks, slots, transfers, consumption, crafting |
| `src/world/mod.rs`, `config.rs` | Parameters, caches, seed and coordinate mixing |
| `src/world/surface.rs`, `cave.rs` | Surface and cave generation |
| `src/world/light.rs` | Visibility, light sources, attenuation, sky color |
| `src/server/mod.rs` | Live state, sessions, collisions, survival |
| `src/server/time.rs` | Solar clock, bed interactions, coordinated sleep |
| `src/server/actions.rs` | Movement, interactions, building, mining, inventory, production |
| `src/server/creatures.rs`, `combat.rs` | Spawning, decisions, paths, attacks, damage, death, projectiles |
| `src/server/network.rs`, `view.rs` | Fixed simulation loop, clients, discovery, per-observer deltas |
| `src/server/save.rs` | Save schema, validation, atomic writes |
| `src/client/mod.rs`, `menu.rs` | Settings, presentation loop, startup menus, forms |
| `src/client/link.rs`, `play.rs` | Local server thread, LAN discovery, events, client replica |
| `src/client/scene.rs`, `panels.rs` | Visible layers, HUD, inventory, map, chat, pause, death |
| `src/graphics/` | Pixels and labels in `frame.rs`, atlas in `sprites.rs`, coordinate transforms in `camera.rs`, ANSI output in `terminal.rs` |
| `tests/` | Survival and networking integration scenarios |
| `es/` | Preserved Spanish reference documents |

## Execution and authority

`main` registers SIGINT, SIGTERM, and SIGHUP with an atomic flag. `--server` starts an independent server. Without arguments, startup loads settings, enters the alternate screen, and opens the menu. Creating or loading a world builds `Options`, acquires the world lock, and starts the server. Single player uses `127.0.0.1:0`, letting the OS choose a port. Hosting listens on all IPv4 interfaces. In both cases, `Link::start` owns the server thread and connects the client through loopback. `Link::join` connects directly to another machine.

`--demo` enters `Play` directly with embedded defaults and `Link::demo`. It runs the same single-player loopback server with a new seed and `Options::path = None`. Without a path, the server skips directory and lock creation, loading, initial saving, autosaves, and final saving. Leaving the game stops the thread and exits the process.

### Server

One thread writes `Game`. The server uses nonblocking sockets and a periodic deadline based on `Instant`. Each step of `Server::run_loop`:

1. Handles UDP queries and accepts pending TCP connections.
2. Reads at most eight messages per connection. Actions require a valid handshake. Each action is checked against the result of earlier actions. Two players trying to take the same stack are processed sequentially.
3. Runs `Game::tick` unless single player is paused. Advances hunger, regeneration, and mining jobs. Checks caches, furnaces, and crops once per second. Updates creatures and projectiles.
4. Distributes chat and builds a view for each connection. Saves when the autosave interval expires and sleeps until the next step. If delayed, it avoids accumulating a burst of catch-up steps.
5. Saves when the shutdown flag is set. If the loop fails, it also attempts to save before returning the error.

The default period is 50 ms. Gameplay durations are converted to ticks. Dedicated servers advance time and production even without connected players. Disconnected characters do not take damage or lose food.

### Client

`client::run` reads terminal dimensions, reuses the framebuffer, drains pending events, and sleeps to limit FPS. `Play::frame` consumes messages, adjusts the requested rectangle, updates the camera, and processes keyboard and mouse input. It then draws the world, actors, HUD, and active panel. `Terminal::draw` sends only differences.

Kitty receives requests for key press, repeat, release, and alternate key symbols. When zoom is bound to `+`, `=` also works if unassigned. `Play::held` combines directions. Other terminals support individual steps, key repeat, and diagonal keys. World shortcuts come from `settings.json`. Panel navigation is defined in `panels.rs`.

**End-to-end example.** Pressing V with a torch selected makes the client calculate the target tile and send `Request::Act(Action::Place(pos))`. The session identifies the player. The server independently obtains the zone, position, selected index, and stack. `place` checks distance, occlusion, layer, occupancy, and materials. It consumes one item and inserts the block into `Save::changes`. The revision invalidates views. Each `View` calculates lighting and decides what its player can see. Clients apply the update and draw the tile under its new lighting.

## Space, generation, and persistence

`Pos` contains two `i32` values. X increases rightward; Y increases downward. `Location` combines a position with `Zone::Surface` or `Zone::Cave(entrance)`. Surface coordinates identify each entrance. Two caves can share interior coordinates without sharing objects. Interaction distances are Euclidean, and actions check the zone first.

`Tile` has `ground`, `floor`, and `object` layers. Dropped items are indexed separately in `Save::drops`. Players, creatures, and projectiles have their own locations. A torch on a wooden floor occupies `object`. Removing it leaves `floor` intact. The next mining operation removes that floor and reveals the base terrain. Water blocks movement unless covered by a floor.

### Surface

`World::tile` computes chunk keys with `div_euclid` and local indices with `rem_euclid`. With size 16, X = −1 belongs to chunk −1, column 15. Chunks materialize on demand. Once per second, `World::retain` keeps chunks within the configured distance of any surface player, and caves that remain occupied. Defaults are 16 tiles per side and a retention distance of 3 on each axis.

The generator mixes the seed, world coordinates, and a distinct constant per field. It interpolates value noise at two scales for elevation, moisture, and rivers. Low-elevation areas form lakes, while a band around an isoline forms rivers. Each biome has an elevation and moisture center. Selection uses the nearest center, with small perturbations at the boundaries. Resources use independent sampling, and `BTreeMap` keys give probabilities a stable order.

There is an intentional exception near `(0, 0)`: `surface::generate_tile` provides starting materials and a clear route to `(12, 0)`. Other entrances use `entrance_probability`. Changing chunk size preserves noise samples because evaluation uses world coordinates.

### Caves

`Cave::generate` derives a seed from the entrance, samples walls, keeps a bedrock boundary, and runs a cellular automaton with two buffers. Defaults are 63 × 63 cells, 46% initial walls, and five iterations. A cell becomes open when at least five cells in its 3 × 3 neighborhood, including itself, are open. The generator clears a central room, labels regions using four neighbors, fills small islands, and carves corridors to the remaining regions.

The exit is placed at the center. Ore is sampled in walls adjacent to walkable space. When crystal is enabled but sampling produces none, one vein is guaranteed. Enemies spawn during simulation according to the `cave` ground and lighting. Out-of-bounds tiles return bedrock. There is no continuous underground layer or generated loot chest.

### Saves

The `World` cache holds original terrain. `Game::tile` checks `Save::changes` first, and `edit` copies a generated tile on its first modification. Use `edit` when changing geometry to invalidate lighting. Saves omit untouched generated chunks.

Format 1 JSON contains `format`, `seed`, `tick`, `skipped_ticks`, `generation`, `rules`, `players`, `changes`, `drops`, and `mobs`. Coordinate maps serialize as lists of pairs through `save::spatial`. Each `Change` stores the complete tile and optionally a chest inventory, maturation tick, or smelting completion tick and output. Optional `known_as` records each player's last known appearance of a structure. It starts empty in older saves and is cleared when the block is dismantled. Player state includes zone, position, spawn point, last death, equipment, selection, health, food, and explored map.

Sessions, connections, chat, projectiles, and unfinished mining are transient. Encounters more than 40 tiles from all active players can disappear during the next spawn cycle. Their dropped items remain.

For persistent worlds, `Server::bind` holds a separate file lock throughout the session. `Save::store` writes a temporary file in the same directory, flushes the buffer, syncs the file, renames it, and syncs the directory. Incompatible versions and unknown catalog references are rejected. Before removing IDs or changing the schema, keep backups and add an explicit migration. Worlds store parameters but use the current executable's algorithms and catalog.

## Simulation

**Clock and beds.** `Game::clock` and `Game::phase` share solar time. They add an initial offset of 34% of a day and `Save::skipped_ticks` to `Save::tick`. The skipped offset defaults to zero in older saves. Simulation timers still use only `tick`. Between 18:00 and 06:00, `use_bed` marks a session as sleeping after checking range and sight. `check_sleep` verifies that the bed remains accessible and all living, connected surface players are asleep. It then adds the time until the next 08:00 to `skipped_ticks` and wakes them. After midnight, the day number stays unchanged. Sleep state is transient; messages use `Reply::Notice`. Clock changes travel with normal state updates.

- **Movement.** `walk` accepts components from −1 to 1 and rejects the zero vector. `can_step` checks the destination and both orthogonal neighbors for diagonal movement. Another step is allowed after `ceil(hz × distance / speed)` ticks. Rounding gives axial movement a small advantage.
- **Harvesting.** `start_work` resolves the uppermost layer and checks tool family and tier. Duration is `seconds / (1 + 0.8 × effective tier)`. Zero seconds marks a permanent structure. `finish_work` checks range, tool, and tile again. Materials enter the bag automatically when space permits. A running furnace is protected until it delivers its output.
- **Inventory.** `Stack` stores ID, quantity, and remaining uses. Indices 0–26 are the bag, 27 and 28 the helmet and chestplate, and 29–55 the open chest. `transfer` validates both destinations, including swaps. Quantity zero attempts a whole-stack transfer and leaves any overflow. An explicit quantity requires sufficient room.
- **Recipes.** `stations` finds nearby stations with line of sight. `craft` tests consumption and output on a copy of the bag. Only the complete transaction is committed. For furnaces, `consume` validates ingredients and fuel and returns output deferred in `Change::furnace`. The server also decides whether crops are ripe.
- **AI.** Species come from `mobs.json`. Weighted sampling filters by ground and darkness and reserves capacity for hostiles. Each creature has movement and attack deadlines. Animals wander and flee after damage. Hostiles patrol, detect players by distance, and find paths to them. They try a direct visible step, falling back to breadth-first search bounded to about 180 positions. Decisions occur when movement deadlines expire.
- **Combat.** `hit` checks range, visibility, and cooldown. Bows consume arrows, and `fly` visits trajectory tiles while checking collisions during flight. Hostile archers also create projectiles. `damage` applies percentage armor reduction capped at 85%. Starvation ignores armor. Death empties all slots onto the ground, and `Respawn` finds a free tile near the spawn point.

## Pixels, lighting, and visibility

`Frame` stores row-major RGB pixels and independent text labels. W columns and H terminal rows produce W × 2H pixels. `Frame::pixel` and `rect` clip writes. `text` uses cell coordinates. The camera keeps a logical center within the player's allowed dead zone. `Camera::screen` returns a sprite corner; `world` performs the inverse using Euclidean division. The client excludes the six HUD rows and the minimap before converting mouse coordinates with `world(column, row * 2)`.

The atlas is parsed once. Sizes 2 and 4 use averaged downsampled variants with coverage-based alpha; other sizes sample the original. The backend compares composed cells against the previous screen, moves the cursor to changes, and writes `▀` with foreground RGB for the upper pixel and background RGB for the lower one. Output is grouped in a synchronized update. The terminal guard restores keyboard, mouse, cursor, colors, line wrapping, alternate screen, and input mode when it goes out of scope.

Light and visible information are separate decisions:

1. The server interpolates the surface sky from the day fraction. Initial phase is 0.34. Caves use fixed ambient light `[35,38,53]`. `Game::sources` collects personal light and nearby structure lights, including sources outside the view whose radius reaches inside it.
2. `lighting` sums channels with saturation. For normalized distance `t` from 0 to 1, attenuation is `1 − t²(3 − 2t)`. `visible` casts rays between tile centers along grid crossings. The first wall receives light and stops the ray. A corner with two opaque neighbors also blocks it.
3. `View::terrain` requires enough light and sight from the player or a torch. Blocks with `grants_vision: true` in `assets/blocks.json` mark tiles reached by their rays in `LitCell::in_sight`, even in full daylight. This property belongs to `Block`, outside saved personal light parameters. Without sufficient visibility, resources, dropped items, and interactions are hidden. Cave ore appears as ordinary rock, and unknown closed doors as walls. Blocks with `structure: true` retain, per player, their last appearance when placed, used, or directly observed. This memory does not grant station access or reveal hidden door state changes. Basic geometry remains visible. `Data::blocks_sight` checks `opaque` for permanent barriers and `opaque_in_caves` for ore embedded in cave walls. `solid` independently controls movement and projectile collisions. The server filters creatures, players, drops, and projectiles before serialization. Only visible terrain enters the personal map.
4. `Scene` can reuse results when zone, position, nearby players, revision, and ambient light are unchanged. The client composites layers, and `Frame::shade` interpolates neighboring samples per pixel without blending through walls. Visual rendering never grants interaction permission.

## Networking

Gameplay uses TCP. Each frame has a four-byte unsigned big-endian length followed by exactly that many UTF-8 JSON bytes. Serde uses externally tagged enums. A movement command is `{"Act":{"Move":[1,0]}}`. Requests are limited to 2048 bytes; replies to 2 MiB. `Wire` retains partial reads and writes and caps the outgoing queue at 6 MiB.

- The first message is `Request::Hello { version, name, password }`. Clients have ten seconds to identify themselves. The server replies with `Welcome(1)` or `Error`, closing on failure. After the shared-password handshake, a connection may send only `Act`.
- `Action::View` requests half-extents in tiles, clamped to 64 in X, 48 in Y, and the `vision` rule. The first `State` includes rectangle tiles, inventory, status, and visible actors. Later updates send only changed tiles. `bounds` lets clients discard tiles outside the area. Zone changes clear the replica. Inventories and actor lists are replaced in full when changed. `close_chest` distinguishes closing a chest from leaving its prior state unchanged.
- `Map` queries only explored terrain in the current zone, within a square of radius 60 around a movable center. Queries are coalesced to at most ten per second. Chat accepts up to 240 bytes without control characters and requires half a second between messages. `Notice` carries recoverable notifications.
- IPv4 discovery sends `OUT_OF_BOUNDS/1` every three seconds to broadcast and loopback UDP port 42618. The server replies to the sender with a JSON tuple such as `["Valley",42617,true]`. The last field indicates password protection. If the discovery port is occupied, manual TCP connection remains available.
- Disconnecting removes the session but preserves the character. Reconnecting delivers a fresh initial view. Identity is name-based. Passwords travel in plaintext, and discovery is unauthenticated. Internet deployment would require protected transport, version and capability negotiation, verifiable identities, abuse controls, and a review of untrusted peer data handling.

## Configuration and extension examples

JSON files and the atlas in `assets/` are embedded with `include_str!`. Rebuild after changes and keep server and clients on the same catalog. `settings.json` is the editable local copy of `assets/settings.json`. `world.json` and `rules.json` provide defaults for new worlds. Rule durations use seconds, distances use tiles, and speeds use tiles per second. Check ranges in `Rules::validate` and `WorldConfig::validate`.

The following examples are optional extensions. Add entries to the root object of keyed files and append elements to the list in `recipes.json`. Use stable IDs and a matching sprite ID for every visible element.

### Item and sprite

Add a fruit to `items.json`, then add `["plum", 2]` to the berry bush's `drops` in `blocks.json` so players can obtain it:

```json
{"plum":{"name":"Plum","food":12,"stack":16}}
```

In `sprites.txt`, add a header and eight ASCII rows of eight symbols. Dots are transparent. Define the global palette with `palette key=RRGGBB`; headers can override local colors. Blank lines and lines starting with a semicolon are ignored.

```text
plum u=bd64ad q=703976
.....G..
....GM..
...MM...
..XuuX..
.XWuuqX.
.XuuqqX.
..XqqX..
...XX...
```

### Block and light source

Add a lamp to `blocks.json`. Its behavior comes from block properties:

```json
{"lamp":{"name":"Cool lamp","seconds":0.5,"drops":[["lamp",1]],"light":{"radius":6.0,"intensity":1.1,"color":[98,188,255]}}}
```

Add `"lamp":{"name":"Cool lamp","place":"lamp"}` to items, and `lamp @torch F=cceeff Y=5cc9ff O=3199ff` at the end of the atlas. `@torch` reuses a previously defined pattern. One possible recipe is `{"out":["lamp",1],"cost":[["torch",1],["crystal",1]]}`. For a wall, set `solid: true` and `opaque: true` in its JSON definition. A fence needs only `solid`. Use a positive harvesting duration to allow dismantling.

### Tool, weapon, and recipe

Add these two entries to `items.json` without changing combat or mining:

```json
{
  "alloy_pick":{"name":"Tempered pickaxe","stack":1,"durability":170,"tool":"pick","tier":3,"damage":5},
  "alloy_sword":{"name":"Tempered saber","stack":1,"durability":130,"tool":"sword","tier":3,"damage":15,"range":1,"cooldown":0.42}
}
```

Reuse iron tool shapes in the atlas:

```text
alloy_pick @iron_pick l=fffccc i=f0bb63 o=915547
alloy_sword @iron_sword l=fffccc i=f0bb63 o=915547
```

Append these recipes to the existing array. Omitting `station` allows crafting by hand. Recipe indices travel over the network, so clients must share the same list order.

```json
[
  {"out":["alloy_pick",1],"cost":[["iron",3],["wood",1]],"station":"bench"},
  {"out":["alloy_sword",1],"cost":[["iron",2],["coal",1]],"station":"bench"}
]
```

### Enemy and biome

Add this entry to `mobs.json` and define `mire @slime` after the original sprite. `chance` is a relative weight among eligible species. `night` requires darkness. Hostiles with range greater than one use projectiles.

```json
{"mire":{"name":"Peat slime","hostile":true,"grounds":["forest","bog"],"night":true,"chance":1.5,"hp":18,"damage":6,"range":1,"speed":1.8,"drops":[["seed",2]]}}
```

To add a bog, append an entry to `biomes` in `world.json`. `objects` values are absolute probabilities and must sum to at most one.

```json
{"ground":"bog","height":0.32,"moisture":0.89,"objects":{"tree":0.08,"bush":0.06,"grass_tuft":0.18}}
```

Add `bog @forest g=426453 u=688154 z=34504a` to the atlas and a `"bog" => [66,100,83],` branch to `client::scene::landscape` for the map. Test in a new world. Ground types other than water follow normal movement rules.

### Functional object

A smoker that unlocks an immediate recipe can use existing station behavior. Add `"smoker":{"name":"Smoker","solid":true,"seconds":1.3,"drops":[["smoker",1]]}` to `blocks.json`, `"smoker":{"name":"Smoker","place":"smoker"}` to `items.json`, and `smoker @furnace` to the atlas. Add recipes to build it with wood and stone and to cook meat with `"station":"smoker"`. `stations` recognizes IDs referenced by recipes.

F interaction searches for the station in the recipes, so this example works without a new Rust branch. For delayed production, define the job in `Change`, consume inputs in `craft`, and process completion in `production`. Decide what happens when the block is dismantled, inventory is emptied, or the game is reloaded mid-job.

### New mechanic

To add damage from standing on a campfire, find the living-player loop in `Game::tick`. Once per second, before `finish_work`, read `let loc = self.player(n).loc` and call `self.damage(n, 3, false)` if `self.tile(loc).object.as_deref() == Some("fire")`. Move damage and interval values into `Rules` if they should be configurable. Reuse existing damage handling to preserve armor, death, and dropped-item behavior. Test with and without armor, after leaving the fire, and on death. When extending persisted rules, decide whether older saves receive defaults or need migration.

### New protocol message

To measure latency, add `Ping(u64)` to `Action` and `Pong(u64)` to `Reply`. Handle the former in `Peer::receive` alongside `Chat`, replying through the same `Wire`. On the client, store a local timestamp for each identifier, process `Pong` in `Play::frame`, and discard unsolicited identifiers. Limit frequency, update `VERSION` for breaking changes, and add a round trip to `tests/network.rs`. Client time never affects combat deadlines.

## Dependencies and checks

- `serde` derives shared-type conversions and avoids duplicate encoders.
- `serde_json` makes data, saves, and network frames inspectable and editable in one format.
- `crossterm`, with the `events` feature, manages raw mode, mouse and keyboard events, and terminal sequences. Differential rendering and sprites are implemented in the project.
- `signal-hook` requests clean shutdown through a flag rather than saving inside a signal handler.

No graphics engine or async runtime is needed. Networking, threads, deadlines, locks, and file writes use the standard library.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --workspace
```

Network tests need permission to open loopback sockets and access UDP port 42618. `cargo test --lib` works without networking. `cargo test --test survival` covers actions and persistence. `cargo test --test network` covers concurrent sessions, handshakes, discovery, deltas, pause behavior, and invalid input rejection.

**Limitations and further checks.** In large worlds, explored maps, changes, and dropped items stay in RAM. Change revisions are global, and built light sources are found by scanning modifications. Measure costs before adding a spatial light index or region-based persistence. Creature pathfinding has a fixed budget and can fail in long mazes. Sky transitions change many colors and increase traffic when zoomed out. There are no automatic save migrations. Sustained load, readability with different Kitty fonts, and UDP advertisements between physical machines still need testing.
