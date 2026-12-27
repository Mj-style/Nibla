// Answers one JSON request per line, so compare_with_sympy.py can ask thousands at once.
import { readFileSync } from 'node:fs';
import { calculate } from '../src/calculate.mjs';

const requests = readFileSync(0, 'utf8').trim().split('\n').map((line) => JSON.parse(line));
console.log(requests.map((request) => JSON.stringify(calculate(request))).join('\n'));
