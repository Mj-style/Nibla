// Stands in for src/checker/check.mjs in the tests. See use-bundles.mjs.
import { bareContext, runIn } from './bare-context.mjs';
import { checker as checkerBundle, makeBundle } from './bundle.mjs';

const context = bareContext();
runIn(context, (await makeBundle(checkerBundle)).code);
const bundled = runIn(context, 'NiblaChecker');

/**
 * Options as the bundle needs them. There is no crypto beside the bundle, so ids come from here,
 * unless the test has its own or took crypto away.
 */
function prepare(options = {}) {
  const prepared = { ...options };
  if (options.newId === undefined && typeof globalThis.crypto?.randomUUID === 'function') {
    prepared.newId = () => globalThis.crypto.randomUUID();
  }
  if (typeof options.onError === 'function') {
    prepared.onError = (error) => options.onError(asOurs(error));
  }
  return prepared;
}

/** The bundle has its own TypeError and so on. This makes the same error with the test's own kind. */
function asOurs(error) {
  if (error instanceof Error || typeof globalThis[error?.name] !== 'function') {
    return error;
  }
  return new globalThis[error.name](error.message, { cause: error });
}

// The copies are ordinary objects of the test's own, so that the two can be compared.
export const check = (step, options) => structuredClone(bundled.check(step, prepare(options)));
export const checkLine = (page, id, options) => structuredClone(bundled.checkLine(page, id, prepare(options)));
export const { checker, MissingIdError, InvalidIdError } = bundled;
