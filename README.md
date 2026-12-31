# Bevy Game

A small 3D game prototype built with Bevy 0.20.1.
## Run locally

Run commands from the repository root. The browser build uses Rust 1.100.1, the `wasm32-unknown-unknown` target, and Trunk 0.22.3.

On macOS with Homebrew:

```sh
brew install rustup trunk
export PATH="$(brew --prefix rustup)/bin:$PATH"
export RUSTUP_TOOLCHAIN=1.100.1
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy --target wasm32-unknown-unknown
```

Keep the two `export` lines in your shell setup if Homebrew's standalone Rust installation would otherwise take precedence.

```sh
trunk serve          # http://127.0.0.1:8080/
```

Use a WebGPU-capable browser on localhost or HTTPS. If no adapter is available, the page displays an explanation before downloading the game. There is no WebGL fallback.

For a native run on macOS, use `cargo run --locked` instead.

## Checks

The full suite also requires Node.js 22 or newer, npm, and Google Chrome with working WebGPU.

```sh
npm ci               # install test dependencies
npm run check        # format, lint, test, build, and run browser checks
```

| Command | What it checks |
| --- | --- |
| `npm run clippy` | Native targets and WASM, treating warnings as errors |
| `cargo test --locked` | Headless scene setup, smooth WASD steering and facing, acceleration and braking, movement animation, ball pickup and throwing, edge sliding, and camera framing |
| `npm run test:browser` | Rendering the studio backdrop, checker platform, charcoal base, LED, and tabby; keyboard movement, edge sliding, resizing, WebGPU errors, WASM size, and frame timing |

`npm run check` builds into `target/web-check/`, separate from the dev server. The browser test serves that build at `/bevy_game/` on a temporary local port to verify relative asset paths. To test a release in `dist/`, run `DIST_DIR=dist npm run test:browser`.

## Release

```sh
trunk build --release --locked
```

Serve the contents of `dist/` together. Trunk uses hashed filenames and relative URLs so the game can run under a path prefix. The release profile uses size optimization, fat LTO, symbol stripping, and `wasm-opt -Oz`.

- **Download:** the browser test enforces a 3.5 MiB limit on gzipped WASM.
- **Rendering:** the canvas uses one render pixel per CSS pixel, independent of display density.
- **Performance:** target 60 FPS and a p95 frame-submission interval of 20 ms or less in desktop Chrome. To allow for headless scheduling noise, the test fails below 30 FPS or above 50 ms p95. Mobile-sized tests emulate a viewport, not phone hardware.
