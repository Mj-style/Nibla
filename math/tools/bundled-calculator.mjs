// Stands in for src/calculate.mjs in the tests. See use-bundles.mjs.
import { bareContext, runIn } from './bare-context.mjs';
import { calculator, makeBundle } from './bundle.mjs';

const context = bareContext();
runIn(context, (await makeBundle(calculator)).code);
const bundled = runIn(context, 'NiblaCalculator');

// The copy is an ordinary object of the test's own, so that the two can be compared.
export const calculate = (request) => structuredClone(bundled.calculate(request));
