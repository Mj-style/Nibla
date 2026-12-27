# Nibla's shared formats

Three formats every team relies on: a saved **page**, a **line** of math, and a **hint**. A team can build against these before the other teams finish.

| Format | Written by | Read by | Schema |
| --- | --- | --- | --- |
| Page | Core, iPad | Chrome site, backup, sync | [page.schema.json](page.schema.json) |
| Line | Handwriting, iPad (typed math), calculator | Checker, calculator | [line.schema.json](line.schema.json) |
| Hint | Checker | iPad, Chrome site, test sets | [hint.schema.json](hint.schema.json), [check.schema.json](check.schema.json) |

Everything is JSON, so Swift, Rust, JavaScript and a person can all read it. The schema files are the exact rules, and this page explains them. [examples/](examples/) has a page of each kind.

To test the formats: `npm ci && npm test`. To check your own page: `node validate.mjs page.json`.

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
- **Open a newer version for viewing only.** Never save over it.

The schemas are stricter than this on purpose. They describe what today's code may write, so a misspelled field fails a test. Don't use them to reject pages when opening them.

## A page

A page stores its size, paper, ink, lines of math and hints. It doesn't store its notebook, folder, tags or position among other pages, because those belong to the library. Whether pages scroll separately or together is still open, and nothing here depends on it.

- **`size`** is `null` for an endless whiteboard. Positions there can be negative.
- **`paper`** is either plain (a color and a pattern) or one page of a PDF or image. Files are named by their SHA-256 fingerprint, so a 500-page PDF is stored once, not 500 times.
- **PDF pages** are placed as a reader shows them: cropped to the crop box, rotated, then stretched to fill `size`. This is what makes exported ink line up.
- **`bookmark`** is there only if the page is bookmarked. Its `note` may be empty.
- **`items`** are what's drawn, back to front. Version 1 has only strokes. Images, text boxes and shapes will be new kinds of item.
- **Typed and calculated lines** are drawn under the items, so the writer can write on top of them.

### Strokes

A stroke stores what the pen did, before any smoothing. The handwriting reader needs the real movement, and we can improve smoothing later without touching old notes.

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

Only `x`, `y` and `t` are required, because a finger or mouse has nothing else to give. Without a `width` channel, the whole stroke uses the stroke's own `width`. Saving the drawn width means old notes keep their look if we adjust a pen later.

- **Precise eraser:** delete the stroke and add the leftover pieces as new strokes with new ids. Each piece keeps its real `start` time.
- **Moving or resizing:** rewrite the points and keep the id.
- **After either one:** update the lines and hints that used those strokes.

### What this doesn't settle

How the core arranges pages on disk is the core team's choice. It may use a database and save one stroke at a time, as long as a page comes out in this format with nothing lost.

## A line of math

| `source` | What it is | Must have |
| --- | --- | --- |
| `handwritten` | Strokes grouped into a line | `strokes`. `reading` arrives once it has been read |
| `typed` | Math typed by the writer | `place`, `reading` |
| `calculated` | An answer the writer asked for and kept | `place`, `reading`, `asked`, `follows` |

- **`follows`** lists the lines this one comes from. It's empty when a new problem starts. It can name two lines, for example when adding two equations. Add `page` if the line is on another page.
- **`asked`** says what the writer asked for, such as `solve` or `integrate`. Nibla never calculates unasked, so an answer without it is invalid. A faint answer the writer hasn't kept isn't saved.
- **Answers are exact.** Save `\frac{1}{8}`, and work out 0.125 only when the writer taps. If there is no exact form, start with `\approx`.

### The reading

- **`latex`** is what Nibla uses now.
- **`original`** is what the reader first said. It's kept only when the writer corrects it.
- **`symbols`** links each piece of the LaTeX to its strokes, with how sure the reader was and what else it could be. `settled` means the writer confirmed it. If a line is read again, keep settled symbols whose strokes haven't changed.

A range such as `[2, 3]` marks part of the LaTeX. It counts characters from 0 and leaves out the end, so in `2x+6` it means `+`. LaTeX here is **plain ASCII only**, because Swift, Rust and JavaScript count other characters differently. Write `\le`, not `≤`.

### Which LaTeX to write

[examples/latex.json](examples/latex.json) lists forms Compute Engine reads correctly, and the tests run every one. Leave out `$` signs. For ODEs write `y(x)`, not plain `y`.

It also lists **traps**, which the engine misreads. Three are misread without any error, so the math team must handle them before checking anything:

| Written | What the engine does |
| --- | --- |
| `x=\pm2` | Reads 0 give or take 2, as a measurement |
| `a(b+c)` | Reads a function called a |
| `\vec{a}\times\vec{b}` | Reads the same as a dot product |
| `=2x+6` | Reports an error |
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

A hint can't exist without numbers that prove it. `values` holds the number tried for each variable, and `from` and `to` hold what each side came to:

> 2(x-3) = 10, then 2x+6 = 10. Try x = 8: the first line gives 10 = 10, but the second gives 22 = 10.

There are two ways to prove a slip:

- **The line says something false.** Every line in `from` is true for those numbers, and the new line is false. This also catches a lost solution: x² = 4, then x = 2, fails at x = -2.
- **The value changed.** The new line is a bare expression or starts with a relation such as `=`. Its first value doesn't fit the last value of the line before.

The other direction isn't a slip. Going from x = 2 to x² = 4 is a true step, even though it adds a solution.

### What the writer reads

- **First tap:** `parts`, the pieces that broke, in either line. It's empty if the checker can't tell.
- **Second tap:** `reason`, a short code. The app turns it into words, so wording can change without touching the checker.
- **Only if asked:** `fix`, a corrected line.
- **`dismissed`** is set when the writer waves the hint away, and the mark stays gone.

| `reason` | Meaning |
| --- | --- |
| `sign` | A plus or minus flipped |
| `expansion` | Brackets multiplied out wrongly |
| `arithmetic` | Numbers added or multiplied wrongly |
| `moved-term` | A term crossed the equals sign without changing sign |
| `lost-solution` | A solution disappeared |
| `other` | Proven wrong, cause unknown |

Checker versions 25 and up will add more. An app that meets a code it doesn't know treats it as `other`.
