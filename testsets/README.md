# Test sets

What Nibla's versions are tested on. Each `.jsonl` file holds one JSON record per line, and all the math is LaTeX in the [shared line format](../formats/README.md).

A program made everything here, so it only has the kinds of mistake we thought of. It doesn't replace real homework (version 14) or real handwriting (versions 13, 26 and 48).

## Steps

For the step checker. Each record has a `step`, in the shared format, and the right `verdict`.

| File in `steps/` | For version | Correct steps | Slips |
| --- | --- | --- | --- |
| `algebra-signs` | 16 | 500 | 300 |
| `algebra-equations` | 25 | 500 | 300 |
| `derivatives` | 33 | 300 | 200 |
| `integrals` | 34 | 300 | 200 |
| `row-operations` | 35 | 300 | 200 |
| `odes` | 36 | 200 | 150 |
| `units` | 37 | 60 | 60 |

Two more files test when Nibla should say nothing: `stay-quiet` has 600 lines where a mark is always wrong (versions 16, 17 and 19), and `may-miss` has 60 real slips the checker may let go.

### Scoring a checker

| `verdict` here | Passes if the checker says | Also report |
| --- | --- | --- |
| `holds` | `holds` or `unsure`. A mark is a false alarm, and fails the version | How many got `unsure`, because a checker that is never sure would pass too |
| `unsure` | `holds` or `unsure`, for the same reason | |
| `slip` | `slip`. A miss doesn't fail the version | How many were caught |
| `slip` with `"must_catch": false` | Anything | |

### Fields

- **`reason`** is the code from the shared hint format. **`mistake`** says more exactly what went wrong.
- **`proof`** is numbers that show the slip, in the shared format. Other numbers can be just as good. `formats/proof.mjs` turns down derivatives and integrals for now, so versions 33 and 34 have to extend it. Some calculus, matrix and unit slips can't be shown that way, so they have `evidence` instead, such as two slopes that differ or a missing + C.
- **`fix`** is one right version of the line.
- **`rule`** says what "correct" means for that step. `tools/prover.py` has the exact test for each rule.
- **`note`** is the row operation written beside the matrix.
- **`adds_solutions`** marks correct steps whose second line has solutions the first doesn't, such as after squaring both sides.

### In `stay-quiet`

- **Correct work that looks wrong**, such as solving x² = 4 on two separate lines. `tempting` is the false proof a careless checker would give.
- **`half-written`** lines, with the `finished` line beside them. Math alone can't tell that `x=1` is the start of `x=14`, so version 17 also has to watch the pen.
- **`misread`** lines, where one `symbol` was read as a lookalike, and `written` is what the writer really wrote. Version 19 should ask about that symbol. The LaTeX alone looks like a real slip, so give the checker the symbol's `at`, `score` and `others` as part of the line's reading.
- **`new-problem`** pairs of `lines`, which aren't a step at all. When both use the same letter, only the page's layout can show that.
- **`looked-up-value`** lines use a value set further up the page. The step leaves that line out on purpose, and `higher_on_the_page` has it.

`looks_like` is what a checker that sees only the text would say.

## Problems

| File in `problems/` | For version | Problems |
| --- | --- | --- |
| `arithmetic-and-systems` | 6 | 40 arithmetic, 60 linear systems |
| `matrices` | 7 | 25 each of determinant, inverse, product and row reduce |
| `derivatives-and-integrals` | 12 | 80 derivatives (some second), 60 indefinite and 60 definite integrals |
| `graphs` | 21 | 50 functions, each with 81 reference points |
| `limits-series-eigen` | 27 | 30 limits, 30 sums and Taylor series, 40 eigenvalue problems |
| `calculus-3` | 29 | 25 each of partials, gradients, double and triple integrals |
| `odes` | 30 | 100, some with starting values |
| `physics` | 38 | 100 word problems with worked answers |

`latex` is what the writer writes and `ask` is what they want done. There is usually more than one right way to write an answer, so compare values, not text. Allow a relative difference of 1e-9 (1e-8 for physics):

