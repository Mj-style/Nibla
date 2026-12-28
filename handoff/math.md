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

## Step checker (version 16)

**Written:** 2026-12-27, by the step checker thread. Read [its README](../math/src/checker/README.md) first.

**Works:** typed algebra, given a step or a page and a line. It also covers most of version 25 (moved terms, lost solutions, inequalities, systems).

| Test set | False alarms | Slips caught |
| --- | --- | --- |
| `algebra-signs` | 0 of 500 | 300 of 300 |
| `algebra-equations` | 0 of 500 | 270 of 300 |
| `stay-quiet`, version 16 only | 0 of 150 | |

**Broken or unsure:**

- Twelve fresh reviewers found about 30 kinds of false alarm that the test sets don't have. Nearly all are fixed and in the tests. Still marked: (1+x)² = 1+2x, which could be a rough value for small x but is usually a lost term, estimates to the nearest 5000, such as 12·2000 = 25000, and 2e = 3.2·10^-19 with e as a charge. Real homework will hold more.
- Two kinds still get a mark on purpose: a small c moved without any minus sign (y+c = x², then y = x²+c), and one kept term in one letter (x/(x+1) = x), which is nearly always wrong cancelling. Add each false alarm to `quiet` in `math/test/checker.test.mjs`, then a rule to `quiet.mjs`.
- Logarithms and sines are `unsure`, because the reader refuses them. Version 12 changes that.
- `formats/proof.mjs` turns down a hint when its engine cancels a letter, as in x/x. This is rare.
- `\times` is always `unsure`. `formats/proof.mjs` turns it down, because it could be a cross product.
- [Decision 7](../docs/adr/0007-the-checker-stays-quiet-about-habits.md) lists what it misses on purpose.
- It trusts `follows`. If the app links two separate problems, it can mark correct work.
- When version 12 teaches the reader something new, run the checker's tests again. It uses the same reader.
- Nobody has run it on an iPad.
- Gemini's review is still to do. MananJ has to start it.

**Tiny or big:** each hint has a `size`. It is `tiny` when one sign, in either line, or one number in the new line makes the step right. A wrong idea can count as tiny too, such as x²+6x = 18, then (x+3)² = 18, where only the 18 is wrong.

**Next:** Gemini's review, then the margin mark (version 17) once the look and feel questions are answered.

**Skills to use:** `tdd`.
