# Bevy Game

This repository is a standalone Rust 2024 game, package `bevy_game`. Run commands from the repository root. See `README.md` for setup. Do not rely on files, tools, or Cargo configuration in a parent project.

## Game

- Keep Bevy's default features disabled. Add only features the scene needs; avoid extra assets, shadows, or render passes unless requested.
- Keep the browser build WebGPU-only. `Trunk.toml` checks for an adapter before downloading WASM. Preserve the unsupported-browser message.
- Fill the viewport at 1× CSS resolution. Keep the cube framed along the shorter axis in portrait and landscape.
- Use Bevy's frame delta for motion. A zero delta must not move the scene.

## Checks

- Test systems in `src/tests.rs` with a headless `App` and explicit time steps. Use `tests/browser.mjs` for rendering, resizing, loading, and WebGPU errors.
- Run `cargo fmt --all --check`, `npm run clippy`, and `cargo test --locked` for Rust changes. Run `npm run check` for a full release and browser check.
- Preserve the 3.5 MiB gzip WASM limit and the 60 FPS / 20 ms p95 desktop target. Investigate regressions rather than weakening checks.
- Never commit `dist/`, `node_modules/`, or `target/`. Maintain `Cargo.lock` and `package-lock.json` through Cargo and npm.
