import { Problem } from './problem.mjs';
import { allow, stepsLeft } from './rational.mjs';

// Whether some work is being attempted right now.
let running = false;

/**
 * Runs some math with a limit on how long it may take. Gives back what `work` returns,
 * or { problem, at } if it can't be done. All use of read, evaluate and value.mjs from
 * outside goes through here, because they have no time to spend until it is allowed.
 * `steps` sets the limit. The usual one is about a second.
 *
 * An attempt inside another one spends from the outer one's steps too. It may never use more
 * than the outer one has left, so many small attempts can't add up to more than one big one.
 */
export function attempt(work, steps = 250000) {
  const isInside = running;
  const outerSteps = stepsLeft();
  let mine = steps;
  if (isInside) {
    mine = Math.min(steps, Math.max(outerSteps, 0));
  }
  allow(mine);
  running = true;
  try {
    return work();
  } catch (error) {
    if (error instanceof Problem) return { problem: error.code, ...(error.at && { at: error.at }) };
    // The browser's own limits: too many steps inside each other, or a number too long.
    if (error instanceof RangeError) return { problem: 'too-big' };
    throw error;
  } finally {
    running = isInside;
    if (isInside) {
      // An attempt that gave up is charged everything it was given. It is never charged more, even
      // though its steps went below zero, because the piece of work that was too much was not done.
      const used = mine - Math.max(stepsLeft(), 0);
      allow(outerSteps - used);
    }
  }
}

/** Whether the attempt that is running now has no steps left, so that nothing more can be worked out. */
export const isOutOfSteps = () => stepsLeft() <= 0;
