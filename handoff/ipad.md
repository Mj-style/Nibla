# iPad and Chrome site handoff

**Written:** 2026-12-27, by the version 1 thread. Updated the same day by the thread that connected the core.

**Works:** see [pull request 1](https://github.com/Mj-style/Nibla/pull/1) for the state of the build. The iPad app and the Chrome site show only their name, version and build code. `docs/install-and-roll-back.md` has the steps for people.

**Notes core:** the app now saves and reopens one trial page through the Rust core. It's a plain test screen, not the design, and draws with a pencil or a finger.

**How it fits together**

- Run `scripts/build-core.sh` before building the app, and again after `core/` changes. GitHub's checks do this.
- `ios/NiblaCore` is a Swift package around the core. Write `import NiblaCore`. The app and the tests use it.
- Without a Mac, test the package on Linux with Swift 6.3: `scripts/build-core.sh linux && swift test --package-path ios/NiblaCore`.
- `StrokeRecorder` turns pen samples into strokes and says when to send them. The pen for version 2 can build on it.
- `offMain` runs calls that wait for the disk. Only `change`, `trouble` and `takeRejected` may run on the main thread. Letting go of the last `Library` waits for the disk too.
- `TrialPage.swift` and `TrialCanvas.swift` are meant to be replaced. They redraw the whole page for every pen move, so a full page will feel slow. They keep their page in a folder called "Trial library", away from where real notes will go.
- `ios/Nibla.xcodeproj` lists folders, not files, so new Swift files in `ios/Nibla` are picked up without editing the project.
- The version number lives only in the project file (`MARKETING_VERSION`). The site reads it from there. Raise it in both places in that file when you start a version, because a tag that doesn't match it won't build.
- `.github/workflows/ipad.yml` tests on a simulated iPad Air, then makes an unsigned `.ipa`. A tag such as `v1` also puts it on the Releases page.
- `.github/workflows/site.yml` tests the site, and publishes it when a change reaches `main`.

**Broken or unsure**

- GitHub has too few cloud Macs. A Mac job that waits 15 minutes is cancelled and shows as failed, with "not acquired by Runner" in its notes. The code isn't at fault, so run it again. GitHub [expects this to ease in January and February 2027](https://github.com/kalonji-tools/purba/issues/1741). We use an Intel Mac because fewer of those jobs are lost.
- Nobody has installed the `.ipa` on the real iPad yet. That is the test version 1 has to pass.
- The site can't publish until MananJ sets **Settings > Pages > Source** to **GitHub Actions**.
- Apple first guesses the pencil's force and corrects it a moment later. The trial page ignores the corrections, so the pen for version 2 should apply them (`touchesEstimatedPropertiesUpdated`).
- The app has no screen that lists licenses, and needs one before a version with the core is tagged. See `docs/licenses.md`.
- The app still calls itself version 1, but version 1 is the empty app. Tag `v1` before merging the pull request that connected the core.
- Some pencils can't feel force or roll. Without force the trial page leaves the channel out, but iPadOS gives 0 for roll either way, so 0 may mean "not measured".
- Preparing a very long stroke takes time on the main thread: about 90 ms for five minutes of ink, on a cloud machine. The pen for version 2 should do that in the background.
- Tests of the app itself are slow ones that open it. Faster tests belong in `ios/NiblaCore/Tests`.
- Once, on a slow GitHub Mac, the force-quit test counted 1 stroke where it had drawn 2, before the force quit. It then passed 6 times in a row with the touches traced, so the touch was probably late, but that isn't proven. If a stroke goes missing again, start in `TrialCanvas.swift`.
- Checks run on a branch as it is, not as it would be after merging. Update a branch from `main` before merging it.

**Next:** MananJ installs it. Then tag `v1` and do the practice rollback in `docs/install-and-roll-back.md`.

**Then finish [pull request 7](https://github.com/Mj-style/Nibla/pull/7)**, which connects the app to the core. As of 2026-12-28 03:55 UTC:

- Its last code commit, `8d151dc`, passed every check, but `main` has moved on since. Merge `main` into its branch, `claude/project-thread-v5vaor`. Only `.gitignore` and `docs/licenses.md` conflict. Keep the lines from both sides.
- Run the checks again after that. They haven't run together with what `main` gained on 2026-12-28.
- Merge pull request 1 and tag `v1` first, so that version 1 stays the empty app.

**Skills to use:** `tdd`, `diagnosing-bugs`
