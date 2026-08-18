# Yew PWA Development Rules

This is a proposed replacement for `AGENTS.md`. It is not active until it is reviewed and renamed.

## Project Context

- This repository is a reusable template for small personal progressive web apps.
- The application is a client-side Yew app compiled to WebAssembly with `wasm-pack`.
- GitHub Pages serves the generated `docs` directory.
- Development happens in the root source files. Files under `docs` are generated deployment output.
- Prefer a small, understandable application over speculative architecture.

## Working Agreement

- Make only changes required by the current task.
- Preserve unrelated user changes in a dirty working tree.
- Explain any new dependency before adding it.
- Do not edit generated files in `pkg` or `docs` manually.
- Update source files, then regenerate deployment output with `build_and_sync.bat`.
- Keep app URLs relative so deployments work below a GitHub Pages repository path.

## Rust Design

- Prefer clear, explicit Rust over clever or heavily abstract code.
- Keep each function focused on one coherent task.
- Prefer guard clauses, early returns, and `?` over deep nesting.
- Use descriptive domain names and avoid vague names such as `data`, `manager`, or `helper`.
- Use structs and enums when they make domain states and invariants clearer.
- Prefer concrete types until multiple real implementations justify a trait or generic abstraction.
- Do not add wrappers, factories, registries, or architectural layers without a current need.
- Keep ownership straightforward; inexpensive clones are acceptable when they materially improve clarity.
- Keep mutation local and avoid shared mutable state unless the UI genuinely requires it.
- Do not use `unwrap()` or `expect()` in production paths unless the invariant is guaranteed and explained.
- Propagate failures that callers should handle and do not silently discard errors.
- Do not introduce `unsafe` unless the task cannot reasonably be completed with safe Rust.

## Yew and Browser Code

- Keep components focused on one screen, region, or interaction.
- Keep business rules in ordinary Rust functions where they can be tested without rendering the UI.
- Use Yew state only for values that affect rendering or interaction.
- Keep browser APIs and JavaScript interop at clear boundaries.
- Prefer semantic HTML and accessible controls with labels, keyboard behavior, and visible focus states.
- Treat browser storage formats as persistent schemas; version or migrate them when their shape changes.
- Handle unavailable, malformed, or outdated stored values without panicking.

## Sass and Styling

- Write source styles in `static/style.scss`; do not edit generated CSS directly.
- Organize Sass by component or visible page region.
- Use nesting when selectors share a real structural relationship.
- Keep nesting shallow, normally no more than three selector levels.
- Do not reproduce the entire DOM tree in nested selectors.
- Keep state selectors such as `:hover`, `:focus-visible`, and modifier classes beside their component.
- Extract repeated colors, spacing, and sizing into clearly named Sass variables when repetition is established.
- Prefer reusable classes over element IDs and overly specific selectors.
- Ensure layouts remain usable on narrow mobile screens and with larger text.

## PWA and GitHub Pages

- Keep links, imports, icons, and manifest paths relative unless an absolute external URL is required.
- Treat `docs` as generated deployment output and the root files as the source of truth.
- Do not add a service worker casually; offline caching requires an explicit cache-update strategy.
- When offline support is enabled, test first load, refresh, upgrade, and offline fallback behavior.
- Do not cache non-GET requests or development-tool requests.
- Update app title, manifest identity, theme colors, icons, and Cargo metadata when creating a new app.

## Dependencies and Files

- Prefer the standard library and existing dependencies when they solve the problem clearly.
- Add crates only when current functionality needs them.
- Keep `Cargo.toml` descriptions and package metadata accurate.
- Keep source files separate from generated WebAssembly, JavaScript, CSS, and deployment artifacts.
- Do not commit local certificates, private keys, editor state, or machine-specific configuration.

## Validation

- Run `cargo fmt --check` after changing Rust code.
- Run `cargo check` for fast type-checking feedback.
- Run `cargo test` after changing behavior.
- Run `cargo clippy --all-targets --all-features` before completing substantial Rust changes.
- Run `wasm-pack build --target web` when changes can affect the browser build.
- Run `build_and_sync.bat` before committing a deployment update.
- Report commands that were not run and any remaining risks.

## Completion Review

- Confirm the main execution path remains easy to follow.
- Remove unused dependencies, wrappers, clones, and stale template references introduced or exposed by the change.
- Confirm generated deployment files match their root source files.
- Summarize changed files, important decisions, validation results, and remaining work.
