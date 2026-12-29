# What the app says about an answer

**Proposed. MananJ has not approved these words yet.**

The calculator returns codes, listed in [math/README.md](../math/README.md#what-you-get-back). These are the words the app shows for them. Each is at most 60 characters, not counting math put in place of `{…}`. The answer itself is always shown as math, so most answers need no words at all.

## When there is an answer

| Code | When | On the page | VoiceOver adds |
| --- | --- | --- | --- |
| `one` | | nothing | nothing |
| `several` | Every solution is a number, as in x = -2 or x = 2 | nothing | `{n} solutions` |
| `several` | A solution has a letter after its = sign, as in x = a or x = -a | nothing | `Up to {n} solutions` |
| `none` | There is no `reason` | `No solution` | nothing |
| `not-real` | `none` came with this `reason`. Shown instead of "No solution" | `No real solutions` | nothing |
| `infinite` | `latex` is null, as in x = x | `Any number works` | nothing |
| `infinite` | `latex` has an answer, as in x = 3 - y | `Any number works for {free}` | nothing |

- VoiceOver reads the answer and the words on the page, then adds the words in the last column.
- `{n}` is the number of solutions, which is one more than the number of `\lor` in `latex`.
- "Up to", because x = a and x = -a are the same number when a is 0. π and e are numbers, not letters, so x = -e or x = e is "2 solutions".
- `{free}` is the `free` list with commas: "Any number works for y, z".

These can come with any answer:

| When | On the page |
| --- | --- |
| `assuming` isn't empty | `Assuming {conditions}` |
| `latex` has `\approx` in it | `Rounded where you see ≈` |

- `{conditions}` is the `assuming` list as math, with "and" between two, and commas and a last "and" between more: "Assuming a ≠ 0 and b² - 4ac ≥ 0".
- "Where you see ≈", because one answer can mix rounded and exact solutions. (x - 1)(x³ - 3x + 1) = 0 has three rounded ones and x = 1.
- No number of digits. Solutions get ten digits, or more when two are close. Areas can get fewer.
- `decimal` needs no words. People expect a decimal to be rounded, but `latex` is normally exact, so there the app says it.
- When `decimal` is null, there is no decimal to show, and the app says nothing about it. The calculator doesn't say why, so the app must not guess.

## When there is no answer

| Code | On the page |
| --- | --- |
| `ambiguous` | `This can mean more than one thing` |
| `unreadable` | `Unfinished, or a symbol is out of place` |
| `unsupported` | `Nibla can't do this math yet` |
| `undefined` | `This has no value` |
| `not-real` | `This isn't a real number` |
| `too-big` | `Too much for Nibla to work out` |
| `not-an-expression` | `This needs an expression, not an equation or comparison` |
| `not-an-equation` | `This isn't a finished equation` |
| `not-linear` | `Nibla can't solve this kind of equation yet` |
| `not-a-matrix` | `This needs a matrix` |
| `sizes` | `This doesn't work with these matrix sizes` |
| `no-inverse` | `This matrix has no inverse` |
| `depends` | `For some values of the letters, this has no solution` |
| `nothing-to-solve` | `The letter to solve for is missing` |

- If the result has `at`, the app points at that place in the line.
- `ambiguous` also covers math where the letter to use isn't clear, such as the derivative of 3.
- `undefined` also covers an area with no end, so the words don't say "undefined", which courses keep for math such as 1/0.
- `not-an-equation` covers x + 2, but also a half-written x =, which has its = sign.
- `not-an-expression` covers x = 2, but also x > 2 and x ≈ 2.
- `sizes` can be about one matrix, such as the determinant of a 2×3 matrix.
- `depends` covers x + y = 1 with x + y = k, but also x = x + 1/k, which no k can solve. So the words don't promise a solution.
- `not-real` is also a `reason`, above. As a problem it is for math such as √-4, on its own or inside an equation.
- `too-big` also covers math that ran out of time, so the words don't say that the number is large.
- `not-linear` can be a product such as xy = 1 or a letter under a division such as 2/x = 4. The words fit both.

## Laying it out

- **Several long roots:** break the line only after "or" (`\lor`), and line the roots up under each other. Never cut one off with "…", because a missing root looks like a wrong answer. If one root alone is too wide, the writer can scroll it sideways.
- **Conditions:** always show them, in full, on the line below the answer if they don't fit beside it. Without them the answer is not true.
- **Order below the answer:** conditions first, then "Rounded where you see ≈".

## For MananJ to decide

1. Read the words in the tables. Which would you change?
2. Should "2 solutions" also be on the page? We suggest not, because the solutions can be seen.
3. Should "Rounded where you see ≈" be on the page, when the answer already has ≈? We suggest yes, because a student may miss the sign.

`math/test/solve-words.test.mjs` checks that every row and code has words, and that none is too long.
