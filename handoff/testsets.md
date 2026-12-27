# Test sets handoff

**Written:** 2026-12-27, by the test sets thread.

**Works:** [testsets/](../testsets/README.md) has 3,570 steps, 600 lines where a mark would be wrong, 60 slips the checker may miss, and 850 problems with answers. Programs there make the 500-page PDF and the 100,000-page library. Every record passes `check.py`, and Compute Engine agrees with all 600 algebra proofs.

**Things other teams should know:**

- Compute Engine reads square brackets as a list, so `4x-[5x-(x-7)]` comes out wrong. It also can't read `\nabla(...)`. `check-proofs.mjs` swaps the brackets first, so `formats/proof.mjs` still turns down 15 real slips that have them.
- `formats/proof.mjs` doesn't handle derivatives or integrals yet, so versions 33 and 34 must extend it.
- A row operation's second line is a bare matrix. The shared format calls a bare second line `unsure`, so version 35 needs a rule for matrices.
- A half-written line often looks like a slip, and so does a new problem that uses the same letter. Version 17 can't be solved with math alone.

**Broken or unsure:**

- The steps are generated, so they only cover mistakes we thought of. Add real ones from homework when we have them.
- `check.py` can't tell when a slip has the wrong `mistake` name but a name that exists, or when a physics formula is swapped for another with the same unit. The saved ones were read through by reviewers.
- `library.json` is our own layout. Change `make_library.py` once the core team settles how a library is stored.
- These still need real material that a program can't make: drawn shapes (version 11), handwriting (13, 26 and 48), homework (14), photos (23), and Goodnotes and Notability notebooks (47).

**Next:** nothing until a team finds a wrong answer or needs a new kind of step.

**Skills to use:** none needed.
