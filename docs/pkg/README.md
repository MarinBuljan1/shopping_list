# Shopping List

A lightweight mobile shopping list built with Rust and Yew, with generated deployment files hosted from `docs` on GitHub Pages.

## Features

- Maintain a reusable, custom-ordered catalog of shopping items.
- Group items under collapsible shop or aisle headings, with up to three levels.
- Drag headings left/right in Plan to nest them; drag up/down to reorder visible rows.
- Select items and see the Shop tab update immediately in the same order.
- Add a temporary note for a specific shopping trip.
- Read existing notes automatically in Shop and compact purchased items as you tick them.
- Mark purchases and adjust expiry dates with a vertical swipe.
- Finish a shop while retaining anything that was not purchased.
- Track purchased items by expiry urgency and undo accidental removal.
- Persist all list data locally in the browser without an account or server.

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
node --test tests/storage_lock.test.mjs
cargo clippy --all-targets --all-features
wasm-pack build --target web
```

Run `build_and_sync.bat` before committing deployment output.

## Generated Files

Never edit `pkg` or `docs` manually. Make changes to the root source files and regenerate them. The root `pkg` directory is ignored; the generated `docs` directory is committed for GitHub Pages.

Offline caching is intentionally not included. Shopping data remains local to the browser and device where it was entered.

## Saved Data and Multiple Tabs

Only one tab edits the list at a time. Other tabs wait until that editor closes,
then acquire editing access and load the latest saved list. This uses the browser's
Web Locks API and requires HTTPS (as on GitHub Pages) or localhost. If safe editing
access is unavailable, the app blocks editing rather than risk concurrent writes.
Close any tabs running an older app version before using the updated app; older
versions do not participate in this coordination.

If saved data cannot be read, or its schema version is unsupported, the app pauses
editing and leaves the stored value untouched. **Try again** retries loading; it
does not clear or replace the saved list. An empty list is created only when no
stored value exists. The storage key is unchanged. Version 1 lists migrate to
version 2 with all existing headings at the top level and expanded. Version 2
stores heading levels and separate Plan/Shop collapse preferences.

Heading handles also support the arrow keys: left/right changes nesting and
up/down moves between visible rows, skipping folded contents. Expanded headings
move as individual rows; collapsed headings carry their section so its hidden
contents stay together. Deleting a heading retains its items and promotes its
subheadings. Adding or moving a row into a collapsed Plan section leaves that
section closed and reveals only the new or moved row. Toggling the containing
heading restores normal visibility for its contents. These visibility exceptions
last for the current session and are not saved. Shop collapse settings are
unaffected. Notes can be opened or closed independently in Shop; ticking a purchase
hides its note and date controls, and unticking restores the full row.

The mobile viewport requests a fixed scale, and touch gestures allow scrolling
without page zoom. Inputs use at least 16px text to avoid focus zoom. Browser or
accessibility settings may override page zoom restrictions.
