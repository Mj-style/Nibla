import { Problem } from './problem.mjs';
import { allow } from './rational.mjs';

/**
 * Runs some math with a limit on how long it may take. Gives back what `work` returns,
 * or { problem, at } if it can't be done. All use of read, evaluate and value.mjs from
 * outside goes through here, because they have no time to spend until it is allowed.
 * `steps` sets the limit. The usual one is about a second.
 */
export function attempt(work, steps = 250000) {
  allow(steps);
  try {
    return work();
  } catch (error) {
    if (error instanceof Problem) return { problem: error.code, ...(error.at && { at: error.at }) };
    // The browser's own limits: too many steps inside each other, or a number too long.
    if (error instanceof RangeError) return { problem: 'too-big' };
    throw error;
  }
}
