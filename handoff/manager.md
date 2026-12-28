# Manager handoff

**Written:** 2026-12-27, 22:50 Winnipeg time, by the planning thread.

**Works:** the formats, notes core, calculator engine, typed step checker, first handwriting reader, test sets and agent skills are on `main`. Most have their own handoff file here, which says what they can and can't do. Nothing has run on a real iPad yet.

**Plan approved by MananJ:** yes, 2026-12-27, including the answers to look and feel questions L1 to L11 in `docs/plan.md`. **But MananJ has paused new work: finish the two builds below, and start nothing new until they say so.** Agreed for after the pause: move the highlighter and typed text from version 31 to before version 15, and redo the design mockup with more personality. MananJ has more feature ideas, which have no version yet.

**Waiting on MananJ:** the first install on an iPad (pull requests 1 and 7), pictures for the design (L12), and starting Gemini's review of the step checker. Screen design waits for the pictures.

**In progress:** calculus for typed math (engine for version 12), and storing PDF and image files (pull request 19).

**Next:** check the open pull requests on GitHub. Pull request 7 targets a branch that is already merged, so point it at `main` first. Tag `v1` before merging it, and give its decision record the next free number, because 6 is taken.

**Building for iPad:** nobody has a Mac. Build on GitHub's cloud Macs and install with Sideloadly from Windows, using a free Apple ID (each install lasts 7 days).

**Unsure:** whether the install with Sideloadly works and whether the calculator and the reader run inside an iPad app.
