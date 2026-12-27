# The checker stays quiet about habits, not only about doubts

[Decision 2](0002-a-slip-needs-proof.md) says a slip needs numbers that prove it. While building the step checker we found that proof isn't enough. Students write many lines that are false if you take the equals sign at its word, yet nothing is wrong with the work. A mark there would be a false alarm to the writer, however good the proof.

So the checker also stays quiet when the step looks like one of these habits:

| Habit | Example |
| --- | --- |
| Rounding without saying so | 2/3, then `=0.67` |
| Dividing by a letter that is surely not zero | ax = a²b, then x = ab |
| Lengths, speeds and masses above zero | v² = 2gh, then v = √(2gh) |
| A condition kept in the head | \|x-3\|, then `=x-3` |
| Using C again for 2C | y = 2x+2C, then y = 2x+C |
| Writing the next equation or answer below | x+y = 5, then x-y = 1. Or x = 3, then x = 5 |
| An equals sign before a derivative | x³, then `=3x²` |

## Consequences

It misses some real slips, such as √(16t²) = 4t when t could be negative. A miss costs less than a false alarm. Each habit is one small rule in `math/src/checker/quiet.mjs`, so one can be loosened when real homework shows that it hides too much.

With only one letter, a lost solution is still a slip: x² = 25, then x = 5.
