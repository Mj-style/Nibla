# What the app says about an answer

**Proposed. MananJ has not approved these words yet.**

The calculator returns codes, listed in [math/README.md](../math/README.md#what-you-get-back). These are the words the app shows for them. Each is at most 60 characters, not counting math put in place of `{…}`. The answer itself is always shown as math, so most answers need no words at all.

## When there is an answer

| Code | When | On the page | VoiceOver adds |
| --- | --- | --- | --- |
| `one` | | nothing | nothing |
| `several` | | nothing | `{n} answers` |
| `several` | An answer has a letter in it, as in x = a or x = -a | nothing | `Up to {n} answers` |
| `none` | | `No solution` | nothing |
| `not-real` | The `reason` that comes with `none` | `No real solutions` | nothing |
| `infinite` | `latex` is null, as in x = x | `Any number works` | nothing |
| `infinite` | `latex` has an answer, as in x = 3 - y | `Any number works for {free}` | nothing |

- `{n}` is the number of answers, which is one more than the number of `\lor` in `latex`.
- "Up to", because x = a and x = -a are the same number when a is 0.
- `{free}` is the `free` list with commas: "Any number works for y, z".

These can come with any answer:

| When | On the page |
| --- | --- |
| `assuming` isn't empty | `Assuming {conditions}` |
| `latex` has `\approx` in it | `Rounded` |

- `{conditions}` is the `assuming` list as math, with "and" between two, and commas and a last "and" between more: "Assuming a ≠ 0 and b² - 4ac ≥ 0".
- Only "Rounded", without a number of digits. Roots get ten digits, or more when two are close. Areas can get fewer.
- `decimal` needs no words, because its ≈ sign already says it is rounded. When it is null, a tap does nothing. The calculator doesn't say why it is null, so the app must not guess.

## When there is no answer

| Code | On the page |
| --- | --- |
| `ambiguous` | `This can be read in two ways` |
| `unreadable` | `Unfinished, or a symbol is out of place` |
| `unsupported` | `Nibla can't do this math yet` |
| `undefined` | `This has no value` |
| `not-real` | `No real number answers this` |
| `too-big` | `Too much to work out` |
| `not-an-expression` | `This needs math without an = sign` |
| `not-an-equation` | `This needs an = sign to solve` |
| `not-linear` | `Nibla can't solve lines like this yet` |
| `not-a-matrix` | `This needs a matrix` |
| `sizes` | `The matrix sizes don't fit together` |
| `no-inverse` | `This matrix has no inverse` |
| `depends` | `Solvable only for some values of the letters` |
| `nothing-to-solve` | `There is no letter to solve for` |

- `not-real` is also a `reason`, above. As a problem it is for math such as √-4, where nothing was solved.
- `too-big` also covers math that ran out of time, so the words don't say that the number is large.
- `not-linear` can be a product such as xy = 1 or a letter under a division such as 2/x = 4. The words fit both. If the result has `at`, the app points at that place.

## Laying it out

- **Several long roots:** break the line only after "or" (`\lor`), and line the roots up under each other. Never cut one off with "…", because a missing root looks like a wrong answer.
- **Conditions:** always show them, in full, on the line below the answer if they don't fit beside it. Without them the answer is not true.
- **Order below the answer:** conditions first, then "Rounded".

## For MananJ to decide

1. Are the words right? Change any of them here, and the test below checks the length.
2. Should "2 answers" also be on the page? We suggest not, because the roots can be seen.

`math/test/solve-words.test.mjs` checks that every code has words and that none is too long.
