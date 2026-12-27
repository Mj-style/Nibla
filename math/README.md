# Nibla's calculator

Takes lines of typed math and what the writer asked for, and gives an exact answer or says why it can't. It is plain JavaScript with nothing to install, so it should run both in Chrome and in the JavaScript engine that every iPad has. We haven't tried it on an iPad yet.

```js
import { calculate } from './src/calculate.mjs';

calculate({ lines: ['\\frac{1}{4}+\\frac{1}{8}'], asked: 'simplify' });
// { latex: '=\\frac{3}{8}', decimal: '=0.375', assuming: [] }

calculate({ lines: ['x+y=3', 'x-y=1'], asked: 'solve' });
// { outcome: 'one', latex: '\\begin{cases}x=2\\\\y=1\\end{cases}', decimal: null, free: [], unknowns: ['x', 'y'], assuming: [] }
```

To test it: `npm test`. To compare it with SymPy on random problems: `pip install -r test/requirements.txt`, then `python test/compare_with_sympy.py 3000`.

## What you get back

| Field | Meaning |
| --- | --- |
| `latex` | The exact answer, ready to save as the `reading` of a calculated line. `null` when there is nothing to write, such as no solution |
| `decimal` | What to show when the writer taps. Starts with `\approx` if rounded to ten digits. `null` if the answer is whole or has letters |
| `assuming` | What must be true for the answer to hold, such as `x-1\ne0` after canceling x-1 |
| `outcome` | For `solve`: `one`, `none` or `infinite` |
| `unknowns`, `free` | For `solve`: the letters solved for, and those that can be anything |

`solve` picks the unknowns itself, because Nibla never asks the writer to define a letter. If any of u to z appear, those are the unknowns and other letters are fixed numbers, as in kx+y=1. Otherwise every letter is an unknown. For a single equation, `variable` overrides this.

When there is no answer, you get `problem`, the `line` it is on, and usually `at`, its place in that line's LaTeX:

| `problem` | Meaning | Example |
| --- | --- | --- |
| `ambiguous` | People read this in two ways | `6/2(1+2)`, `2\frac{1}{2}`, `x^10`, `f(x)` |
| `unreadable` | Unfinished or misplaced symbols | `2+` |
| `unsupported` | Real math that Nibla can't do yet | `\sin(x)`, `\sqrt{x}`, `i` |
| `undefined` | It has no value | `\frac{1}{0}`, `0^{0}` |
| `not-real` | Only complex numbers would answer it | `\sqrt{-4}` |
| `too-big` | Too large to write out or work through | `9^{9^{9}}` |
| `not-an-expression`, `not-an-equation` | The wrong kind of line for what was asked | `simplify` on `x=2` |
| `not-linear` | A system that isn't made of linear equations | `x^{2}=4` |
| `nothing-to-solve` | No letters | `2=2` |

## How it works

1. `read.mjs` turns LaTeX into a tree, and refuses anything unclear.
2. `evaluate.mjs` works the tree out exactly, using `value.mjs`.
3. `linear.mjs` reduces systems row by row.
4. `write.mjs` turns the result back into LaTeX, and `decimal.mjs` makes the decimal.

An exact value is one sum divided by another, where each sum is made of letters, π, e and roots such as √2. `polynomial.mjs` keeps every root in its simplest form. In that form a number is zero only if nothing is left of it, so the engine always knows whether a pivot is zero.

[Decision 5](../docs/adr/0005-our-own-exact-arithmetic.md) explains why we didn't use Compute Engine for this part.
