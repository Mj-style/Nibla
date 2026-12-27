# Nibla plan

Nibla becomes a native iPad notes app with a math engine inside, plus a Chrome site for viewing and exporting. One or two testers join at version 15, most people at version 24, and it reaches the App Store at version 49.

## Product rules

These come from what MananJ dislikes in other notes apps, and every version follows them.

1. **Leave the writer alone.** Nibla calculates only when asked. It never fills anything in or asks the writer to define a variable.
2. **Keep answers exact.** 1/8 stays 1/8. The writer taps to see 0.125.
3. **Stay quiet when unsure.** A step is marked wrong only with proof.
4. **Come back as you left it.** Reopening Nibla restores every open tab.

## The 49 versions

The numbers are the release order, and teams build ahead in parallel. A version ships only when it passes its test. The speed and accuracy targets are my starting proposals.

### Versions 1 to 15: a notes app that calculates

| Version | What gets added | Test it must pass |
| --- | --- | --- |
| 1 | Empty app on an iPad and empty site in Chrome, built automatically | Installs on a real iPad Air, and we roll back once as practice |
| 2 | Pen in any color, stroke and precise erasers in any size, undo, palm rejection, very light handwriting smoothing | 10 minutes of fast writing with no lost strokes |
| 3 | Autosave on the device | Force-quitting loses at most the last second |
| 4 | Pages, dark mode, wide zoom that stays sharp, and blank, lined, grid and dotted paper on white, black or your own imported template | A 200-page notebook scrolls smoothly |
| 5 | Home page with files and a New button, notebooks and colored folders inside folders, drag and drop between them, rename without opening | Move, rename and delete lose nothing |
| 6 | Typed math box, exact fractions with a tap for the decimal, arithmetic, systems of linear equations | 100 problems match SymPy |
| 7 | Matrices: determinant, inverse, product, row reduce | 100 problems match SymPy |
| 8 | Open PDFs, including Share, then Open in Nibla, with several open in tabs | A 500-page file shows its first page within 1 second, and 10 open PDFs all come back after closing the app |
| 9 | Write on PDFs and export them | Exported ink lines up in three other PDF readers |
| 10 | Pencil squeeze menu, double tap for the eraser, squeeze then double tap to change eraser type, change stroke size without touching the screen, hover preview | Works on a Pencil Pro, with on-screen buttons for other pencils |
| 11 | Ruler, dashed, dotted and dash-dot pens, and hold to snap lines, circles, rectangles, triangles and arrows | 95 of 100 drawn shapes snap to the right one |
| 12 | Derivatives and integrals, symbolic and definite | 200 problems match SymPy |
| 13 | Select handwriting and see it as math, with tap to fix | Accuracy measured on collected samples and written down |
| 14 | Hold down on handwritten math to solve, differentiate or integrate | 50 problems from real homework, start to finish |
| 15 | One-file backup and restore. **One or two early testers** | A 10,000-page library restores exactly |

### Versions 16 to 31: it catches mistakes

| Version | What gets added | Test it must pass |
| --- | --- | --- |
| 16 | Step checker on typed algebra: flipped signs and bad expansions | No false alarms on 500 correct steps |
| 17 | Margin mark about a second after you finish a handwritten line | Never marks a half-written line in testing |
| 18 | Tap to see which part broke, tap again for why, corrected line only if asked | Three friends understand it without help |
| 19 | Asks about unclear symbols instead of marking the step wrong | Misread symbols cause no wrong marks in the test set |
| 20 | Handwritten variables: write a = 5, then 2a gives 10 | Changing a updates every answer the writer asked for, and nothing else appears |
| 21 | Graphs of functions by holding down on them | 50 graphs match a reference plot |
| 22 | Endless whiteboard, and lasso: move, resize, recolor, copy | Undo restores every action |
| 23 | Images and document scans: insert, crop, rotate, draw over | 50 photos on a page without lag |
| 24 | Tags, starred pages, sorting, trash, and bookmarks with a note. Search covers titles, PDF text and bookmark notes, and opens the exact page. **Friends invited** | Search across 100,000 pages in under half a second |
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
| 46 | Left-handed mode, VoiceOver, larger text | Apple’s accessibility checks pass |
| 47 | Import from Goodnotes and Notability | 20 real notebooks arrive intact |
| 48 | Search for handwritten words | Finds at least 90 of 100 words across real handwritten pages |
| 49 | App Store release | Apple approves it, and the license list is complete |

**Testing on every iPad:** simulators can check the layout on each M-series size. They can’t test Pencil feel, speed or battery, so those need real devices.
