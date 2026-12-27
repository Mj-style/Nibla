# Our own exact arithmetic, and a strict reader

Versions 6 and 7 use a small calculator engine we wrote, in [math/](../../math/README.md), instead of Compute Engine. The plan assumed Compute Engine for everything. It is still the choice for calculus in version 12.

We tried Compute Engine 0.238.0 on about 100 typed problems on 2026-12-27. It got ordinary ones right, but four things break our product rules:

| Typed | What Compute Engine gives | What we need |
| --- | --- | --- |
| `\frac{1}{3}+0.5` | 0.8333… | The exact 5/6 |
| `6/2(1+2)` | 1, without a warning | Say that it can be read two ways, because others get 9 |
| 2x+4y=6 with x+2y=3 | `null` | Infinitely many solutions, x=3-2y |
| kx+y=1 with x+ky=1 | An answer that quietly divides by k | The answer, and that it needs k²≠1 |

Our engine stores roots in a form where a number is zero only if nothing is left of it. Row reduction needs that, because treating a tiny rounding error as a real number turns "no solution" into a wrong solution.

## Considered Options

- **Compute Engine with fixes around it**: less code of our own, but its misreadings give no error, so we would have to find each one ourselves.
- **SymPy**: right on all of these, but it needs Python inside the iPad app.
- **Our own engine in Rust**: possible later. JavaScript lets it sit next to Compute Engine, which is JavaScript too.

## Consequences

We own about 1,500 lines of math code, so it is compared with SymPy on thousands of random problems. The step checker can use the same reader and exact values. Sines, logarithms and roots of letters are refused until version 12.
