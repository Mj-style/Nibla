# The handwriting reader is plain Rust, with no machine learning runtime

MathNote OCR is written in Python with PyTorch, and neither fits in an iPad app or a web page. We rewrote the part that reads handwriting in Rust. The trained weights are unchanged and load from one 4.9 MB file. The same code builds for the iPad and for Chrome.

The rest of the app only knows a small `Reader` interface: strokes go in, a reading comes out. A handwriting model of our own can replace MathNote behind it.

## Considered Options

- **Convert the models to ONNX and run them with ONNX Runtime**: less code for the three models, but they are small and most of MathNote is the searching around them, which we'd have to rewrite anyway. It would also add a large dependency to both apps.
- **Core ML on the iPad and something else in Chrome**: two versions that could disagree about the same line.
- **Run Python on a server**: needs a server and a connection, and sends handwriting off the iPad.

## Consequences

We now own this code, so improvements to MathNote don't arrive by themselves. A test compares our answers with saved answers from the original, so we'd notice if ours drifted. A model of our own with different layers needs its own Rust code, or a runtime at that point.
