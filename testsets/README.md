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
- **`proof`** is numbers that show the slip, in the shared format. Other numbers can be just as good. Some calculus, matrix and unit slips can't be shown that way, so they have `evidence` instead, such as two slopes that differ or a missing + C.
- **`fix`** is one right version of the line.
- **`rule`** says what "correct" means for that step. `tools/prover.py` has the exact test for each rule.
- **`note`** is the row operation written beside the matrix.
- **`adds_solutions`** marks correct steps whose second line has solutions the first doesn't, such as after squaring both sides.

### In `stay-quiet`

- **Correct work that looks wrong**, such as solving x² = 4 on two separate lines. `tempting` is the false proof a careless checker would give.
- **`half-written`** lines. Math alone can't tell that `x=1` is the start of `x=14`, so version 17 also has to watch the pen.
- **`misread`** lines, where one `symbol` was read as a lookalike. Version 19 should ask about that symbol.
- **`new-problem`** pairs, which aren't a step at all. When both use the same letter, only the page's layout can show that.

## Problems

| File in `problems/` | For version | Problems |
| --- | --- | --- |
| `arithmetic-and-systems` | 6 | 40 arithmetic, 60 linear systems |
| `matrices` | 7 | 25 each of determinant, inverse, product and row reduce |
| `derivatives-and-integrals` | 12 | 80 derivatives, 60 indefinite and 60 definite integrals |
| `graphs` | 21 | 50 functions, each with 81 reference points |
| `limits-series-eigen` | 27 | 30 limits, 30 series, 40 eigenvalue problems |
| `calculus-3` | 29 | 25 each of partials, gradients, double and triple integrals |
| `odes` | 30 | 100, some with starting values |
| `physics` | 38 | 100 word problems with worked answers |

`latex` is what the writer writes and `ask` is what they want done. There is usually more than one right way to write an answer, so compare values, not text:

| Field | How to compare |
| --- | --- |
| `answer`, `decimal` | The exact answer, and its value to 15 digits. `none` means it doesn't exist, and `infinity` means it grows without end. Nibla must show the exact form |
| `solutions` | `one` (see `answer`), `none`, or `infinitely-many` (`general` is one way to write them all) |
| `matrix` | Every entry, exactly |
| `samples` | The answer's value `at` some points |
| `changes` | For an indefinite integral, how much the answer changes between two points. The + C cancels out |
| `coefficients` | Taylor coefficients, from the constant term up to `degree` |
| `eigen` | Eigenvectors may be any multiple, or any basis when there are several, so check that A times the vector is the eigenvalue times the vector |
| `points` | Points on a graph. `null` means there is no point there |
| ODEs | Put your answer back into the equation, count its constants, and check `given` |
| `working`, `unit` | A physics answer worked out in full. `constants` lists the values it used |

## Big files

These are too big for the repository. The commands below always make the same files.

| File | For version | Make it | Check it |
| --- | --- | --- | --- |
| 500-page PDF, 35 MB | 8, 9 | `python tools/make_pdf.py test-book-500.pdf` | `python tools/check_pdf.py test-book-500.pdf` |
| 100,000-page library, 131 MB | 24 | `python tools/make_library.py library` | `node tools/check-library.mjs library` |
| 10,000-page library, 27 MB | 5, 15 | `python tools/make_library.py library --pages 10000` | The same |

- **The PDF** has dense graphs, full-page scans, and sideways, rotated and cropped pages. Crosshairs are printed at known places on every page. For version 9, draw ink on them, export, and see whether it's still on them in other readers. The start of `make_pdf.py` explains the list that comes with it.
- **The library** comes with searches and exactly which pages each must find. A search finds a page or notebook when every word matches a whole word there, ignoring capitals. Trash is counted apart, because whether search should show it isn't decided. Page order, folders and tags are in `library.json`, which is our own layout until the core team settles theirs. It also has a 200-page notebook full of ink, for scrolling in version 4.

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
- **To see whether a checker only learned these examples,** make fresh ones of the same kinds: `python tools/make_steps.py --seed 2 --out /tmp/fresh`.
