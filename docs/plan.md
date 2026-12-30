# Nibla plan

Nibla becomes a native iPad notes app with a math engine inside, plus a Chrome site for viewing and exporting. It comes in about five big releases. The 49 versions below are a checklist of what goes in them.

## Product rules

These come from MananJ's answers, and every version follows them.

1. **Leave the writer alone.** Nibla calculates only when asked. It never fills anything in or asks the writer to define a variable.
2. **Keep answers exact.** 1/8 stays 1/8. The writer taps to see 0.125.
3. **Stay quiet when unsure.** A step is marked wrong only with proof.
4. **Come back as you left it.** Reopening Nibla restores every open tab.
5. **Work for either hand.** Everything is usable left-handed or right-handed, with the iPad upright or sideways.
6. **Show whose writing it is.** Answers are printed math in a lighter shade of the writer's ink.
7. **Feel quiet, precise and warm.** No purple gradients, sparkle icons, emoji or floating cards.

A slip is **tiny** when one small fix, such as a sign or a number, makes the step right. Anything else is **big**. This is a working rule, to be adjusted once we see it on real notes.

Twisting the Pencil after a squeeze to change stroke size is an idea to try in version 10, not a decision.

## The releases

Decided by MananJ on 2026-12-30. The order here wins over the version numbers.

| Release | What you get | Mostly versions |
| --- | --- | --- |
| 1. A notes app | Good enough for class notes, with lasso, highlighter and typed text | 1 to 5, 8, 10, 11, and parts of 22 and 31 |
| 2. It calculates | Typed math, PDF export, split view, backup. **One or two testers** | 6, 7, 9, 12, 15 |
| 3. It reads | Your handwriting becomes math, and can be calculated | 13, 14, 19, 20, 26 |
| 4. It catches slips | The margin mark, then photos, tags, search and trash. **Friends invited** | 16 to 18, 22 to 25 |
| 5. App Store | Courses first (graphs, limits, calculus 3, ODEs, units), then speed, accessibility, import and launch | 21, 27, 29 to 38, 45 to 47, 49 |
| After launch | Recording, sharing corrections, accounts, sync, writing in Chrome, 3D graphs, word search | 28, 39, 40, 42 to 44, 48 |

Our own handwriting model (41) goes in whenever it beats MathNote.

## The 49 versions

The numbers are names, not the order. A version is finished only when it passes its test. The speed and accuracy targets are my starting proposals.

### Versions 1 to 15: a notes app that calculates

| Version | What gets added | Test it must pass |
| --- | --- | --- |
| 1 | Empty app on an iPad and empty site in Chrome, built automatically | Installs on a real iPad Air, and we roll back once as practice |
| 2 | Pen in any color, stroke and precise erasers in any size, undo, palm rejection, very light handwriting smoothing, and a toolbar the writer can pin or let hide away | 10 minutes of fast writing with no lost strokes, with either hand and with the iPad upright or sideways |
| 3 | Autosave on the device | Force-quitting loses at most the last second |
| 4 | Pages that scroll one after another, wide zoom that stays sharp, and preferences for light or dark mode and default paper. Paper starts as white with blue lines and a red margin. Blank, grid and dotted come too, on white, black or warm, upright or sideways | A 200-page notebook scrolls smoothly |
| 5 | Home page with files and a New button, notebooks and colored folders inside folders, drag and drop between them, rename without opening | Move, rename and delete lose nothing |
| 6 | Typed math box, exact fractions with a tap for the decimal, arithmetic, systems of linear equations | 100 problems match SymPy |
| 7 | Matrices: determinant, inverse, product, row reduce | 100 problems match SymPy |
| 8 | Open PDFs, including Share, then Open in Nibla, with several open in tabs. More paper templates, drawn by us or openly licensed, and the writer's own PDF as a template | A 500-page file shows its first page within 1 second, and 10 open PDFs all come back after closing the app |
| 9 | Write on PDFs and export them | Exported ink lines up in three other PDF readers |
| 10 | Pencil squeeze ring with pens, eraser, undo, the last two colors and stroke size (and the lasso, once it is built). Double tap goes back to the last tool, color or size, or to the eraser if set that way. Squeeze then double tap changes eraser type. Hover preview | Works on a Pencil Pro, with on-screen buttons for other pencils |
| 11 | Ruler, dashed, dotted and dash-dot pens, and hold to snap lines, circles, rectangles, triangles and arrows | 95 of 100 drawn shapes snap to the right one |
| 12 | Derivatives and integrals, symbolic and definite | 200 problems match SymPy |
| 13 | Select handwriting and see it as math, with tap to fix | Accuracy measured on collected samples and written down |
| 14 | Hold down on handwritten math to solve, differentiate or integrate | 50 problems from real homework, start to finish |
| 15 | Split view: pick two tabs and see them side by side or top and bottom, with a divider to drag. One-file backup and restore | Dragging the divider never moves the spot being read, and a 10,000-page library restores exactly |

