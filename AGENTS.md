# Rules for every agent

Read `handoff/README.md`, then your team's handoff file, before doing anything.

1. Build only what `handoff/manager.md` says MananJ has approved.
2. Work on one feature, on its own branch, tests first.
3. Two fresh reviewers check each change: one tries to break it, one reads the code and design. The step checker, notes format, handwriting and sync need a third. Gemini also reviews the step checker, through Google Antigravity.
4. MananJ approves each version after trying it on an iPad. Then it gets a git tag, so we can go back to it.
5. Record every license in `docs/licenses.md` before adding a dependency, model or dataset.
6. Use the words in `GLOSSARY.md`.
7. Start your final handoff at 250k tokens of context and stop before 350k.
8. Never commit personal details, consent forms or raw handwriting samples. This repository is public.
9. Explain your choices in plain words. MananJ wants to understand all of it.
10. Skills live in `.claude/skills`. Load `nibla-design` before working on anything a person sees.
11. Run the checks for your area with `node scripts/test.mjs core` (or `math`, `formats`, `reader`, `testsets`). It prints failures, a count and what it skipped, and says what to do if something is missing.
