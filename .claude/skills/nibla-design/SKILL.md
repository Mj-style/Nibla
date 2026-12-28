---
name: nibla-design
description: How to design any Nibla screen, icon, color or wording without it looking generic. Use before designing, building or reviewing anything a person sees in the iPad app or the Chrome site, and when looking at other apps for inspiration.
---

# Designing Nibla

Nibla should feel quiet, precise and warm. The writer's page is the loud thing on the screen, and everything else stays out of its way.

## Before you draw anything

1. Check `handoff/manager.md`. If MananJ still wants screen design to wait for their pictures, stop here.
2. Read the product rules at the top of `docs/plan.md`, and the words in `GLOSSARY.md`. They win over every skill named below.
3. Look at MananJ's own pictures and notes first, then at real apps.

## Look at real apps

Study two or three products that solve the same problem as the screen you are designing. Goodnotes, Notability and Apple Notes are the ones MananJ compares Nibla with. Include one from outside note taking, such as a drawing app, a calculator or a well-set math book, because copying only rivals makes Nibla look like them.

Look at the real product, its App Store screenshots or its own site, not your memory of it. For each one, write down:

- a link and the date you looked
- one thing it does well, and why it works
- one thing that would be wrong for Nibla
- the idea you are taking, in a sentence

Take ideas, never files. Do not copy icons, templates, illustrations, fonts or screenshots into this repository, which is public. Link to them instead. Record the license of any font or icon set before adding it.

## Which skill does what

| Job | Skill |
| --- | --- |
| Settle an unclear design question with MananJ | `grilling`, one question at a time |
| Choose color, type and layout | `frontend-design` |
| Make it behave like an iPad app | `ipados-design-guidelines` |
| Judge a finished screen from a screenshot | `design-critique` |
| Check contrast, target size and VoiceOver | `accessibility-review` |

## Where those skills don't fit Nibla

- `frontend-design` is written for web pages and asks for bold risks. In Nibla, spend that boldness on small things done exactly, such as ink, paper and the margin mark. Ignore its advice on hero sections.
- `ipados-design-guidelines` was written by other developers, not Apple, and describes older iPad window modes. Check Apple's current guidelines before relying on a rule about windows. Its code samples are examples, not decisions about how Nibla is built.
- `accessibility-review` is written for web pages. On the iPad, read "alt text" and "ARIA" as VoiceOver labels, and use 44 by 44 points as the smallest target.

## Before you show it

- Offer two or three layouts that differ in structure, not only in color.
- Check it upright and sideways, for the left and the right hand, in light and dark, with real math on the page.
- Take a screenshot and look at it. Remove one thing that does no work.
- Tell MananJ in plain words what you chose, what inspired it and what you rejected.
