// Runs the handwriting reader in a browser or in Node.
//
//   const reader = await loadReader(wasm, weights);   // two ArrayBuffers
//   reader.read([{ id, x: [...], y: [...] }]);         // the `reading` of a line, or null
//
// A stroke that no symbol lists was not read, so don't trust that line for checking math.

export async function loadReader(wasm, weights) {
  const { instance } = await WebAssembly.instantiate(wasm, {});
  const { memory, nibla_alloc, nibla_free, nibla_reader_new, nibla_reader_free, nibla_read } = instance.exports;

  function send(bytes) {
    const at = nibla_alloc(bytes.length);
    new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
    return at;
  }

  const model = new Uint8Array(weights);
  const modelAt = send(model);
  const reader = nibla_reader_new(modelAt, model.length);
  nibla_free(modelAt, model.length);
  if (!reader) throw new Error("the handwriting weights can't be used");

  // Where nibla_read says what it wrote: an address and a length, 4 bytes each.
  const out = nibla_alloc(8);
  let closed = false;

  return {
    read(strokes) {
      if (closed) throw new Error("this reader is closed");
      const json = new TextEncoder().encode(JSON.stringify(strokes));
      const at = send(json);
      nibla_read(reader, at, json.length, out);
      nibla_free(at, json.length);
      const [start, length] = Uint32Array.from({ length: 2 }, (_, i) => new DataView(memory.buffer).getUint32(out + 4 * i, true));
      if (!start) return null;
      const text = new TextDecoder().decode(new Uint8Array(memory.buffer, start, length));
      nibla_free(start, length);
      return JSON.parse(text);
    },
    close() {
      if (closed) return;
      closed = true;
      nibla_reader_free(reader);
      nibla_free(out, 8);
    },
  };
}
