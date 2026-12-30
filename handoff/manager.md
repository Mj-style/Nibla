# Manager handoff

**Written:** 2026-12-30.

**Works:** the formats, notes core with PDF and image storage, calculator with calculus, typed step checker, first handwriting reader, test sets and agent skills are on `main`. Most have a handoff file here that says what they can and can't do. Nothing has run on a real iPad yet.

**Approved by MananJ:** the plan in `docs/plan.md` on 2026-12-27, and on 2026-12-30:

- Work restarts now that tasks are handed out by a script. It may pause at times.
- Agents merge reviewed work that passed its tests. App work waits on the branch `ipad/next`, which will start from pull request 7.
- One iPad test covers version 1 and the fixed app together.
- About five big releases, with the App Store before accounts and sync.
- The app is free, with paid extras such as cloud sync.
- Screens can be built now. They no longer wait for pictures.

**Waiting on MananJ:** the four questions in the database decision record (branch `task/C07`), the answer wording (branch `task/M19`), and later the iPad test.

**Open pull requests:** 1 (version 1) and 7 (the iPad app) wait for the iPad test. Merge 1 and tag `v1` before merging 7. App work goes on in `ipad/next`, which holds all of 7 and `main`. Pull request 11 (the Chrome viewer that opens saved pages) conflicts with `main`. Finished tasks each have their own pull request from a `task/` branch.

**Next:** review and merge the finished tasks, then build the app fixes on `ipad/next`. The order inside the app is at the end of `handoff/ipad.md`.

**Building for iPad:** nobody has a Mac. Build on GitHub's cloud Macs and install with Sideloadly from Windows, using a free Apple ID (each install lasts 7 days).

**Unsure:** whether the install with Sideloadly works, and whether the calculator and the reader run inside an iPad app.
