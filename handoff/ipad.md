# iPad handoff

**Written:** 2026-12-27, by the version 1 thread.

**Works:** see the version 1 pull request for the state of the build. The iPad app and the Chrome site show only their name, version and build code. `docs/install-and-roll-back.md` has the steps for people.

**How it fits together**

- `ios/Nibla.xcodeproj` lists folders, not files, so new Swift files in `ios/Nibla` are picked up without editing the project.
- The version number lives only in the project file (`MARKETING_VERSION`). The site reads it from there.
- `.github/workflows/ipad.yml` tests on a simulated iPad Air, then makes an unsigned `.ipa`. A tag such as `v1` also puts it on the Releases page.
- `.github/workflows/site.yml` tests the site, and publishes it when a change reaches `main`.

**Broken or unsure**

- Nobody has installed the `.ipa` on the real iPad yet. That is the test version 1 has to pass.
- The site can't publish until MananJ sets **Settings > Pages > Source** to **GitHub Actions**.
- The Rust core is not linked into the app yet.

**Next:** MananJ installs it. Then tag `v1` and practice the rollback.

**Skills to use:** `tdd`, `diagnosing-bugs`
