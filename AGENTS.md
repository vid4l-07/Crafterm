# Repository Guidelines

## Project Structure & Module Organization

Out of Bounds is a Rust 2024 survival game for Linux terminals. The Cargo package provides a library and a binary. Start with `src/main.rs` for startup and `DEVELOPMENT.md` for a walkthrough of a player action.

- `src/client/` handles input, menus, and the HUD. `src/graphics/` handles sprites, the camera, and terminal output.
- `src/server/` validates actions, runs the simulation, and saves worlds. Single-player and LAN games use the same server. Keep gameplay decisions there.
- `src/world/` generates terrain and caves and computes lighting. `src/content/` manages the catalog and inventory.
- `src/shared.rs` defines common types. `src/protocol.rs` defines network messages and framing.

## Build, Test, and Development Commands

Run these commands from the repository root.

- `cargo run --release` opens the main menu. Use Kitty at 64 × 24 cells or larger.
- `cargo run --release -- --demo` starts a temporary world without reading or writing saves or settings.
- `cargo build --release --workspace` builds the optimized executable.
- `cargo fmt --all -- --check` checks formatting.
- `cargo clippy --workspace --all-targets -- -D warnings` treats lint warnings as errors.
- `cargo test --workspace` runs the full suite.

## Coding Style & Naming Conventions

Use four-space indentation and rustfmt. Write identifiers, comments, and player-facing text in English. Use `snake_case` for functions and modules, `UpperCamelCase` for types, and `SCREAMING_SNAKE_CASE` for constants.

Keep JSON content IDs stable across saves. Match visible IDs to entries in `assets/sprites.txt`. Rebuild after editing embedded assets. Change defaults in `assets/settings.json` and keep local `settings.json` and `saves/` out of Git.

## Testing Guidelines

Use Rust's built-in `#[test]` harness. Place unit tests alongside their modules and name them after observable behavior, such as `crops_grow_after_reload_and_feed_the_player`. Cover regressions with a focused test.

Run `cargo test --test survival` for gameplay and persistence. Use `cargo test --test network` for multiplayer. Network tests need loopback sockets and UDP port 42618.

## Commit & Pull Request Guidelines

Recent commits use short, imperative English subjects, often prefixed with `feat:`, `change:`, or `style:`. Keep each commit focused.

Describe the behavior change and checks run. Link relevant issues, flag save or protocol incompatibilities, and include a terminal screenshot with dimensions for visual changes.
