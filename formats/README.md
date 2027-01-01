# Nibla's shared formats

Three formats every team relies on: a saved **page**, a **line** of math, and a **hint**. A team can build against these before the other teams finish.

| Format | Written by | Read by | Schema |
| --- | --- | --- | --- |
| Page | Core, iPad | Chrome site, backup, sync | [page.schema.json](page.schema.json) |
| Line | Handwriting, iPad (typed math), calculator | Checker, calculator | [line.schema.json](line.schema.json) |
| Hint | Checker | iPad, Chrome site, test sets | [hint.schema.json](hint.schema.json), [check.schema.json](check.schema.json) |

Everything is JSON, so Swift, Rust, JavaScript and a person can all read it. The schema files are the exact rules, and this page explains them. [examples/](examples/) has a page of each kind.

To test the formats: `npm ci && npm test`. To check your own page: `node validate.mjs page.json`.

- `validate.mjs` finds mistakes in how a page or hint is put together, such as a hint that leaves out a line it depends on. It doesn't redo any math.
- `proof.mjs` redoes the math in a hint's proof, and rejects the `unsure` cases below. **The math team must run every hint its checker makes through both.**
- `derivative.mjs` finds derivatives and small changes written with a d, such as `dx`. The step checker and `proof.mjs` share it. It doesn't look for `\partial`, `\int`, `\over` or `y'`: `proof.mjs` has its own list of those, and the step checker can't read them.

## Rules for all three

- **Lengths** are whole numbers in hundredths of a point, and a point is 1/72 inch. US Letter is 61200 × 79200. Whole numbers don't pick up rounding errors when a page is saved many times.
- **Positions** start at the top left. x grows to the right and y grows downward.
- **Times** are milliseconds since 1970, in UTC.
- **Colors** are `#rrggbbaa`, where the last two digits are opacity.
- **Ids** are lowercase UUIDs, and nothing on a page shares one. An id never changes and is never reused. Undo, hints and later sync depend on this.

### Changing a format later

`version` is 1. Raise it only when an app that knows the old version would get the page wrong. A new optional field, a new kind of item, a new `reason` or a new `asked` value doesn't need a new version.

So an app that reads a page must:

- **Keep what it doesn't know.** If a page holds an unknown field or item, save it back unchanged.
- **Read `version` first.** Open a newer version for viewing only, and never save over it. If it can't be drawn, say that it needs a newer Nibla.

A new value for `tool`, `dash`, `pattern`, `source` or the paper's `kind` does need a new version, because an older app couldn't draw it.

Every app that saves pages needs a test that opens [from-a-newer-app.json](examples/from-a-newer-app.json) and saves it back with nothing lost.

The schemas are stricter than this on purpose. They describe what today's code may write, so a misspelled field fails a test. Don't use them to reject pages when opening them.

## A page

A page stores its size, paper, ink, lines of math and hints. It doesn't store its notebook, folder, tags or position among other pages, because those belong to the library. Pages scroll one after another, and the app handles that.

- **`size`** is `null` for an endless whiteboard. Positions there can be negative.
- **`paper`** is either plain (a color and a pattern) or one page of a PDF or image. Files are named by their SHA-256 fingerprint, so a 500-page PDF is stored once, not 500 times.
- **More templates** should be stored as file paper, one PDF each, so new ones never need a new version.
- **`margin`** is there only if plain paper has a margin line. It's one line from the top edge to the bottom, in its own color, with its center `x` from the left edge. Draw it over the pattern and under the items. Any pattern may have one, even blank, but an endless whiteboard can't. To change only a color or pattern, edit the paper the page has, or the margin line is lost. New pages get their `paper` from [white paper with blue lines and a red margin](examples/lined-with-margin.json), until the writer picks another default.
- **Where the pattern sits:** ruled lines are at every multiple of `spacing` from the top, but not on the page's edges. Grid columns do the same from the left, and dots sit where the two would cross. Ruled, grid and margin lines are 0.5 pt thick and dots are 1.5 pt across, until the screen design settles it.
- **PDF pages** are placed as a reader shows them: cropped to the crop box, rotated, then stretched to fill `size`. This is what makes exported ink line up.
- **`bookmark`** is there only if the page is bookmarked. Its `note` may be empty.
- **`items`** are what's drawn, back to front. Version 1 has strokes, and entries that say where each typed or calculated line sits. Images and text boxes will be new kinds of item.

### Strokes

A stroke stores what the pen did, before any smoothing. The handwriting reader needs the real movement, and we can improve smoothing later. Smoothing belongs in the shared Rust core, so the iPad and Chrome draw the same ink.

`points` has one list per channel. Each list holds its first value, then the difference from one point to the next: `[9000, 210, -10]` means 9000, 9210, 9200.

