# The checker stays quiet about habits, not only about doubts

[Decision 2](0002-a-slip-needs-proof.md) says a slip needs numbers that prove it. While building the step checker we found that proof isn't enough. Students write many lines that are false if you take the equals sign at its word, yet nothing is wrong with the work. A mark there would be a false alarm to the writer, however good the proof.

Twelve fresh reviewers found about 30 such habits that our generated test sets don't have. The checker stays quiet about them in three ways.

**1. The step is right somewhere sensible.** The writer may know more than the page says: that x is above 3, that a speed is positive, or that a is bigger than b. So the checker tries small, large, negative and fractional numbers. If the step is right everywhere in one such region, it isn't marked.

| Habit | Example |
| --- | --- |
| Lengths and speeds above zero | v² = 2gh, then v = √(2gh) |
| A condition kept in the head | \|x-3\|, then `=x-3` or `=3-x` |
| Dividing by a letter that surely isn't zero | ax = a²b, then x = ab |

**2. The step looks like a known habit.** Each one is a small rule in `quiet.mjs`, except rounding, which is in `points.mjs`, and approximations, which are in `series.mjs`.

| Habit | Example |
| --- | --- |
| Rounding without saying so | 2/3, then `=0.67`. 1000π, then `=3140` |
| Using C again for 2C | y = 2x+2C, then y = 2x+C |
| An equals sign before a derivative or integral | x³, then `=3x²` |
| Running on | 12·2, then `=24+1=25` |
| The next answer or case below | x = 3, then x = 5. x-2 = 0, then x+1 = 0 |
| Keeping the first terms of a series | 1/(1-x), then `=1+x+x²` |
| Letting a constant take in a minus sign | -y = x+c, then y = -x+c |
| Units | 2km+500m, then `=2.5km` |

**3. The new line has nothing in common with the old one.** x+y = 9, then x = 2y, is usually the second of two equations. With several letters, an equation is marked only if the checker can say what went wrong, or if part of the new line is right. F-mg = ma, then F+mg = ma, isn't marked either, because with only a sign changed it is probably another case. A formula with the same three letters and another one alone, such as F = ma then a = Fm, can still be marked.

## Consequences

A c or k that looks like a constant of integration hides some wrong signs: y = 2x-c, then 2x = y-c. A k that multiplies a letter doesn't, so y-kx = 4, then y = 4-kx, is a slip.

It misses some real slips. Examples are √(x²+4x) = x+2, which is right for huge x, 1/(1+x) = 1-x, which could also be the start of a series, (x²+3x+2)/(x²+1) = 3x+2, which is right to the last term near x = 0, √(16t²) = 4t when t could be negative, x² = y² with one root lost, and an answer within 15% of the right one when the step has decimals and the right one couldn't be written exactly. A miss costs less than a false alarm, and one rule can be loosened when real homework shows that it hides too much.

Losing only the last term of a power, as in (1+x)² = 1+2x, is still a slip, because that is the usual bad expansion. With only one letter, a lost solution is still a slip: x² = 25, then x = 5.
