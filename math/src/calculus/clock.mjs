// One time limit for a whole line, however many questions it takes to answer it.
import { Problem } from '../problem.mjs';

const longest = 5000; // milliseconds
let deadline = Infinity;

export const start = () => (deadline = Date.now() + longest);
export const timeLeft = () => deadline - Date.now();
/** Stops the work if time is up. Every loop that could run long calls this. */
export function tick() {
  if (Date.now() > deadline) throw new Problem('too-big', 'took too long');
}
