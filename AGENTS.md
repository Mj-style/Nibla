# Rules for every agent

If this folder has `private/START.md`, read it first: it holds the newest decisions, and `private/factory/FACTORY.md` says how tasks are handed out. Then read `handoff/README.md` and your team's handoff file. When two notes disagree, the newest decision wins: fix the old note, but ask MananJ first if the choice is hard to undo.

1. Build only what `handoff/manager.md` says MananJ has approved.
2. Work on one feature, on its own branch, tests first.
3. Fresh reviewers check each change: one if it is simple, two if it is normal, three if it is high risk. High risk means a mistake could lose ink, mark correct work as wrong, or leak something private. Simple means small, and easy to undo. One reviewer tries to break it, and one reads the code and design. A single reviewer does both. The step checker, notes format, handwriting and sync are never simple.
4. Merge work that passed its tests and reviews. App work waits on the `ipad/next` branch (made from pull request 7 when the first app job starts) until MananJ has tried it on an iPad. Each approved version gets a git tag, so we can go back to it.
5. Record every license in `docs/licenses.md` before adding a dependency, model or dataset.
6. Use the words in `GLOSSARY.md`.
7. Stop at 300k tokens of context, or 180k if you aren't Claude. Commit what works and write your handoff before that.
8. Never commit personal details, consent forms or raw handwriting samples. This repository is public.
9. Explain your choices in plain words. MananJ wants to understand all of it.
10. Skills live in `.claude/skills`. Load `nibla-design` before working on anything a person sees.
11. Run the checks for your area with `node scripts/test.mjs core` (or `math`, `formats`, `reader`, `testsets`). It prints failures, a count and what it skipped, and says what to do if something is missing.
