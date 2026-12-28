# Math handoff

**Written:** 2026-12-27, by the calculator thread.

**Works:** the calculator for versions 6 and 7, in [math/](../math/README.md): arithmetic, linear systems and matrices, with exact answers. All 200 problems in the bank and thousands of random ones match SymPy. We chose our own arithmetic over Compute Engine for this part, for the reasons in [decision 6](../docs/adr/0006-our-own-exact-arithmetic.md).

**Broken or unsure:**

- It hasn't run inside an iPad app yet. It needs nothing but standard JavaScript with BigInt, but the iPad app will need it bundled into one file.
- Complex numbers, roots of letters and roots of sums such as √(3+2√2) are refused outside calculus.
- `e` is always 2.718…, even in a matrix of letters a to i, and `i` is refused.
- Capitals such as A, B and P are refused where they might be matrices: `AB-BA`, `Ax=b`. This also refuses `Ax+By=C`, which is safe but annoying. Other capitals, such as L, S with T, and I, are still multiplied as numbers, so that PV=nRT works.
- Most reviewer findings were LaTeX that was misread without a warning. Treat any new LaTeX the reader accepts as a risk, and add a test for each reading.
- The formats team added an optional `assuming` to calculated lines and to steps on 2026-12-27, in pull request 2. The checker must copy in the conditions of the answers above a step.
- `y=` lines are treated as equations, so solving y=2x+3 on its own gives x in terms of y.
- MathLive's own commands, such as `\exponentialE` outside calculus and `\mleft`, are refused. Teach the reader about them if the typed math box uses MathLive.
- The problem banks are on the test-set team's branch. Until that merges, `npm test` skips the two bank tests.

## Calculus (version 12, engine only)

**Written:** 2026-12-28, by the calculus thread. Read the Calculus part of [the README](../math/README.md) first, then [decision 9](../docs/adr/0009-compute-engine-finds-we-check.md).

**Works:** derivatives, integrals and definite integrals of typed math, and functions such as `\sin` and `\ln`. All 200 problems in the bank match SymPy. On about 1,000 random ones, no answer was wrong. About one in eight was refused, nearly all because no ordinary formula exists.

**Broken or unsure:**

- No screen yet, and it hasn't run on an iPad. A line gets 5 seconds of real time, and one question to Compute Engine 2.5, so a slow iPad could refuse something a laptop answers.
- The new readings are only on with `read(latex, { calculus: true })`. The step checker doesn't use them, on purpose. Versions 33 and 34 will.
- Compute Engine is loaded even for 2+3, which takes about 0.3 seconds once. If that shows on the iPad, load it only when a line has calculus in it.
- Four reviewers tried to break it and did. The worst were definite integrals with a letter that decides whether there is an area, a break hidden in a long range, an area wrongly called endless, and a second `dx` read as d times x. All of it is in the tests now.
- `needs()` in `check.mjs` lists what an answer takes for granted. Conditions are found by trying numbers, so an unusual one could be missed.
- An area without an exact answer is given as `\approx` with eight digits. A very narrow spike in a wide area could be missed there. An exact answer is checked the same way, but it would have to miss the spike too.
- An area that only just has an end is wrongly called `undefined`, such as x^{-0.999999} from 0 to 1, or one that turns closer than 10⁻⁹ to its break. Nobody writes these for homework, but `endless` in `quadrature.mjs` is an estimate, not a proof.
- Some answers aren't in the tidiest form, mainly higher derivatives of fractions and roots. The fourth derivative of sin(x)/(x²+1) is right but absurdly long.

**Next:** showing it in the app, which waits for the screen design. On the engine side, version 27 (limits, series) can reuse `engine.mjs` and `check.mjs`.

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
- Logarithms, sines, derivatives and integrals are `unsure`, because it reads without `calculus`.
- `formats/proof.mjs` turns down a hint when its engine cancels a letter, as in x/x. This is rare.
- `\times` is always `unsure`. `formats/proof.mjs` turns it down, because it could be a cross product.
- [Decision 7](../docs/adr/0007-the-checker-stays-quiet-about-habits.md) lists what it misses on purpose.
- It trusts `follows`. If the app links two separate problems, it can mark correct work.
- When the reader learns something new, run the checker's tests again. It uses the same reader.
- Nobody has run it on an iPad.
- Gemini's review is still to do. MananJ has to start it.

**Tiny or big:** each hint has a `size`. It is `tiny` when one sign, in either line, or one number in the new line makes the step right. A wrong idea can count as tiny too, such as x²+6x = 18, then (x+3)² = 18, where only the 18 is wrong.

**Next:** Gemini's review, then the margin mark (version 17) once the look and feel questions are answered.

**Skills to use:** `tdd`.
