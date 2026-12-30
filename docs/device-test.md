# What we measure on the first iPad

**This can't be used yet.** It needs two things first:

- Nibla installed on the iPad. The steps are in `docs/install-and-roll-back.md` in [pull request 7](https://github.com/Mj-style/Nibla/pull/7), which isn't merged, and nobody has tried them on a real iPad.
- The hidden test page inside the app (task card P02). It isn't built. It must do every test below that isn't marked "by hand".

The pass marks are agreed before anyone sees a result, and don't change afterwards to fit one. **(S)** means a suggestion, waiting for MananJ's yes. The other marks come from our [plan](plan.md).

## Before you start

Use an iPad whose Nibla holds only test notes. Unplug it. Write down the date, iPad model, iPadOS version, app version and battery level.

There are four **ways** to run a test:

1. **Cold:** restart the iPad, open Nibla and run. The first result counts alone.
2. **Again:** run once more without closing Nibla.
3. **Low power:** turn on **Settings > Battery > Low Power Mode**. Times may be twice the mark (S), but lost ink and wrong answers still fail. Check that it is still on at the end, then turn it off.
4. **Split Screen:** put Safari beside Nibla. The steps differ between iPadOS versions, and we haven't confirmed them with Apple's documentation.

"20x, all ways" means 20 times in each way. **Usual** is the middle result and **worst** is the slowest.

**To force-quit:** swipe up from the bottom edge and pause in the middle of the screen, then swipe up on Nibla's picture.

## Pen

| # | Test | Repeat | Pass | If it fails |
| --- | --- | --- | --- | --- |
| 1 | Delay between pen and ink, filmed by hand (below) | 10 strokes, ways 2 and 3 | Usual 40 ms, worst 60 ms (S) | Draw the newest points at once, with Apple's predicted points. Then try Apple's PencilKit for wet ink, the part of a stroke drawn before the pen lifts |
| 2 | Our work for each screen refresh, writing on a page of 500 strokes | 1 minute, all ways | 99 of 100 under 8 ms (S) | Draw finished ink once, not every time |
| 3 | Strokes lost in 10 minutes of fast writing, by hand. The page counts pen-downs and saved strokes | Once, way 2 | 0 | Stop and fix it first |

**Filming test 1:** use a phone that films slow motion at 240 frames a second. Lay a ruler on the iPad and hold the phone still above it, so that the pen tip, the ink and one ruler mark are all in view. Draw a fast line along the ruler. Then step through the video:

- **Start:** the first frame where the pen tip reaches the mark.
- **End:** the first frame where the ink reaches the same mark.
- **Milliseconds** = frames from start to end x 1000 / 240, so one frame is about 4.2 ms. A pass is usually 9 frames or fewer, and never over 14.

## Saving

| # | Test | Repeat | Pass | If it fails |
| --- | --- | --- | --- | --- |
| 4 | The pen waits for a stroke to be handed over, while drawing | 1,000 strokes, all ways | Worst 1 ms (S) | Hand over from another thread |
| 5 | The stroke is on the disk | The same strokes | Usual 10 ms, worst 100 ms (S) | Save a few together, at least once a second |
| 6 | Force-quit, by hand: write 1, 2, 3 and so on, one each second, then force-quit at once and reopen | 10 times, way 2 | At most the last second is gone | Stop and fix it first |
| 7 | Sudden stop: the test page draws a 3-second stroke and kills the app halfway, with no warning and no last save. Test 6 can't show this, because swiping sends Nibla to the background first, where it saves | 10 times, way 2 | At most the last second is gone, and every earlier stroke is there | Stop and fix it first |
| 8 | Full storage (below) | Once, way 2 | See below | Stop and fix it first |
| 9 | A full page of 500 strokes opens | 20x, all ways | Usual 100 ms (S) | Show a picture first, then the ink |

**Test 8, full storage:** back up the iPad first. Don't fill it with your own files.

1. Save 100 strokes. Tap **Fill** on the test page. It writes one junk file until the iPad refuses more.
2. Draw 100 more strokes. Nibla must warn that they aren't saved.
3. Tap **Free**, which deletes the junk file. Wait 10 seconds, force-quit and reopen. **All 200 strokes must be there (S).**
4. Repeat steps 1 and 2, but force-quit while still full, then reopen and tap **Free**. The first 100 strokes must be there and the page must open (S).

**Free** must still work after Nibla reopens. If Nibla won't open while the iPad is full, delete an app you can download again, then open Nibla and tap **Free**. Check in **Settings > General > iPad Storage** that the space is back.

## Math in JavaScriptCore

This is Apple's engine for running JavaScript inside an app. We expect it to lack the fast mode that browsers have, but haven't confirmed that with Apple's documentation. The checker and the calculator are separate bundles.

| # | Test | Repeat | Pass | If it fails |
| --- | --- | --- | --- | --- |
| 10 | Checker loads and gives its first verdict | 20x, all ways | Usual 0.5 s (S) | Load it when a page opens |
| 11 | Calculator loads and answers 2+3 | 20x, all ways | Usual 1.5 s (S) | Load Compute Engine only for calculus |
| 12 | 200 problems from `testsets/problems` | Once each, all ways | Usual 0.1 s, 95 of 100 under 0.5 s (S) | Try a hidden web view, then speed up the slowest |
| 13 | 200 steps from `testsets/steps` | Once each, all ways | The same (S) | The same |
| 14 | The "stays fast" problems in `math/test` | Once each, all ways | Each ends within 6 s (S) | Lower the step limit |
| 15 | Answers in 12 to 14 that differ from Node's on a computer | Counted in all ways | 0 (S) | Stop the release |
| 16 | Most extra memory with both loaded | All ways | 150 MB (S) | Unload the calculator when unused |

## Handwriting reader

| # | Test | Repeat | Pass | If it fails |
| --- | --- | --- | --- | --- |
| 17 | Weights load and the first line is read | 20x, all ways | Usual 0.3 s (S) | Load them when a page opens |
| 18 | The reader's 285 saved test lines | Once each, all ways | Usual 50 ms, worst 0.5 s (S) | Speed up the slowest of its three models, then try Core ML |
| 19 | A scribble of 80 strokes, while writing | 20x, all ways | Worst 1.5 s, and test 2 still passes (S) | Give up earlier |
| 20 | Readings in 18 that differ from the browser build's | Counted in all ways | 0 (S) | Stop and find out why |
| 21 | Most extra memory while reading | All ways | 50 MB (S) | Free each line's memory before the next |

For 16 and 21, way 2 may end at most 10 MB above way 1 (S).

## Results

Copy this into a new file beside this one, with a row for each test. A crash is a fail, but do the other tests too. Each fail becomes a task before we build on that part. A mark changes only with a written reason and MananJ's yes, and then we measure again.

Date: ____ iPad: ____ iPadOS: ____ App: ____ Battery: ____

| # | 1 Cold | 2 Again | 3 Low power | 4 Split Screen | Pass? | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | not run | | | not run | | |
| 2 | | | | | | |
