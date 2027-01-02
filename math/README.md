# Nibla's calculator

Takes lines of typed math and what the writer asked for, and gives an exact answer or says why it can't. It is plain JavaScript, so it should run both in Chrome and in the JavaScript engine that every iPad has. Only calculus needs a library, [Compute Engine](https://cortexjs.io/compute-engine/), so run `npm ci` first. We haven't tried it on an iPad yet.

```js
import { calculate } from './src/calculate.mjs';

calculate({ lines: ['\\frac{1}{4}+\\frac{1}{8}'], asked: 'simplify' });
// { latex: '=\\frac{3}{8}', decimal: '=0.375', assuming: [] }

calculate({ lines: ['x+y=3', 'x-y=1'], asked: 'solve' });
// { outcome: 'one', latex: '\\begin{cases}x=2\\\\y=1\\end{cases}', decimal: null, free: [], unknowns: ['x', 'y'], assuming: [] }

calculate({ lines: ['x^{2}=x+1'], asked: 'solve' });
// { outcome: 'several', latex: 'x=\\frac{1-\\sqrt{5}}{2}\\lor x=\\frac{1+\\sqrt{5}}{2}', decimal: '…', free: [], unknowns: ['x'], assuming: [] }

calculate({ lines: ['\\begin{pmatrix}1&2\\\\3&4\\end{pmatrix}'], asked: 'inverse' });
// { latex: '\\begin{pmatrix}-2&1\\\\\\frac{3}{2}&-\\frac{1}{2}\\end{pmatrix}', decimal: '…', assuming: [] }

calculate({ lines: ['\\int x\\cos(2x)\\,dx'], asked: 'simplify' });
// { latex: '=\\frac{x\\sin(2x)}{2}+\\frac{\\cos(2x)}{4}+C', decimal: null, assuming: [] }
```

| `asked` | What it does |
| --- | --- |
| `simplify` | Works out an expression, including sums, products, powers, `^{-1}`, `^{T}` and `\det` of matrices. Also derivatives and integrals that are written out, and functions such as `\sin` |
| `solve` | Solves linear equations: one per line, in a `cases` block, or as one matrix equation. Also one polynomial equation in one unknown, such as a quadratic or a cubic, and one equation with its only unknown under a division, such as `\frac{2}{x}=4` |
| `determinant`, `inverse`, `row-reduce` | Works on a matrix, or on an expression that comes to one. `row-reduce` goes all the way, until each pivot is 1 and alone in its column |
| `differentiate`, `integrate` | Works on an expression. `differentiate` also takes `y=…` and `f(x)=…`. `variable` says which letter to use. Without it, that is x, then t, then the only letter there is |

The [step checker](src/checker/README.md) is here too, because it uses the same reader and exact values.

To test it: `npm test`. It runs one test file at a time, so that the speed tests aren't slowed down by the others. The checker's tests also need `npm ci` in `formats/`. To compare it with SymPy on random problems: `pip install -r tools/requirements.txt`, then `python tools/compare_with_sympy.py 4000` and `python tools/compare_calculus_with_sympy.py 600`. `python tools/compare_division_with_sympy.py 500` checks equations with x under a division, and the conditions on their other letters.

## Bundles for the iPad app

`npm run bundle` puts the math into two plain scripts in `dist/`, which isn't committed. Each one makes one global object:

| File | Global | Size | Compressed | To load | First answer |
| --- | --- | --- | --- | --- | --- |
| `nibla-checker.js` | `NiblaChecker`, with `check`, `checkLine`, `checker`, `MissingIdError` and `InvalidIdError` | 74 kB | 28 kB | 5 ms | 18 to 23 ms |
| `nibla-calculator.js` | `NiblaCalculator`, with `calculate` | 7.4 MB | 2.3 MB | 0.34 to 0.38 s | 4 to 6 ms for 2+3, then 0.21 to 0.24 s for the first integral |

The times are from five runs in Node 24 on a laptop, 2026-12-28.

Load a script once, then call its global. Questions and answers are plain data:

