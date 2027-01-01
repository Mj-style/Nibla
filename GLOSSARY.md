# Nibla

The words this project uses for writing math, checking it and calculating with it.

## Notes

**Library**:
Everything one person has stored in Nibla.
_Avoid_: Vault, workspace

**Page**:
One sheet with its paper, ink, **Lines** and **Hints**. A whiteboard is a page with no edges.
_Avoid_: Canvas, document

**Margin line**:
The line down the side of plain paper, from the top of the page to the bottom. A **Mark** sits in the margin, but isn't this line.
_Avoid_: Border

**Folder**:
Holds **Notebooks** and other folders. It can have a color.
_Avoid_: Directory, group

**Notebook**:
Holds pages in order. A quick note, a whiteboard or an opened PDF is a notebook too.
_Avoid_: Document, file

**File**:
A PDF or image kept in the **Library**. Pages show it as their paper.
_Avoid_: Attachment, asset

**Stroke**:
One mark made between the pen touching the page and lifting off.
_Avoid_: Path, line

**Line**:
One row of math on a page, made of **Strokes** or typed. A system joined by a brace counts as one line.
_Avoid_: Row, equation

**Item**:
Anything drawn on a page, such as a **Stroke** or a typed **Line**. Items lie back to front.
_Avoid_: Object, element

**Shape**:
A perfect line, circle, ellipse, rectangle, triangle or arrow that Nibla finds in **Strokes** drawn by hand. A straight line here is a shape, not a **Line** of math.
_Avoid_: Figure, drawing

**Entry**:
One item, line or hint, as the library stores it.
_Avoid_: Record, part

## Checking

**Reading**:
The math Nibla believes a handwritten **Line** says. The writer can correct it.
_Avoid_: OCR result, transcription

**Step**:
The move from one **Line** to the next **Line** that follows from it.
_Avoid_: Transition

**Verdict**:
What the checker says about a **Step**: holds, slip or unsure.
_Avoid_: Result, status

**Slip**:
A **Step** the math engine has proved wrong.
_Avoid_: Error, mistake

**Mark**:
The small sign in the margin that shows a **Slip**.
_Avoid_: Alert, warning

**Hint**:
The explanation shown when the writer taps a **Mark**.
_Avoid_: Suggestion

## Calculating

**Answer**:
A result Nibla calculated, shown faintly until the writer taps to keep it.
_Avoid_: Autofill, output
