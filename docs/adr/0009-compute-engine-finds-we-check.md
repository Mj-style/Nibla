# Compute Engine finds calculus answers, and we check them

For derivatives and integrals, version 12 uses Compute Engine, as [decision 6](0006-our-own-exact-arithmetic.md) planned. Finding an integral takes hundreds of tricks, and it knows them. On 2026-12-28 it got all 200 problems in our test set right.

But a calculator that is wrong once isn't trusted again, and we can't review an engine that size. So it only makes suggestions. Checking an answer is much easier than finding one: to check an integral, differentiate it and see whether the function comes back. We do that ourselves, with numbers, in code small enough to read. An answer that fails, or that can't be checked, is never shown.

Compute Engine also never sees what the writer typed, because it misreads some LaTeX without a warning. Our strict reader reads it. Our reader also reads the finished answer back before the check, so a mistake in writing it down is caught too.

## Considered Options

- **Compute Engine alone**: least code, but its mistakes would reach the page.
- **Our own integrals only**: nothing to install, but far fewer integrals. We did write one kind ourselves, e²ˣsin(3x) and its relatives, because Compute Engine takes seconds to give up on them and differential equations are full of them.
- **SymPy**: knows the most, but it needs Python inside the iPad app.

## Consequences

- The app gets about 7 MB bigger (2.3 MB compressed), and starting the calculator takes about 0.3 seconds longer on a laptop, even for 2+3. We haven't measured it on an iPad.
- Some right answers are refused because they can't be checked, mostly functions that only have a value in a tiny gap.
- Checking with numbers isn't a proof. A wrong answer would have to agree to about nine digits in every place we try. Before review, that wasn't enough for areas with other letters in them, so those are now refused if a letter could decide whether the area exists.
- The step checker can later use the same check for versions 33 and 34. A slip still needs proof of its own.
