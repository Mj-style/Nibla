---
name: verify
description: Run Nibla's iPad app or a design page and look at its pictures. Use before saying that anything a person sees works, and when reviewing a screen.
---

# Verify a screen

Tests that count elements passed while all typed math was invisible. So look at the pictures.

## The iPad app

Nobody here has a Mac. GitHub's cloud Macs run the app on a simulated iPad. The app lives on the branch `ipad/next`.

1. Push your branch and open a pull request against `ipad/next`. This starts the check **iPad app**.
2. Find the run: `gh run list --workflow "iPad app" --branch BRANCH --limit 3`. Don't ask again in a loop: do other work, or wait in the background with `gh run watch RUN --exit-status`.
3. Get the pictures into a new, empty folder outside the repository: `gh run download RUN --name screenshots --dir FOLDER`. `manifest.json` in it says which test made which picture.
4. **Open every picture of your screen with the Read tool.** For each one, say what you see before you judge it:
   - Is everything there: ink, typed math, buttons, labels?
   - Is anything cut off, overlapping, too faint, or in the wrong place?
   - Light and dark, upright and sideways, and a narrow window.
   - Does it match the design it was built from? Load `nibla-design`.
5. If a picture you need doesn't exist, add a test that opens that screen and attaches one. Never report a screen that you haven't seen.

A failed run still saves its pictures. A Mac job that says "not acquired by Runner" never started: run it again with `gh run rerun RUN --failed`.

## A page in the browser

Serve the page on this computer, open it in the browser pane, and take a screenshot at iPad size (1180 by 820, and 820 by 1180). Check the console for errors, then the same list as above.

## Report

Say which pictures you looked at, from which commit, and what you saw. A simulated iPad shows neither the Apple Pencil's feel nor a real iPad's speed, so write "not tried on a real iPad" until someone has.
