# Shopping List

A lightweight mobile shopping list built with Rust and Yew, with optional Google Sheets sharing and generated deployment files hosted from `docs` on GitHub Pages.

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
- Use the list locally without an account, or create a private Google Sheet and share an invitation with another person.
- Join a shared list without Google sign-in; sync edits, purchases, notes, ordering, and expiry records.

## Project Layout

- `src` contains the Rust/Yew application.
- `static/style.scss` is the Sass source.
- `pkg` is local generated `wasm-pack` output and must not be edited or committed.
- `docs` is generated GitHub Pages output and must not be edited manually.
- `watch.bat` builds, synchronizes, watches, and serves `docs` locally.
- `src/sharing` contains the browser sharing protocol, setup, and sync code.
- `apps_script` contains the Google service and cross-origin messaging bridge.
- `scripts/build_sharing_service.mjs` bundles the shared codec and service into generated `assets/sharing-service.gs`.
- `scripts/package_sharing_modules.mjs` copies the sharing client's transitive imports into the generated Wasm package and verifies that they resolve.
- `assets/google-client.json` contains only the public OAuth client ID; it starts empty until Google is configured.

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
node --test
cargo clippy --all-targets --all-features
wasm-pack build --target web
```

Run `build_and_sync.bat` before committing deployment output.

## Generated Files

Never edit `pkg` or `docs` manually. Make changes to the root source files and regenerate them. The root `pkg` directory is ignored; the generated `docs` directory is committed for GitHub Pages.

Offline caching is intentionally not included. Local data remains in this browser. When connected to a shared list, the app also syncs through the creator's Google Apps Script service to their private Sheet. While an already-loaded app is offline, edits remain local and are retried when the connection returns; first loading the app still requires a network connection.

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
version 3 with all existing headings at the top level and expanded. Version 2
lists retain their nesting and collapse settings. Version 3 additionally stores
the shared invitation and last acknowledged snapshot in the same localStorage
value as local edits, so a reload preserves pending work and its sync baseline.
The network/table format remains version 1, using a version 2 list snapshot that
excludes local sharing credentials and device-only UI preferences.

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

## Google Sharing Setup

The app code is ready for Google setup, but **creating shared lists requires a
public Google OAuth web client ID**. The checked-in configuration deliberately
contains an empty ID. Joining a working invitation needs no OAuth client ID or
Google sign-in. No Google client secret or service-account key belongs in this
repository, generated files, or browser storage.

### Configure the app once

1. Open the [Google Cloud console](https://console.cloud.google.com/). Select an
   existing project you own or create one for this app.
2. In **APIs & Services → Library**, enable **Google Sheets API** and
   **Google Apps Script API**.
3. In **Google Auth platform**, configure the app's branding, contact email, and
   external audience. For testing, add the Google accounts that will **create**
   shared lists as test users. People joining by invitation do not authorize
   Google and do not need to be OAuth test users.
4. Configure these requested scopes in Data Access:
   - `https://www.googleapis.com/auth/spreadsheets`
   - `https://www.googleapis.com/auth/script.projects`
   - `https://www.googleapis.com/auth/script.deployments`
5. In **Clients**, create or open an OAuth client of type **Web application**.
   Its **Authorized JavaScript origins** must include the exact app origins,
   without repository paths, for example:
   - `https://marinbuljan1.github.io`
   - `http://localhost:3000` for local testing; use the actual BrowserSync port.
   `127.0.0.1` is a different origin and must be registered separately if used.
6. Copy the **Client ID**, ending in `.apps.googleusercontent.com`, into
   `assets/google-client.json` under `client_id`. This ID is public and may be
   committed. Do not copy the client secret.
7. Run `build_and_sync.bat` and deploy the generated `docs` files normally.

For public distribution, complete the Google consent-screen publishing and
verification requirements for the requested scopes before allowing people
outside the project's test users to create lists. Google account or Workspace
policies can prohibit anonymous Apps Script deployments; the app reports that
failure and leaves the existing local list untouched.

