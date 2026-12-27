# Test sets

The math that Nibla's versions are tested on. Each `.jsonl` file holds one JSON record per line.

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

## Remaking and checking

```
pip install -r requirements.txt
python -m pytest
python tools/make_problems.py
python tools/check.py
```

SymPy works out each answer. `check.py` then tests the saved answer another way, such as adding up slices of an integral or putting a solution back into its equation.