### Versions 16 to 31: it catches mistakes

| Version | What gets added | Test it must pass |
| --- | --- | --- |
| 16 | Step checker on typed algebra: flipped signs and bad expansions | No false alarms on 500 correct steps |
| 17 | Margin mark about a second after the writer finishes a handwritten line: an amber triangle for a tiny slip or an amber circle for a big one, each with an exclamation mark | Never marks a half-written line in testing |
| 18 | Tap to see which part broke, tap again for why, corrected line only if asked | Three friends understand it without help |
| 19 | Asks about unclear symbols instead of marking the step wrong | Misread symbols cause no wrong marks in the test set |
| 20 | Handwritten variables: write a = 5, then 2a gives 10 | Changing a updates every answer the writer asked for, and nothing else appears |
| 21 | Graphs of functions by holding down on them | 50 graphs match a reference plot |
| 22 | Endless whiteboard, and lasso: move, resize, recolor, copy | Undo restores every action |
| 23 | Images and document scans: insert, crop, rotate, draw over | 50 photos on a page without lag |
| 24 | Tags, starred pages, sorting, trash, and bookmarks with a note. Search covers titles, PDF text and bookmark notes, and opens the exact page | Search across 100,000 pages in under half a second |
| 25 | Checker: terms moved across the equals sign, lost solutions | No false alarms on 500 more correct steps |
| 26 | Handwritten matrices and systems | Measured on 100 handwritten samples |
| 27 | Limits, series, eigenvalues and eigenvectors | 100 problems match SymPy |
| 28 | Lecture recording that turns speech into text on the iPad | A one-hour lecture records without gaps, and no audio leaves the iPad |
| 29 | Partial derivatives, gradients, double and triple integrals | 100 calc 3 problems match SymPy |
| 30 | ODEs: first order, and linear with constant coefficients | Every answer is checked by putting it back into the equation |
| 31 | Text boxes, highlighter, saved pens, fading pointer, stopwatch and timer | Mixed pages export correctly |

### Versions 32 to 49: courses, sync and launch

| Version | What gets added | Test it must pass |
| --- | --- | --- |
| 32 | Chrome site opens a whole library and exports PDF and LaTeX | Pages look the same as on the iPad |
| 33 | Checker: derivative steps | No false alarms on 300 correct steps |
| 34 | Checker: integral steps, including a missing + C | No false alarms on 300 correct steps |
| 35 | Checker: matrix row operations | No false alarms on 300 correct steps |
| 36 | Checker: ODE steps | No false alarms on 200 correct steps |
| 37 | Units for physics | Catches adding meters to seconds |
| 38 | Vectors and physical constants | 100 physics problems match worked answers |
| 39 | 3D graphs and vector fields | Rotates smoothly on a real iPad Air |
| 40 | Opt-in sharing of handwriting corrections | Nothing leaves the iPad without a yes |
| 41 | Our own handwriting model | Replaces MathNote only if it scores higher on the same samples |
| 42 | Real accounts | An outside security review finds nothing serious |
| 43 | Optional sync across devices, encrypted so only you can read your notes, with a clear sign of what has and hasn’t synced | Two devices edited offline merge without losing ink, sync finishes over Wi-Fi that keeps dropping, and a load test handles 100,000 simulated accounts |
| 44 | Writing and editing in Chrome | Edits appear correctly on the iPad |
| 45 | Speed and battery pass on every iPad size | An hour of writing measured on real devices |
| 46 | VoiceOver, larger text, and a final check of left-handed use | Apple’s accessibility checks pass |
| 47 | Import from Goodnotes and Notability | 20 real notebooks arrive intact |
| 48 | Search for handwritten words | Finds at least 90 of 100 words across real handwritten pages |
| 49 | App Store release | Apple approves it, and the license list is complete |

**Testing on every iPad:** simulators can check the layout on each M-series size. They can’t test Pencil feel, speed or battery, so those need real devices.