| Channel | Meaning | Range |
| --- | --- | --- |
| `x`, `y` | Position | |
| `t` | Milliseconds since `start`. Begins at 0 | |
| `force` | Thousandths of the hardest press the device can measure | 0 to 1000 |
| `altitude` | Degrees between the pen and the screen. 90 is upright | 0 to 90 |
| `azimuth` | Direction the pen leans, in degrees clockwise from the x axis | 0 to 359 |
| `roll` | How far the pen is turned about its own length, in degrees | -180 to 180 |
| `width` | Width as drawn, when it varies along the stroke | |

Only `x`, `y` and `t` are required, because a finger or mouse has nothing else to give. Without a `width` channel, the whole stroke uses the stroke's own `width`. Saving the drawn width means a viewer doesn't need to know how each pen turns force into thickness.

- **Precise eraser:** delete the stroke and add the leftover pieces as new strokes with new ids. Each piece keeps its real `start` time.
- **Moving, resizing or snapping to a shape:** rewrite the points and keep the id. A snapped fraction bar stays a stroke, so it still belongs to its line.
- **After any of these:** update the lines and hints that used those strokes.

### What this doesn't settle

How the core arranges pages on disk is the core team's choice. It may use a database and save one stroke at a time, as long as a page comes out in this format with nothing lost.

## A line of math

| `source` | What it is | Must have |
| --- | --- | --- |
| `handwritten` | Strokes grouped into a line | `strokes`. `reading` arrives once it has been read |
| `typed` | Math typed by the writer | `place`, `reading` |
| `calculated` | An answer the writer asked for and kept | `place`, `reading`, `asked`, `follows` |

- **`follows`** lists the lines this one comes from. It's empty when a new problem starts. Add `page` if the line is on another page. Order matters:
  - The line directly before comes first. For `=10`, that's the line it continues.
  - Lines that define a variable used here, such as `a=5`, come after it. Without them, the checker would try other values of `a` and wrongly call `2a = 10` a slip.
  - For A × B, A comes first.
- **`asked`** says what the writer asked for, such as `solve`, and `variable` says for which variable. Nibla never calculates unasked, so an answer without it is invalid. A faint answer the writer hasn't kept isn't saved.
- **`assuming`** lists the conditions an answer needs, and all of them must be true. Simplifying (x²-1)/(x-1) to x+1 needs `x-1\ne0`. Write each one with `=`, `<`, `>`, `\le`, `\ge` or `\ne`, and leave the list out when there are none.
- **Answers are exact.** Save `\frac{1}{8}`, and work out 0.125 only when the writer taps. If there is no exact form, start with `\approx`.

| `asked` so far | Meaning |
| --- | --- |
| `simplify` | Write it more simply |
| `solve` | Find the values that make it true |
| `determinant`, `inverse`, `row-reduce` | The matrix operations |
| `differentiate`, `integrate` | The derivative or integral by `variable`. An integral ends in `+C` |

### The reading

- **`latex`** is what Nibla uses now.
- **`original`** is what the reader first said. It's kept only when the writer corrects it.
- **`symbols`** links each piece of the LaTeX to its strokes, with how sure the reader was and what else it could be. `settled` means the writer confirmed it. If a line is read again, keep settled symbols whose strokes haven't changed.

A range such as `[2, 3]` marks part of the LaTeX. It counts characters from 0 and leaves out the end, so in `2x+6` it means `+`. LaTeX here is **plain ASCII only**, because Swift, Rust and JavaScript count other characters differently. Write `\le`, not `≤`.

### Which LaTeX to write

[examples/latex.json](examples/latex.json) lists forms Compute Engine reads correctly, and the tests run every one. Leave out `$` signs. For ODEs write `y(x)`, not plain `y`.

It also lists **traps**, which the engine misreads. Four are misread without any error, so the math team must handle them before checking anything:

| Written | What the engine does |
| --- | --- |
| `x=\pm2` | Reads 0 give or take 2, as a measurement |
| `a(b+c)` | Reads a function called a |
| `\vec{a}\times\vec{b}` | Reads the same as a dot product |
| `\frac{dy}{dx}=2x` | Treats y as a constant, so the left side becomes 0 |
| `=2x+6`, `\approx0.5` | Reports an error, because the left side is missing |
| `\nabla f` | Reports an error |

## A hint

The checker gets one **step** and gives one verdict:

| `verdict` | Meaning | What the writer sees |
| --- | --- | --- |
| `holds` | The step is right | Nothing |
| `unsure` | The checker can't tell | Nothing |
| `slip` | Proven wrong, with a `hint` | A mark in the margin |

A step quotes the LaTeX of each line, so a hint can tell when it's out of date. **If a quoted line has changed, delete the hint.** Only hints are saved on the page. A hint goes on the page that holds the step's last line.

### The proof

A hint can't exist without numbers that prove it. `values` holds the number tried for each variable, or for a name like `f(x)`. `from` and `to` hold what each line came to:

> 2(x-3) = 10, then 2x+6 = 10. Try x = 8: the first line gives 10 = 10, but the second gives 22 = 10.

**A step is a slip when, for some numbers, every line in `from` is true and the new line is false.** A bare expression such as `2(x+3)` is neither, so it only has to have a value. A line that starts with `=` borrows its left side from the last side of the first line in `from`.

