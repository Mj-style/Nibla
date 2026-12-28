# iPad and Chrome site handoff

**Written:** 2026-12-28 03:55 UTC, by the version 1 thread, which may now be closed.

**Works:** [pull request 1](https://github.com/Mj-style/Nibla/pull/1) builds, and its app opened correctly on a simulated iPad Air. The installer for MananJ is [Nibla-09d5ef2.ipa](https://github.com/Mj-style/Nibla/actions/runs/52146112808/artifacts/17991291220) (needs a GitHub sign-in, kept for 90 days). Nobody has looked at the screenshot from that test, because cloud agents can't download files from a run. The iPad app and the Chrome site show only their name, version and build code. `docs/install-and-roll-back.md` has the steps for people.

**How it fits together**

- `ios/Nibla.xcodeproj` lists folders, not files, so new Swift files in `ios/Nibla` are picked up without editing the project.
- The version number lives only in the project file (`MARKETING_VERSION`). The site reads it from there. Raise it in both places in that file when you start a version, because a tag that doesn't match it won't build.
- `.github/workflows/ipad.yml` tests on a simulated iPad Air, then makes an unsigned `.ipa`. A tag such as `v1` also puts it on the Releases page.
- `.github/workflows/site.yml` tests the site, and publishes it when a change reaches `main`.

**Broken or unsure**

- GitHub has too few cloud Macs. A Mac job that waits 15 minutes is cancelled and shows as failed, with "not acquired by Runner" in its notes. The code isn't at fault, so run it again. GitHub [expects this to ease in January and February 2027](https://github.com/kalonji-tools/purba/issues/1741). We use an Intel Mac because fewer of those jobs are lost.
- Nobody has installed the `.ipa` on the real iPad yet. That is the test version 1 has to pass.
- The site can't publish until MananJ sets **Settings > Pages > Source** to **GitHub Actions**.
- The Rust core is not linked into the app yet. `ENABLE_USER_SCRIPT_SANDBOXING` may block a build step that runs Cargo.
- There is only a slow test that opens the app. The ink team needs a unit test target before it starts.
- Checks run on a branch as it is, not as it would be after merging. Update a branch from `main` before merging it.

**Next:** MananJ installs it, following `docs/install-and-roll-back.md`. It should show "Version 1" and "Build 09d5ef2". Pull request 1 stays open until MananJ says it works on the iPad. Then merge it, tag `v1` before merging pull request 7, and do the practice rollback in `docs/install-and-roll-back.md`.

**Skills to use:** `tdd`, `diagnosing-bugs`
