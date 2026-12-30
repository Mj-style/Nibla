// A place to run a bundle with nothing but the JavaScript language, as a stand-in for the iPad.
// It is still Chrome's engine and not Apple's, so it can't show everything that could go wrong.
import vm from 'node:vm';

// Everything a script may use. No console, timers, crypto, fetch, Intl or WebAssembly.
const language = [
  'Object', 'Function', 'Array', 'String', 'Boolean', 'Number', 'BigInt', 'Symbol', 'Math', 'Date', 'RegExp', 'JSON',
  'Map', 'Set', 'WeakMap', 'WeakSet', 'WeakRef', 'FinalizationRegistry', 'Promise', 'Proxy', 'Reflect',
  'Error', 'AggregateError', 'EvalError', 'RangeError', 'ReferenceError', 'SyntaxError', 'TypeError', 'URIError',
  'ArrayBuffer', 'DataView', 'Int8Array', 'Uint8Array', 'Uint8ClampedArray', 'Int16Array', 'Uint16Array',
  'Int32Array', 'Uint32Array', 'BigInt64Array', 'BigUint64Array', 'Float32Array', 'Float64Array',
  'globalThis', 'undefined', 'NaN', 'Infinity', 'isFinite', 'isNaN', 'parseInt', 'parseFloat', 'eval',
  'decodeURI', 'decodeURIComponent', 'encodeURI', 'encodeURIComponent',
]; // prettier-ignore

// Newer parts of the language, which an iPad that isn't up to date doesn't have.
const newer = `
  const iterator = Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]()));
  const remove = (from, names) => {
    for (const name of names) {
      delete from[name];
    }
  };
  remove(iterator, ['map', 'filter', 'take', 'drop', 'flatMap', 'reduce', 'toArray', 'forEach', 'some', 'every', 'find']);
  remove(Set.prototype, ['union', 'intersection', 'difference', 'symmetricDifference', 'isSubsetOf', 'isSupersetOf', 'isDisjointFrom']);
  remove(Map.prototype, ['getOrInsert', 'getOrInsertComputed']);
  remove(Object, ['groupBy']);
  remove(Map, ['groupBy']);
  remove(Promise, ['withResolvers', 'try']);
  remove(RegExp, ['escape']);
  remove(Math, ['sumPrecise', 'f16round']);
  remove(Error, ['isError', 'captureStackTrace']);
`;

/** A new, empty place to run scripts in. Text can't be turned into code there. */
export function bareContext() {
  // DONT_CONTEXTIFY gives an ordinary global object. The usual kind makes the math about 15% slower.
  const context = vm.createContext(vm.constants.DONT_CONTEXTIFY, { codeGeneration: { strings: false, wasm: false } });
  const names = vm.runInContext('Object.getOwnPropertyNames(globalThis)', context);
  for (const name of names) {
    if (!language.includes(name)) {
      vm.runInContext(`delete globalThis[${JSON.stringify(name)}]`, context);
    }
  }
  vm.runInContext(`{${newer}}`, context);
  return context;
}

/** Runs some code there and gives back its value. */
export const runIn = (context, code) => vm.runInContext(code, context);
