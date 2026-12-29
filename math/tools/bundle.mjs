// Puts the math into two plain scripts that the iPad app can load into Apple's JavaScriptCore.
// Usage: npm run bundle
//
// nibla-checker.js     the step checker, small and quick to load
// nibla-calculator.js  the calculator, which also holds Compute Engine
//
// Each script makes one global object, NiblaChecker or NiblaCalculator. Beside each script is a
// text file with the license notices that the app must show.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import * as esbuild from 'esbuild';

const mathFolder = fileURLToPath(new URL('..', import.meta.url));
const outputFolder = join(mathFolder, 'dist');

/** What goes in each bundle. `packages` lists the only outside packages it may hold. */
export const checker = {
  name: 'nibla-checker',
  globalName: 'NiblaChecker',
  source: "export { check, checkLine, checker, MissingIdError, InvalidIdError } from './src/checker/check.mjs';",
  packages: [],
};
export const calculator = {
  name: 'nibla-calculator',
  globalName: 'NiblaCalculator',
  source: "export { calculate } from './src/calculate.mjs';",
  packages: ['@cortex-js/compute-engine'],
};

// These come without a license text. docs/licenses.md says what we know about each of them.
const withoutLicenseText = ['@arnog/colors'];

/** Makes one bundle in memory. Gives its code and its license notices. */
export async function makeBundle({ name, globalName, source, packages }) {
  const result = await esbuild.build({
    stdin: { contents: source, resolveDir: mathFolder, sourcefile: `${name}-entry.mjs` },
    absWorkingDir: mathFolder,
    bundle: true,
    write: false,
    metafile: true,
    minify: true,
    // One script that sets one global. JavaScriptCore can't load modules without extra work.
    format: 'iife',
    globalName,
    // Neither a browser nor Node. An import such as node:fs then stops the build.
    platform: 'neutral',
    // Newer syntax than this gets rewritten, if esbuild knows how.
    target: 'ios16.4',
    // Notices written inside the source files stay in the bundle.
    legalComments: 'eof',
    banner: { js: `/* Nibla, Apache-2.0. The notices for everything in here are in ${name}.licenses.txt */` },
    logLevel: 'silent',
  });

  if (result.warnings.length > 0) {
    throw new Error(`esbuild warned about ${name}: ${result.warnings[0].text}`);
  }
  const found = packagesIn(result.metafile);
  for (const packageName of found) {
    if (!packages.includes(packageName)) {
      throw new Error(`${packageName} must not be in ${name}`);
    }
  }
  return { code: result.outputFiles[0].text, licenses: licensesOf(name, found) };
}

/** The outside packages that a bundle was made from. */
function packagesIn(metafile) {
  const found = new Set();
  for (const file of Object.keys(metafile.inputs)) {
    // The last node_modules counts, because a package can have its own packages inside it.
    const parts = file.split('node_modules/');
    if (parts.length === 1) {
      continue;
    }
    const words = parts.at(-1).split('/');
    if (words[0].startsWith('@')) {
      found.add(`${words[0]}/${words[1]}`);
    } else {
      found.add(words[0]);
    }
  }
  return [...found];
}

/** The license notices for some packages and for everything they need. */
function licensesOf(name, packages) {
  let text = `License notices for ${name}.js\n\nNibla's own code: Apache-2.0\n`;
  // esbuild adds a few small helper lines of its own.
  const waiting = [...packages, 'esbuild'];
  const done = new Set();
  while (waiting.length > 0) {
    const packageName = waiting.shift();
    if (done.has(packageName)) {
      continue;
    }
    done.add(packageName);
    const folder = join(mathFolder, 'node_modules', packageName);
    const about = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'));
    text += `\n${'-'.repeat(70)}\n${packageName} ${about.version}: ${about.license}\n\n${licenseText(packageName, folder)}\n`;
    // Compute Engine's files already have other packages mixed into them, which esbuild can't
    // see. So everything it says it needs gets a notice too.
    waiting.push(...Object.keys(about.dependencies ?? {}));
  }
  return text;
}

function licenseText(packageName, folder) {
  for (const file of ['LICENSE', 'LICENSE.md', 'LICENSE.txt']) {
    if (existsSync(join(folder, file))) {
      return readFileSync(join(folder, file), 'utf8').trim();
    }
  }
  if (withoutLicenseText.includes(packageName)) {
    return 'This package names its license but comes without the text.';
  }
  throw new Error(`${packageName} has no license text. Look it up and record it in docs/licenses.md.`);
}

/** Makes both bundles, saves them in math/dist, and says how big they are. */
async function main() {
  mkdirSync(outputFolder, { recursive: true });
  for (const bundle of [checker, calculator]) {
    const { code, licenses } = await makeBundle(bundle);
    writeFileSync(join(outputFolder, `${bundle.name}.js`), code);
    writeFileSync(join(outputFolder, `${bundle.name}.licenses.txt`), licenses);
    const size = Math.round(Buffer.byteLength(code) / 1000);
    const compressed = Math.round(gzipSync(code).length / 1000);
    console.log(`${bundle.name}.js: ${size} kB, ${compressed} kB compressed`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main();
}