```js
// nibla-checker.js. `makeId` and `log` are functions that the app provides.
const options = { newId: () => makeId(), onError: (error) => log(error.message) };
NiblaChecker.check({ from: [{ line: 'a', latex: '2(x-3)=10' }], to: { line: 'b', latex: '2x+6=10' } }, options);
// { verdict: 'slip', hint: { id: '…', reason: 'sign', fix: '2x-6=10', … } }

// nibla-calculator.js
NiblaCalculator.calculate({ lines: ['\\frac{1}{4}+\\frac{1}{8}'], asked: 'simplify' });
// { latex: '=\\frac{3}{8}', decimal: '=0.375', assuming: [] }
NiblaCalculator.calculate({ lines: ['\\frac{1}{0}'], asked: 'simplify' });
// { problem: 'undefined', at: [0, 11], line: 0 }
```

When there is no answer, look at `problem`. `calculate` doesn't throw for bad math. If the checker itself has a bug, the answer is `{ verdict: 'unsure' }` and `onError` gets the error, so always pass `onError`.

- **Pass `newId`** to the checker, because JavaScriptCore has no `crypto.randomUUID`. Without it, you get a `MissingIdError`.
- **Show the notices** in the `.licenses.txt` file beside each bundle.
- **No network.** Compute Engine can look up number sequences at oeis.org, but our code never calls that, and a test fails if it ever does.
- A new version of Compute Engine stops the build until someone has read its source for code from other projects. `portedInto` in `tools/bundle.mjs` lists what was found.
- The build stops if Compute Engine, or any other package we didn't expect, gets into the checker bundle.

The tests run both bundles with nothing but the JavaScript language: no Node, browser, timers, `crypto`, `console` or `Intl`, and without some newer functions that older iPads lack. The answers must equal those of the source files. `npm run test:bundles` also runs every other test file in `test/` on the bundles. All of that uses Chrome's JavaScript engine. **Nobody has run them in Apple's JavaScriptCore yet**, so speed, memory and how deep the math can go there are unknown.

## What you get back

| Field | Meaning |
| --- | --- |
| `latex` | The exact answer, ready to save as the `reading` of a calculated line. It starts with `=` only for `simplify`, because a matrix doesn't equal its determinant, and x² doesn't equal its derivative. It starts with `\approx` for an area that has a value but no exact form, and a solution without a usable exact form is written `x\approx…`. `null` when there is nothing to write, such as no solution |
| `decimal` | What to show when the writer taps. Starts with `\approx` if rounded to ten digits. `null` if the answer is whole, has letters, or is too extreme to work out |
| `assuming` | What must be true for the answer to hold, such as `x-1\ne0` after canceling x-1, or `x>0` for the derivative of ln(x). Leave it off the saved line when it's empty, because the line format rejects an empty list |
| `outcome` | For `solve`: `one`, `several`, `none` or `infinite`. Several solutions are written with `\lor` between them, smallest first if they are all numbers |
| `reason` | Only there when `outcome` is `none` because no real number works, as in x²+1=0. Then it is `not-real`, and the app should say "no real solutions" |
| `unknowns`, `free` | For `solve`: the letters solved for, and those that can be anything |

`solve` picks the unknowns itself, because Nibla never asks the writer to define a letter. If any of u to z appear without being given a number, those are the unknowns and other letters are fixed numbers, as in kx+y=1. Otherwise every letter is an unknown. A line such as k=2, or b=k+1 after it, gives a letter its number for the other lines. For a single equation, `variable` overrides this.

When there is no answer, you get `problem`, the `line` it is on, and usually `at`, its place in that line's LaTeX:

