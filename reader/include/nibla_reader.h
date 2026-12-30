// The handwriting reader, for Swift. `src/ffi.rs` is the other side of this door.
//
// - Strokes go in as UTF-8 JSON: [{"id": "...", "x": [..], "y": [..]}], in hundredths of a
//   point, as whole positions and not as changes from point to point.
// - A `reading` comes out as JSON, as described in `formats/README.md`. A stroke that no
//   symbol lists was not read, so don't trust that line for checking math.
// - Several threads may call nibla_read with the same reader at the same time. Keep it off
//   the main thread: a full line or a scribble can take a second or more.
// - A bug inside the reader ends the whole app, because Rust can't throw into Swift.

#ifndef NIBLA_READER_H
#define NIBLA_READER_H

#include <stddef.h>
#include <stdint.h>

typedef struct NiblaReader NiblaReader;

typedef struct {
    uint8_t *data; // NULL when there is nothing
    size_t len;
} NiblaBuffer;

// NULL if the weights can't be used. The weights may be freed straight afterwards.
NiblaReader *nibla_reader_new(const uint8_t *weights, size_t len);
void nibla_reader_free(NiblaReader *reader);

// Fills `out`, which has to be handed back with nibla_free.
void nibla_read(const NiblaReader *reader, const uint8_t *strokes, size_t len, NiblaBuffer *out);
void nibla_free(uint8_t *data, size_t len);

#endif
