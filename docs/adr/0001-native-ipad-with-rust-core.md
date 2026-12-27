# Native iPad app with a Rust core

The iPad app is native: Swift handles ink and Apple Pencil, and Rust holds the notes format, storage, search and shape snapping. We chose this over a web app because Apple documents the Pencil Pro squeeze only for native apps, and because the same Rust code can also run in Chrome.

## Considered Options

- **Web app first** (the original brief): works on every device, but we found no way for a page to receive the squeeze.
- **All Swift**: simpler, but the Chrome site would need a second copy of the core.

## Consequences

Building needs macOS. The laptop used for development runs Windows, so GitHub's cloud Macs build the app and Sideloadly installs it from Windows. That route is untested until version 1.
