// Lets the ordinary tests run against the bundles instead of the source files.
// Usage: npm run test:bundles
//
// When a test asks for calculate.mjs or check.mjs, it gets a stand-in that passes the question on
// to the bundle. Tests that look inside the math still use the source files for that part.
import { registerHooks } from 'node:module';

const standIns = {
  '../src/calculate.mjs': new URL('./bundled-calculator.mjs', import.meta.url).href,
  '../src/checker/check.mjs': new URL('./bundled-checker.mjs', import.meta.url).href,
};

registerHooks({
  resolve(name, about, next) {
    const isTest = about.parentURL?.includes('/math/test/');
    if (isTest && name in standIns) {
      return { url: standIns[name], shortCircuit: true };
    }
    return next(name, about);
  },
});