This also catches a lost solution: x² = 4, then x = 2, fails at x = -2. The other direction isn't a slip. Going from x = 2 to x² = 4 is a true step, even though it adds a solution.

Each line is written as a list of relations, and each relation as the values of its sides:

| Line | Numbers | Written as |
| --- | --- | --- |
| `2x+6=10` | x = 8 | `[["22", "10"]]` |
| `x=3\lor x=-2` | x = -3 | `[["-3", "3"], ["-3", "-2"]]`, and one must be true |
| A `cases` system | | The same, and all must be true |
| `=10=11` after `2a` | a = 5 | `[["10", "10", "11"]]`, starting with the borrowed 10 |

### When to answer `unsure`

One false alarm costs more trust than one missed slip, so the checker stays quiet in all of these:

| Case | Example |
| --- | --- |
| The new line is a bare expression | `x=2`, then `x^{2}+1` |
| A bare expression, or a line that starts with a relation, is followed by a full equation | `x^{2}-4`, then `x^{2}-4=0`. `=(x-2)(x+2)`, then `(x-2)(x+2)=0` |
| The new line starts with a relation, and the first line in `from` is an inequality, or an equation whose left side is more than a name like `y` or `f(x)` | `2x+6=10`, then `=2x` |
| The new line has a variable that `from` doesn't | `2x+6=10`, then `y=x+1` |
| The new line loses a variable. This is fine when `from` has several lines or a system | `y=2x+3`, then `x=0` for an intercept. `x^{2}+1`, then `=2^{2}+1` |
| The new line swaps two variables | `y=2x+3`, then `x=2y+3` for an inverse |
| Any line has a derivative, integral, limit or cross product. Versions 33 to 36 will add these | `y=x^{2}`, then `\frac{dy}{dx}=2x`. `d(x^{2})`, then `=2x\,d x`. But `d(x+1)` is a product, and `d(t)=` at the start of a line names a function if the rest has a t or no letters at all |
| The page defines a variable in the step, but `follows` doesn't name that line | `a=5` higher up |
| A side has no real value, such as division by zero. Use complex numbers only if the work has an i | `x^{3}=8` has complex roots, so ignore them |
| The numbers can't be written exactly | A solution of `x^{5}-x-1=0` |
| The slip is inside a line that follows nothing | `2(x-3)=2x-3` on its own |

A definition counts by its letter alone, so an unlinked `y_{1}=5` also matters to a step that uses only `y`, and `n=3` to one that uses `a_{n}`. An equation such as `y(y-3)=10` doesn't say what `y` is. These count too: a definition in a list (`b=3,a=5`), and a letter and a number on either side of an equals sign (`5=a`, `a=\pm2`, `a=2\lor a=3`, `a\approx5`, or a row of a system). An answer worked out in its own line doesn't count, because it belongs to that problem: `2x=6\Rightarrow x=3`, `\therefore x=3`, or `2x=6,\ x=3`, where the value solves the equation beside it. `definitions` in `latex.mjs` has the rule.

**Work further up** matters too. From √(x+2) = x, a writer may reach (x-2)(x+1) = 0 and then rightly drop x = -1. So `earlier` lists every full equation or inequality above `from` in the same work, and the numbers must make those true as well. After one slip, later steps often become `unsure` until it's fixed.

**Conditions** carry over. If any line above in the same work is an answer with `assuming`, copy its conditions into the step's own `assuming`. Numbers that break one can't prove a slip.

**Separate cases** need care. After x² = 4, a writer may put x = 2 on one line and x = -2 on the next. When several lines follow the same lines, `beside` lists the others, and it's a slip only if they are all false too. When such a line is added, check its neighbors again, because an earlier hint may no longer be true.

These rules miss some real slips on purpose. They can be loosened later without changing the format.

### What the writer reads

- **The mark:** `size` is `tiny` when one small fix, such as a sign or a number, makes the step right, and `big` otherwise. The app draws a triangle or a circle. If `size` is missing, treat the slip as `big`.
- **First tap:** `parts`, the pieces that broke, in either line. It's empty if the checker can't tell.
- **Second tap:** `reason`, a short code. The app turns it into words, so wording can change without touching the checker.
- **Only if asked:** `fix`, a corrected line.
- **Only one hint per line.** The checker gives it a new id.
- **`dismissed`** is set when the writer waves the hint away, and the mark stays gone.

| `reason` | Meaning |
| --- | --- |
| `sign` | A plus or minus flipped |
| `expansion` | Brackets multiplied out wrongly |
| `arithmetic` | Numbers added or multiplied wrongly |
| `moved-term` | A term crossed the equals sign without changing sign |
| `lost-solution` | A solution disappeared |
| `inequality-direction` | An inequality should have turned around |
| `other` | Proven wrong, cause unknown |

Checker versions 25 and up will add more. An app that meets a code it doesn't know treats it as `other`.