| `problem` | Meaning | Example |
| --- | --- | --- |
| `ambiguous` | People read this in two ways | `6/2(1+2)`, `2\frac{1}{2}`, `x^10`, `f(x)`, `2.5e-3`. Also `AB-BA` and solving `Ax=b`, which are different for matrices |
| `unreadable` | Unfinished or misplaced symbols | `2+` |
| `unsupported` | Real math that Nibla can't do yet | `\sqrt{x}`, `i`, `x^{5}-x-1=0`, or an integral it can't find or can't check |
| `undefined` | It has no value | `\frac{1}{0}`, `0^{0}`, 1/x from -1 to 1 |
| `not-real` | Only complex numbers would answer it | `\sqrt{-4}` |
| `too-big` | Too large to write out or work through | `9^{9^{9}}` |
| `not-an-expression`, `not-an-equation` | The wrong kind of line for what was asked | `simplify` on `x=2` |
| `not-linear` | A system that isn't made of linear equations, including one with an unknown under a division. Also an unknown in the inverse of a matrix that holds a root | `xy=1`, `\frac{2}{x}+y=4` |
| `not-a-matrix` | A number where a matrix is needed | `determinant` on `3` |
| `sizes` | The matrices don't fit together | A 2×2 plus a 1×2 |
| `no-inverse` | The determinant is 0 | |
| `depends` | There is a solution only for some values of the other letters | `x+y=1`, `x+y=k` |
| `nothing-to-solve` | No letters | `2=2` |

## How it works

1. `read.mjs` turns LaTeX into a tree, and refuses anything unclear.
2. `evaluate.mjs` works the tree out exactly, using `value.mjs` for numbers and `matrix.mjs` for matrices.
3. `linear.mjs` reduces systems and matrices row by row.
4. `roots.mjs` solves polynomial equations.
5. `write.mjs` turns the result back into LaTeX, and `decimal.mjs` makes the decimal.

An exact value is one sum divided by another, where each sum is made of letters, π, e and roots such as √2. `polynomial.mjs` keeps every root in its simplest form. In that form a number is zero only if nothing is left of it, so the engine knows for certain whether a pivot is zero. The one thing it takes on trust is that π and e are unrelated, which nobody has proved.

## Polynomial equations

`roots.mjs` solves one equation in one unknown, with `whole.mjs` for polynomials in whole numbers. Only real solutions count.

| Equation | Answer |
| --- | --- |
| Quadratic | Always exact. With letters, as in ax²+bx+c=0, `assuming` says what they need: `a\ne0` and `b^{2}-4ac\ge0` |
| (x-h)ⁿ=k | One exact root, such as `x=1+\sqrt[3]{2}` |
| Cubic with fractions as coefficients | Exact if it has a fraction as a solution, or if the cubic formula gives cube roots of fractions. Otherwise ten digits, marked `\approx` |
| Higher powers with fractions as coefficients | Solved if they split into the kinds above, or if only every second (or third…) power is there, as in x⁴-10x²+1=0. A cubic along the way can make the answer `\approx`, as in x⁶-3x²+1=0. Otherwise `unsupported` |

- Every exact solution is put back into the equation, and must make it exactly true.
- Sturm's theorem counts the real solutions, so none can be missed. The same count proves every digit of a rounded solution.
- Decimals have ten digits. Solutions that would look the same get more, up to 40, and so does a rounded one that would look like a value that isn't allowed. If that isn't enough, exact solutions have no `decimal`, and an equation that needs rounded ones is `too-big`.
- With letters, solutions that look different can be the same number for some values. x²=a² gives `x=a\lor x=-a`, which is one solution when a is 0. `outcome` still says `several`.
- Splitting a higher power uses ordinary decimals to guess a factor, but only exact division accepts it.

An unknown under a division is multiplied out first: 1/(x-1)=x becomes x²-x-1=0.

- A solution that makes something that was divided by zero is left out. So x²/x=0 has no solution.
- With other letters, `assuming` says what keeps the solutions allowed. (x-2)/(ax-1)²=0 gives `x=2` with `2a-1\ne0`. Only real solutions count for that.
- A condition that something isn't 0 is taken apart into factors, and each factor has to be needed: somewhere only that factor is 0, and there the answer is wrong. Nibla shows that with algebra, or by putting in numbers. If it can't, the equation is `unsupported`. So (x²+a²+b²)/(x-1)=0 has no solution with `a^{2}+b^{2}\ne0`, but (x²+a²+b²)/(x-a)=0 is refused: with a=b=0 it has no solution either.
- A factor is left out if it can be shown that it is never 0, such as a²+1, or that the answer stays right where it is 0. 1/k·1/(x-1)=0 has no solution for any k, so k isn't mentioned.
- When x cancels, as in x/x=1, the outcome is `infinite`, and `assuming` also says which x are not allowed.

