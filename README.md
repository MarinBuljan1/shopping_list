# Yew PWA Template

Reusable Windows-based starter for small Yew progressive web apps hosted from the `docs` directory on GitHub Pages.

## Project Layout

- `src` contains the Rust/Yew application.
- `static/style.scss` is the Sass source.
- `pkg` is local generated `wasm-pack` output and must not be edited or committed.
- `docs` is generated GitHub Pages output and must not be edited manually.
- `watch.bat` builds, synchronizes, watches, and serves `docs` locally.

Serving `docs` locally does not add `/docs` to the browser URL. The directory is treated as the web server root, matching how GitHub Pages serves it.

## Prerequisites

- Rust and Cargo
- `wasm-pack`
- `cargo-watch`
- Node.js
- Sass
- BrowserSync

## Development

Run `watch.bat`. It performs an initial Sass and WebAssembly build, synchronizes `docs`, starts file watchers, and serves the generated site with live reload.

## Validation

Run these checks before considering application changes complete:

```text
cargo fmt --check
cargo check
cargo test
cargo clippy --all-targets --all-features
wasm-pack build --target web
```

Run `build_and_sync.bat` before committing deployment output.

## Generated Files

Never edit `pkg` or `docs` manually. Make changes to the root source files and regenerate them. The root `pkg` directory is ignored; the generated `docs` directory is committed for GitHub Pages.

Offline caching is not included in the base template. Add a service worker only when an app has a defined cache-update and offline-fallback strategy.
