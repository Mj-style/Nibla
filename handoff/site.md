# Chrome site handoff

**Written:** 2026-12-28, by the Chrome viewer thread.

**Works:** the site opens one saved page, picked or dropped in, and shows its paper, ink and typed math. This is a first piece of version 32, which will open a whole library and export it. The file never leaves the computer: the site's rules in `index.html` block it from sending anything.

**To run it** (Node 22):

```
cd site
npm ci
npm test
node build.mjs "$(git rev-parse HEAD)" ../build/site
npx http-server ../build/site
```

The tests open a real Chrome. If it isn't in the usual place, put its path in `CHROME`. Opening `index.html` by double-clicking doesn't work, because Chrome blocks scripts split over several files there. Pages to try are in `formats/examples/`.

**How it fits together**

- `draw.mjs` turns a page into a list of shapes and never touches the browser, so most rules have quick tests.
- `view.mjs` puts the shapes on screen. Ink is SVG, because it stays sharp at any zoom and can carry over to PDF export.
- KaTeX draws math with its own fonts. Chrome can draw math by itself, but brackets only grow around a matrix if the computer has a math font.
- The page says in words what it left out, so nobody mistakes a partly shown page for the whole thing. One damaged stroke doesn't hide the rest.

**Broken or unsure**

- Not shown yet, only mentioned: hints, bookmarks, the conditions an answer needs, and PDF or image paper. The page file holds only the PDF's fingerprint, not the PDF.
- No smoothing. It belongs in the shared Rust core, and the core doesn't do it yet.
- The format doesn't settle these, so the site's choices are placeholders: how long dashes are, how thick paper lines and dots are (here, lines are 0.5 pt and dots 1.5 pt across), where the pattern starts (here, the first ruled line is at y = `spacing` and the first grid column at x = `spacing`, then every multiple, with none on the page's own edges), which font and layout math uses (here, KaTeX's compact one, with small fractions), and how highlighter mixes with what's under it (here, like any see-through ink). **The iPad must make the same choices, or pages will look different.**
- Paper can have a `margin` line. It is drawn here, but its rule in the format is being added in a separate pull request, from branch `claude/project-thread-6rr0h3`.
- A dashed stroke whose width varies is drawn at its one overall width.
- A page of 5,000 strokes with varying width takes about 4 seconds to open, at 80 points a stroke.
- A whiteboard opens at its top left corner, so ink far from there needs scrolling to find.
- Math nested over 50 deep or longer than 5,000 characters shows as its LaTeX, because KaTeX crashes or freezes Chrome on it.
- Checked with made-up ink only. No page written with a real Pencil has been opened.

**Next:** agree the placeholders above with the iPad team when pens and paper are built (versions 2, 4 and 11).

**Skills to use:** `tdd`, `diagnosing-bugs`. Take screenshots too: early tests passed while all typed math was invisible.
