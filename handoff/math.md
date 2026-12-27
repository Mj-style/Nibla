# Math handoff

**Written:** 2026-12-27, by the calculator thread.

**Works:** the calculator for versions 6 and 7, in [math/](../math/README.md): arithmetic, linear systems and matrices, with exact answers. All 200 problems in the bank and thousands of random ones match SymPy. We chose our own arithmetic over Compute Engine for this part, for the reasons in [decision 6](../docs/adr/0006-our-own-exact-arithmetic.md).

**Broken or unsure:**

- It hasn't run inside an iPad app yet. It needs nothing but standard JavaScript with BigInt, but the iPad app will need it bundled into one file.
- Sines, logarithms, complex numbers, roots of letters and roots of sums such as √(3+2√2) are refused. Version 12 needs the first two.
- `e` is always 2.718…, even in a matrix of letters a to i, and `i` is refused.
- Capitals such as A, B and P are refused where they might be matrices: `AB-BA`, `Ax=b`. This also refuses `Ax+By=C`, which is safe but annoying. Other capitals, such as L, S with T, and I, are still multiplied as numbers, so that PV=nRT works.
- Most reviewer findings were LaTeX that was misread without a warning. Treat any new LaTeX the reader accepts as a risk, and add a test for each reading.
- The formats team added an optional `assuming` to calculated lines and to steps on 2026-12-27, in pull request 2. The checker must copy in the conditions of the answers above a step.
- `y=` lines are treated as equations, so solving y=2x+3 on its own gives x in terms of y.
- MathLive's own commands, such as `\exponentialE` and `\mleft`, are refused. Teach the reader about them if the typed math box uses MathLive.
- The problem banks are on the test-set team's branch. Until that merges, `npm test` skips the two bank tests.

**For the step checker (version 16):**

- `read()` in `read.mjs` gives a tree where every node knows its place in the LaTeX. Use that for `parts` in a hint.
- `value.mjs` can tell for certain whether two expressions are equal: `isZero(subtract(a, b))`. That can prove a step right. It isn't proof of a slip, so find numbers for that, as `formats/README.md` asks.
- `evaluate(tree, assume, letters)` works a line out with numbers put in for its letters, which is how to try x = 8.
- Put all of this inside `attempt()`, or the engine has no time to spend and refuses everything.
- When the reader refuses a line, the checker should answer `unsure`.

**Next:** the typed step checker, version 16, in a fresh thread. Read `formats/README.md` first, mainly "When to answer unsure".

**Skills to use:** `tdd`.