| Field | How to compare |
| --- | --- |
| `answer`, `decimal` | The exact answer, and its value. `none` means it doesn't exist, and `infinity` or `-infinity` means it grows without end. Nibla must show the exact form |
| `solutions` | `one` (see `answer`), `none`, or `infinitely-many` (`general` is one way to write them all) |
| `matrix` | Every entry, exactly |
| `samples` | The answer's value `at` some points |
| `changes` | For an indefinite integral, how much the answer changes between two points. The + C cancels out |
| `coefficients` | Taylor coefficients `around` a point, from the constant term up to `degree` |
| `eigen` | Eigenvectors may be any multiple, or any basis when there are several, so check that A times the vector is the eigenvalue times the vector |
| `points`, `window` | Points on a graph, and the part of it to show. `null` means there is no point there |
| `breaks` | Where a graph isn't joined up: an `asymptote`, a `hole`, or the `end` of the curve. For tan, n is any whole number |
| ODEs | Put your answer back into the equation, count its constants, and check `given` |
| `question`, `formula`, `working`, `unit` | A physics problem, worked out in full. `constants` lists the values it used, and `vector` is the torque before taking its size |

## Shapes

For turning a drawn shape into a perfect one. `tools/make_shapes.py` makes two files in `core/tests/shapes/`, because the core's tests read them. `tune` is for choosing the limits. `check` is only for measuring: its hand shakes in another way, and nobody may change a limit to suit its failures.

| `group` | In each file | Size | What should come out |
| --- | --- | --- | --- |
| `shapes` | 100 | 15 to 140 mm | The shape in `kind`, close to `points` |
| `letters` | 200 letters and digits | 3.5 to 12 mm tall | No shape |
| `big-letters` | 200 letters and digits | 12 to 60 mm tall | No shape, except that a big 0, O, o, D, l, I or 1 may be one |
| `signs` | 200 division signs, fractions, brackets and other math signs | 13 to 60 mm | No shape, and never an arrow |
| `others` | 100 spirals, stars, trapezoids and the like | 15 to 140 mm | No shape |
| `tiny` | 20 shapes | 1 to 9 mm | No shape |

Nothing shorter than 12.7 mm becomes a shape, so `letters` and `tiny` pass by size alone. `big-letters`, `signs` and `others` test the rules about shape. Every triangle has corners of at least 22 degrees, and every rectangle is at least a quarter as tall as it is wide.

## Big files

These are too big for the repository. The commands below make the same files each time, with the package versions in `requirements.txt`. Checking the PDF needs Poppler.

| File | For version | Make it | Check it |
| --- | --- | --- | --- |
| 500-page PDF, 32 MB | 8, 9 | `python tools/make_pdf.py test-book-500.pdf` | `python tools/check_pdf.py test-book-500.pdf` |
| 100,000-page library, 136 MB | 24 | `python tools/make_library.py library` | `node tools/check-library.mjs library` |
| 10,000-page library, 27 MB | 5, 15 | `python tools/make_library.py library --pages 10000` | The same |

- **The PDF** has dense graphs, full-page scans, and sideways, rotated and cropped pages. Crosshairs are printed at known places on every page. For version 9, draw ink on them, export, and see whether it's still on them in other readers. The start of `make_pdf.py` explains the list that comes with it.
- **The library** comes with searches and exactly which pages each must find. A search finds a page or notebook when every word matches a whole word there. Capitals don't matter, but accents do. Trash is counted apart, because whether search should show it isn't decided. Page order, folders, tags, stars and trash are in `library.json`, which is our own layout until the core team settles theirs. It also has a 200-page notebook full of ink, for scrolling in version 4.

## Remaking and checking

```
pip install -r requirements.txt
python -m pytest
python tools/make_steps.py && python tools/make_quiet.py && python tools/make_problems.py
python tools/check.py
cd ../formats && npm ci && cd ../testsets && node tools/check-proofs.mjs
```

- **SymPy** works out each problem's answer. `check.py` then tests the saved answer another way, such as adding up slices of an integral or putting a solution back into its equation.
- **Steps** are judged from the saved LaTeX, not from what the program meant to write. `check-proofs.mjs` repeats the algebra proofs in Compute Engine, a different math engine.
- **Square brackets**, as in `4x-[5x-(x-7)]`, are normal for students, but Compute Engine reads them as a list. `check-proofs.mjs` swaps them for round ones, and the step checker has to do the same.
- **To see whether a checker only learned these examples,** make fresh ones of the same kinds: `python tools/make_steps.py --seed 2 --out /tmp/fresh`.