What it refuses although there is an answer, or says too much about:

- Some conditions that are needed, because it can't show it. It doesn't find every factor, so it refuses (a²+b²)(a+b-1)(x²+1)/(x-2)=0. Numbers that make a condition 0 often have to be exact, so it refuses (x²+(a³-a-1)²)/(x-1)=0.
- A condition that another one already covers. It sees that a²+b² can't be 0 when a isn't, and leaves it out. But it refuses (a-1)²+(b-1)² next to a-1.
- Equations without the unknown under a division don't get this check. (x²+1)/k=0 and k²x²+1=0 still ask for `k\ne0`, which changes nothing.
- Next to a root such as √2, the same condition can be there twice in two forms.

Not there yet: an unknown under a division in a system or in the inverse of a matrix with roots, an unknown in a root, letters in a cubic that isn't one of the easy kinds, other irrational coefficients in cubics, and polynomials of degree above 10 that need splitting.

## Calculus

It lives in `src/calculus/`. Compute Engine finds most answers, but nothing it says is trusted:

1. `read.mjs` reads the line, because Compute Engine misreads some LaTeX without a warning.
2. `engine.mjs` passes the tree on, and turns the answer back into a tree. `waves.mjs` does products such as e²ˣsin(3x), which Compute Engine gives up on.
3. `write.mjs` writes the answer, and our own reader reads it back.
4. `check.mjs` decides whether what was read back is right. It shares no code with Compute Engine.

| Answer | How it is checked |
| --- | --- |
| Derivative | Against our own derivative (`differentiate.mjs`), at 32 numbers of very different sizes, and 1,200 more if fewer than five of those settle it. Other letters get every mix of plus and minus |
| Integral | Our own derivative of the answer must give back the function, at the same numbers |
| Definite integral | First, every place where the function could break is found and looked at closely. Then the answer is checked against the area added up in small slices (`quadrature.mjs`) |

If another letter could decide whether an area exists, as a does in 1/(x-a) from 3 to 4, the answer is refused, because trying a few values of a can't show where it goes wrong. The exception is e^{-st} and its relatives out to infinity, where the rule is known: they need s>0. When an answer is right except where a letter is 0, `assuming` says so.

If the numbers can't settle it, the answer is `unsupported`. One line gets 5 seconds at most, then it is `too-big`. Checking with numbers isn't a proof, but a wrong answer would have to agree to about nine digits in every place that was tried.

Things people write in two ways are `ambiguous`: `\sin x/2`, `\sin(x)^2`, `\sin^{-1}(x)`, `\log x` without a base, `\frac{d}{dx}x^2+3x`, and d/dx of something with a y in it, because y could depend on x. The same goes for ∫v dt. A dx that is left over is refused too. Angles are in radians, as calculus needs. The step checker reads without calculus, so it still answers `unsure` for all of this.

Not there yet: integrals inside integrals, ∂, limits, letters as the limits of something that can break in between, such as 1/x from a to b, and integrals that Compute Engine doesn't find, such as √(a²-x²), 1/√(x²-1), e^{√x}, ln(x²+1), 1/(1+cos x) and x sec²(x).

[Decision 9](../docs/adr/0009-compute-engine-finds-we-check.md) explains why it works this way.

To use the reader or the exact values directly, as the step checker will, put the work inside `attempt()` from `attempt.mjs`. It limits how long the math may take and turns failures into a `problem`.

[Decision 6](../docs/adr/0006-our-own-exact-arithmetic.md) explains why we didn't use Compute Engine for this part.