Google references: [browser authorization](https://developers.google.com/identity/oauth2/web/guides/use-token-model),
[Apps Script API access](https://developers.google.com/apps-script/api/how-tos/enable),
[web-app execution permissions](https://developers.google.com/apps-script/manifest/web-app-api-executable).

### Create a shared list

1. Use the published HTTPS app address for real sharing. A list created from
   localhost is tied to that origin and its invite will point to localhost.
2. Click the share icon beside **Plan**, then **Create shared list**. This starts
   preparing Google sign-in. When ready, tap **Sign in with Google** to create a
   new Sheet using the current app list. The popup opens directly from that tap
   so mobile browsers can preserve user activation.
3. Choose the Google account that will own the Sheet and sharing service, and
   approve the requested permissions. The app attempts setup immediately.
4. If Google reports that account API access is restricted, the dialog links to
   [Apps Script settings](https://script.google.com/home/usersettings). Turn on
   **Google Apps Script API**, return to the app, and choose **Try again**.
   Other Google Cloud API/permission failures are reported separately.
5. The app creates the Sheet, installs the service with a hashed invitation
   credential, deploys it to run as its creator with `ANYONE_ANONYMOUS` access,
   and automatically connects and uploads the current list. The Sheet stays private.
6. If the deployed service needs owner approval, the dialog shows approval links.
   Open Google approval using the same account. If needed, open the script editor,
   select **authorizeSharing**, click **Run**, and approve access. Google may
   require this additional consent; it cannot be bypassed. Return and choose
   **Try again**. A connection timeout also offers these steps alongside a
   reminder to check connectivity.
7. Once connected, the app shows an invitation link. **Copy invitation** lets
   another person join without signing into Google.

Setup progress is saved on this device after each completed Google API step.
**Try again** resumes the same new Sheet and script. If an unfinished setup
uses an older service build, retry installs and deploys the updated service
without creating another Sheet or script project. A legacy unfinished import
or empty-list setup is replaced with a new setup so Create always uses app data
and a new Sheet. **Back** returns to the start page and clears unfinished setup; this keeps
any Google files already created in the owner's account.
Google access tokens are held only in memory during setup and are never sent
through invitations, saved to localStorage, or written into the deployed service.

### Join, edit, and recover

- Open the invitation link or click the share icon and **Join shared list**.
  Paste the app invitation link and click **Join shared list**.
  Joining replaces local app data with the Sheet data and saves a local backup.
  A Google Sheet URL/ID alone cannot join: the app invitation includes the service
  endpoint and access credential.
- Invitations contain the service address and a random access credential. Anyone
  holding one can edit through the app. Share it only with intended participants.
  The credential stays in the link fragment, then is removed from browser history
  once staged; requests send it only to the verified Google message bridge.
- **Open Google Sheet** opens the actual file. An app invitation does not grant
  Google file permissions; opening the Sheet itself can require Google sign-in
  and a separate file-sharing invitation.
- The app debounces edits and checks for remote changes about every 15 seconds
  while visible, and when brought back into focus. **Sync now** checks sooner.
  After the first confirmed snapshot, checks send its revision. An unchanged
  Sheet returns a compact response without the list; changed Sheets return the
  full list. Pending local edits still upload the full merged snapshot. Revisions
  are cached for the current session; reopening performs one full read. A change
  of day refreshes default expiry dates even if the cells have not changed.
  The service still reads and validates the Sheet on each check to detect manual
  edits; this reduces transferred data, not the number of Google executions.
  A compact status beside the Plan share icon shows **Syncing**, **Up to date**,
  or **Changes waiting to sync**. It also reports offline, paused, and conflicting
  states. Known offline periods pause requests; reconnecting triggers another check.
  Different items and different fields can merge; conflicting edits or a removal
  overlapping an edit pause sync and offer **Keep Sheet copy** / **Keep app copy**.
- Before replacing local data, the previous local value is saved under
  `shopping-list-before-sharing` for recovery. Disconnecting keeps the current
  list and does not change the shared Sheet. The sharing dialog uses separate
  Start, Create, and Join pages; **Back** resets the unfinished flow without
  deleting files already created in Google.
- Explicit Sheet replacements create a timestamped **Shopping backup …** tab
  before writing. Ordinary autosaves do not create a backup tab on every edit.
  Google version history remains available for manual Sheet recovery.
- Existing local lists migrate automatically. New browser-created records use
  random 52-bit IDs so independently added records do not reuse a shared counter.
  Collapse settings and temporary Plan reveals remain local to each device.

### Update an existing sharing service

New shared lists install the current service automatically. Unfinished setup
also upgrades on retry. An already connected list uses the version deployed in
its owner's Google account; publishing the website does not change that version.
Older services remain compatible but return the full list on each check.

To update an existing list without changing its Sheet or invitation:

1. Open the share icon beside **Plan**, expand **More options**, and choose
   **Update shared list**.
2. For an older list, open the linked Google Apps Script dashboard using the
   account that created it. Open the matching **Shopping list sharing** project
   and paste its editor address into **Apps Script project link**. If several
   projects have that name, its `spreadsheet_id` in the first line of **Code.gs**
   must match the Sheet ID shown by **Open Google Sheet**. No code edits are needed.
3. Tap **Sign in with Google and update**, select the owning account, and approve
   access. Sign-in is opened directly from the tap for mobile browser support.
4. The app validates the project against the connected Sheet, invitation hash,
   app origin, and existing deployment. It saves a backup version, replaces the
   app service code, and updates that same deployment URL. The Sheet, manifest,
   unrelated script files, and invitation links are preserved.
5. Choose **Done**. Sync resumes through a fresh connection to the same URL.

The project link is remembered on this device after validation, so future
updates prefill it. New lists remember their project automatically during
creation. Clearing browser storage or switching devices can require entering
it again. OAuth tokens are kept only in memory and never stored with the link.

If access is denied or an update fails, the dialog shows the reason and allows
another attempt. Until the final deployment update, the existing version stays
live; a failed request at that final step may already have taken effect, and
retrying validates and updates the same deployment again. No Sheet is created
or initialized by this flow. A backup version is kept in Apps Script's version
history. Concurrent draft/deployment changes detected during the update pause
it for retry; the Google API cannot make all these separate steps transactional.

Google documents updating an existing deployment in its
[deployment guide](https://developers.google.com/apps-script/concepts/deployments).

### Editing the Sheet directly

The **Shopping List** tab has a format marker in row 1 and column headers in row 2.
Keep both rows intact. Row types are **Heading**, **Item**, and **Expiry**. Heading
levels are **1–3**, checkbox fields are **TRUE/FALSE**, and expiry dates use
**YYYY-MM-DD**. Notes support plain text and line breaks. IDs are stored as decimal
text to avoid spreadsheet numeric rounding. Keep existing IDs; manually added
rows need unused positive integer IDs. Reorder whole rows to change
the list order. The app generates IDs when records are added through the app.

Malformed rows, formulas, duplicate IDs, renamed columns, and unsupported formats
pause synchronization rather than replacing the valid local list. To repair an
uninitialized or incompatible table, its owner can explicitly reconnect using
app data; initialization backs up the existing app-owned tab first. Import mode
does not interpret arbitrary unrelated spreadsheet columns as shopping data.

App-to-app writes are serialized by a script lock and require the current Sheet
revision. Direct Google Sheets edits do not participate in that script lock:
avoid editing the same cells at the exact moment another device is saving. This
integration uses Sheets, not a transactional database for simultaneous manual
and app writes.

The service uses an iframe messaging bridge because HtmlService adds sandbox
frames and cross-origin HTTP redirects/preflights are unsuitable for reliable
browser RPC. Both sides pin the app/Google origins and an unpredictable per-frame
nonce; the server verifies the invitation credential on every data request and
never accepts a caller-supplied spreadsheet ID.

Use one sharing service per Sheet and have other devices join its invitation.
Creating a second independent service for the same Sheet gives it a different
script lock; retire the old deployment before replacing it with a new service.

### Live verification after configuration

Automated tests cover the codec, merge/conflict rules, setup request sequence,
resume checkpoints, revision rejection, backups, invalid tables, and interrupted
saves using small in-memory browser/Google boundaries. These are not live Google
authorization or device tests. Before relying on sharing, verify on the deployed
origin: creator consent and anonymous deployment, join in a signed-out browser,
two-device concurrent additions, a same-field conflict, manual Sheet edits,
offline/reload recovery, and the replacement/backup options.
