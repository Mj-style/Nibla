# iPad and Chrome site handoff

**Written:** 2026-12-28, by the version 1 thread. Updated 2026-12-30, when the app was split into parts on `ipad/next`.

**Works:** [pull request 1](https://github.com/Mj-style/Nibla/pull/1) is version 1: an empty app and a Chrome site that show only their name, version and build code. Its app opened correctly on a simulated iPad Air on 2026-12-28. [Pull request 7](https://github.com/Mj-style/Nibla/pull/7) builds on it and adds the notes core. `docs/install-and-roll-back.md` has the steps for people.

**Notes core:** the app saves and reopens one page of a quick note through the Rust core. It's a plain screen, not the design, and draws with a pencil or a finger. A "Licenses" button lists what is inside the app.

**Parts of the app.** Each has a folder in `ios/Nibla`, and its code that needs no simulator is in a folder of the same name in `ios/NiblaCore/Sources/NiblaCore`, with a test file in `ios/NiblaCore/Tests` (`CanvasTests.swift` and so on). Work in your own folder.

| Folder | Protocol, and what it is for | In the app folder |
| --- | --- | --- |
| Canvas | `InkTarget`: the page the canvas draws on and writes to. `OpenPage` is the one there is: it opens, saves, and keeps ink the core hands back | `PageScreen`, `InkCanvas`, `InkView` (drawing), `PenInput` (touches), `BackgroundSaving` |
| Toolbar | `Tools`: how the pen draws now (`PenStyle`), and the bar the page screen shows | `PlainTools`, one black pen and an empty bar |
| Home | `StartPage`: which page to open. `FirstPage` makes the quick note on first launch | `HomeView`, which is the first page for now, and where the library folder is named |
| Tabs | `TabList`: what the front tab shows | `TabsView`, the root of the app, with one tab |
| PDF | `PaperPainting`: paints under the ink. `PaperSource` reads a page's `paper` | `PlainPaper`, one color. `painter(for:)` picks it |
| Settings | `LicenseList`: the rows of the license screen | `SettingsButton`, `LicensesView` |
| Math | `MathOverlay`: what is drawn on top of a page, given its lines. `MathLines` gives the lines | `MathMarks`, which draws nothing yet |

**What the next builders need to know**

- **Pen:** three parts. `PenTouches` (in `ios/NiblaCore`) decides which touch writes and which is a palm, and records the ink. `InkSender` (same folder) prepares strokes away from the main thread and passes them to the page in order. `PenInput`, a `UIView` that `InkView` builds on, only translates from UIKit. Change the rules in `PenTouches`, with a test in `PenTouchesTests`, which replays touches without an iPad.
- **Pen rules:** a pencil always writes, and once it has, fingers don't until the app is opened again. That also holds from the start if the iPad's own setting says only the pencil draws. Finger ink waits one second before it counts as part of the page, because a pencil landing in that time shows it was a palm. It is already with the core by then. A finger or palm that is down for 0.8 seconds or longer and draws less than 10 screen points leaves nothing. When it isn't clear which touch is the palm, both are kept.
- **Held back:** a finger touch that may be a palm is taken off the page but still recorded. When its drawing is 10 screen points in size, its role becomes `writing`: all of its ink comes back as a new stroke, saved once. After that nothing another finger or palm does takes its ink away. Until then the core doesn't have that ink, so a crash loses it, and so does leaving the app and then closing it.
- **The size of a drawing:** the width or the height of the box around it, whichever is more, on the screen (`Box` in `PenTouches`). MananJ chose this on 2026-12-31: finger ink 10 points (about 2 mm) or more wide or high stays. The size counts from where the touch landed. It counts again from where the touch is when another touch that landed later leaves ink and lifts, because then this one may be a resting palm. (If that other touch drew less than 10 points, this happens only once the first one has been down for 0.8 seconds.)
- **Pencil strokes that overlap:** if a new pencil touch begins before the end of the last one arrives, the old stroke still takes its own points until its end comes, for up to a second. Later strokes wait for it, so the page keeps their order. We don't know if iPadOS ever reports touches that way.
- **Erasers, undo and lasso:** ink that isn't on the page yet is in `liveInk`. A late force correction replaces a finished stroke only if the page still holds it exactly as it was, so removing or changing it is safe. Don't start an undo while `liveInk` holds something.
- **Drawing fast:** `InkView.draw` paints the paper and then every stroke. Tiles go there. `liveInk` and `scale` come from `PenInput`. `liveInk` also holds points the iPad only predicts: draw them, never save them.
- **Toolbar:** change `PlainTools`. The page screen already shows `tools.bar` above the page and the canvas asks `tools.pen` as each stroke begins. A tool that isn't a pen, such as the eraser, needs `Tools` and `PenInput` to grow.
- **Notebooks:** `OpenPage` is one page. It opens its own `Library`. Loading several pages should share one, so give `OpenPage` a library then.
- **Home screen:** replace `HomeView`'s body. To open a page, give `PageScreen` a `StartPage` that returns it.
- **The license list** is in `ios/NiblaCore/Sources/NiblaCore/Settings/Licenses.swift`. A new row in `docs/licenses.md` fails `SettingsTests` until it is added there, or to the test's list of things that are not in the app. GitHub doesn't run the Swift tests for a change to `docs/licenses.md` alone yet: `core.yml` and `ipad.yml` need that path.
- **Kept ink:** ink the core hands back is written to `Library/kept ink/<page>/`, one file for each stroke, and shown on the page from then on. Nothing removes it until the writer can erase. An eraser must send `.remove`, which also forgets the file.

**How it fits together**

- Run `scripts/build-core.sh` before building the app, and again after `core/` changes. GitHub's checks do this.
- `ios/NiblaCore` is a Swift package around the core. Write `import NiblaCore`. The app and the tests use it.
- Without a Mac, test the package on Linux with Swift 6.3: `scripts/build-core.sh linux && swift test --package-path ios/NiblaCore`.
- `StrokeRecorder` turns the samples of one touch into a stroke, and knows what the core doesn't have yet.
- `offMain` runs calls that wait for the disk. Only `change`, `trouble` and `takeRejected` may run on the main thread. Letting go of the last `Library` waits for the disk too.
- The canvas redraws the whole page for every pen move, so a full page will feel slow. The library is in Application Support, in a folder called "Library". Test builds before the split used another folder, so their scribbles don't show.
- `ios/Nibla.xcodeproj` lists folders, not files, so new Swift files in `ios/Nibla` are picked up without editing the project.
- The version number lives only in the project file (`MARKETING_VERSION`). The site reads it from there. Raise it in both places in that file when you start a version, because a tag that doesn't match it won't build.
- `.github/workflows/ipad.yml` tests on a simulated iPad Air, then makes an unsigned `.ipa`. A tag such as `v1` also puts it on the Releases page.
- `.github/workflows/site.yml` tests the site, and publishes it when a change reaches `main`.

**Broken or unsure**

- GitHub has too few cloud Macs. A Mac job that waits 15 minutes is cancelled and shows as failed, with "not acquired by Runner" in its notes. The code isn't at fault, so run it again. GitHub [expects this to ease in January and February 2027](https://github.com/kalonji-tools/purba/issues/1741). We use an Intel Mac because fewer of those jobs are lost.
- Nobody has installed the `.ipa` on the real iPad yet. That is the test version 1 has to pass.
- The site can't publish until MananJ sets **Settings > Pages > Source** to **GitHub Actions**.
- The license screen names each item and its license, but doesn't hold the license texts or the copyright lines. MIT and Apache ask for those, so add them before a version with the core is tagged. The Rust standard library is in the app too and has no row in `docs/licenses.md`.
- The app still calls itself version 1, but version 1 is the empty app. Tag `v1` before merging the pull request that connected the core.
- Some pencils can't feel force or roll. Without force the pen leaves the channel out, but iPadOS gives 0 for roll either way, so 0 may mean "not measured".
- Tests of the app itself are slow ones that open it. Faster tests belong in `ios/NiblaCore/Tests`.
- Once, on a slow GitHub Mac, the force-quit test counted 1 stroke where it had drawn 2, before the force quit. It then passed 6 times in a row with the touches traced, so the touch was probably late, but that isn't proven. One way to lose it is now closed: a touch that began before the last one had ended was dropped, and is now kept. If a stroke goes missing again, start in `PenTouches.swift`.
- If iPadOS interrupts a finger stroke, the app removes all of it, because it may have been a palm or a swipe between apps. Pencil strokes are kept.
- **With a finger, ink can still be lost.** These are the ways:
  - A drawing under 10 screen points, if it took 0.8 seconds or longer, or if another touch was there, or if the finger was very broad. Quick dots and tiny marks usually stay.
  - A drawing by a finger whose size began to count again, as described under "The size of a drawing", if it didn't reach 10 points after that. The whole drawing can be bigger, because what came before is not counted. It was not on the page at 10 points or more before it was lost.
  - Any finger ink, if iPadOS cancels the touch, or if the finger is down when the first pencil stroke begins. If it lifted less than a second before that, it is lost unless it got 40 points or more away from where it began.
  - Ink that is held back, if the app is left and then closed, or crashes.
- **With a pencil,** a correction of the force or the place that arrives after the app was left is dropped if its stroke had already finished. The stroke stays, with the first guess.
- **With a finger, a palm that slides leaves a mark** as soon as its size, counted as above, is 10 points. This is on purpose: MananJ decided on 2026-12-31 that an extra mark is better than a line that vanishes. A palm that only taps can leave a dot.
- There is no switch for finger writing yet. Someone whose pencil goes flat has to close and open the app. The toolbar or the settings could offer one: set `fingersDraw` in `PenTouches`.
- **Only a real iPad and Pencil can show these:**
  - Whether a resting palm leaves no marks, with the pencil and with a finger, for a right and a left hand. The distances and times at the top of `PenTouches` are guesses. Above all check how broad a palm and a flat thumb really are (`broad`).
  - Whether the force looks right, and whether iPadOS sends its corrections within a second.
  - Whether predicted points make the ink feel closer to the pen, or make its end flicker.
  - Whether five minutes of ink without lifting stays smooth. Preparing it no longer holds up the pen, but the canvas still redraws the whole page for every move.
  - What a real phone call, Control Center or a swipe between apps does to a stroke.
- A page from a newer Nibla shows the strokes this version can read, without its typed lines or anything newer.
- A kept-ink file that can't be read is skipped without a word.
- With two windows open, neither shows the other's new strokes until the app is opened again.
- Checks run on a branch as it is, not as it would be after merging. Update a branch from `main` before merging it.

**Next:** build the pen, toolbar, eraser, lasso, squeeze ring, notebooks and home page on a side branch, `ipad/next`, that starts from pull request 7. On 2026-12-30 MananJ chose to test once on the iPad, after all of that, and not each step. Until then, test in the simulator and list what only a real iPad can show.

Nothing from that branch goes into `main` before MananJ has tried it. Merge pull request 1 and tag `v1` before pull request 7, so that version 1 stays the empty app. Then do the practice rollback in `docs/install-and-roll-back.md`.

**Skills to use:** `tdd`, `diagnosing-bugs`
