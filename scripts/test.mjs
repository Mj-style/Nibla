// Runs the checks that GitHub runs, on this computer, and prints only what went wrong.
//
//     node scripts/test.mjs [core|math|formats|reader|testsets|all]
//
// There is no `site` area yet, because GitHub has no site checks yet.
// Each area copies its file in .github/workflows/. Change both together.
// It never installs anything. If something is missing, that check fails and says what to do.
import { spawn, spawnSync } from 'node:child_process';
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join, resolve } from 'node:path';
import { stripVTControlCharacters } from 'node:util';

const root = resolve(import.meta.dirname, '..');
const windows = process.platform === 'win32';
const mostLines = 20; // of failures shown for one check. The log has the rest.
const mostSkipped = 5;
const mostErrors = 5; // of the messages shown after the names of failed tests
const secondsToStop = 5;

// The same settings for every command: no colors, and text in UTF-8 on Windows too.
const environment = { ...process.env, NO_COLOR: '1', CARGO_TERM_COLOR: 'never', PYTHONUTF8: '1', PYTHONUNBUFFERED: '1' };
delete environment.FORCE_COLOR;
const cargoFolder = join(process.env.CARGO_HOME ?? join(process.env.USERPROFILE ?? process.env.HOME ?? '', '.cargo'), 'bin');
for (const key of Object.keys(environment)) {
  // Windows may call it Path. Cargo's folder goes last, for shells opened before Rust was installed.
  if (key.toUpperCase() === 'PATH') {
    environment[key] += delimiter + cargoFolder;
  }
}

// What is going on now, so Ctrl+C can stop the command and remove the folder.
let running = null;
let temporary = null;

/** Runs one command to its end, or stops it after so many minutes. */
function run(command, args, { cwd = root, minutes = 10, shell = false, log = null, env = {} } = {}) {
  return new Promise((done) => {
    let output = '';
    let late = false;
    // Outside Windows, `detached` puts the command in its own group, so everything it starts can be stopped too.
    const child = spawn(command, args, { cwd, shell, detached: !windows, env: { ...environment, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
    running = child;
    let finished = false;
    let lastWait;
    const finish = (problem) => {
      if (finished) {
        return;
      }
      finished = true;
      clearTimeout(timer);
      clearTimeout(lastWait);
      running = null;
      done({ output: stripVTControlCharacters(output), problem, late });
    };
    const timer = setTimeout(() => {
      late = true;
      stop(child);
      // Something the command started on its own can keep the output open, and then `close` never comes.
      lastWait = setTimeout(() => {
        child.stdout.destroy();
        child.stderr.destroy();
        child.unref();
        finish(`Stopped: it took longer than ${minutes} minutes. Something it started may still be running.`);
      }, secondsToStop * 1000);
    }, minutes * 60_000);
    for (const stream of [child.stdout, child.stderr]) {
      stream.setEncoding('utf8');
      stream.on('data', (text) => {
        output += text;
        log?.write(text);
      });
    }
    child.on('error', (error) => {
      if (error.code === 'ENOENT') {
        finish(`${command} is not installed, or not on the PATH.`);
      } else {
        finish(`${command} could not start: ${error.message}`);
      }
    });
    child.on('close', (code, signal) => {
      if (late) {
        finish(`Stopped: it took longer than ${minutes} minutes.`);
      } else if (signal) {
        finish(`It ended with ${signal}.`);
      } else if (code !== 0) {
        finish(`It ended with exit code ${code}.`);
      } else {
        finish(null);
      }
    });
  });
}

/** Stops a command and everything it started. */
function stop(child) {
  if (windows) {
    spawnSync('taskkill', ['/pid', String(child.pid), '/T', '/F'], { stdio: 'ignore', timeout: secondsToStop * 1000 });
    return;
  }
  try {
    process.kill(-child.pid, 'SIGKILL');
  } catch {
    // It has already ended.
  }
}

// ---- What each area needs. Each function gives a sentence about what is missing, or null. ----

/** Whether the exact npm packages in package.json are in node_modules. */
function npmProblem(folder) {
  const wanted = JSON.parse(readFileSync(join(root, folder, 'package.json'), 'utf8'));
  for (const [name, version] of Object.entries({ ...wanted.dependencies, ...wanted.devDependencies })) {
    const file = join(root, folder, 'node_modules', name, 'package.json');
    if (!existsSync(file)) {
      return `The npm package ${name} is missing. Run: npm ci --prefix ${folder}`;
    }
    const found = JSON.parse(readFileSync(file, 'utf8')).version;
    if (found !== version) {
      return `The npm package ${name} is ${found}, not ${version}. Run: npm ci --prefix ${folder}`;
    }
  }
  return null;
}

/** Finds a Python that has the exact packages in a requirements file. */
async function findPython(requirements) {
  const inside = windows ? ['Scripts', 'python.exe'] : ['bin', 'python'];
  const candidates = [];
  if (process.env.VIRTUAL_ENV) {
    candidates.push(join(process.env.VIRTUAL_ENV, ...inside));
  }
  candidates.push(join(root, '.venv', ...inside), 'python3', 'python');

  const wanted = readFileSync(join(root, requirements), 'utf8').split(/\r?\n/).filter((line) => /^\w/.test(line));
  const ask = [
    'import sys',
    'from importlib.metadata import version, PackageNotFoundError',
    'for wanted in sys.argv[1:]:',
    '    name, number = wanted.split("==")',
    '    try:',
    '        found = version(name)',
    '    except PackageNotFoundError:',
    '        found = "missing"',
    '    if found != number:',
    '        print(wanted)',
    'print("%d.%d" % sys.version_info[:2])',
  ].join('\n');

  let missing = null;
  for (const python of candidates) {
    const { output, problem } = await run(python, ['-c', ask, ...wanted], { minutes: 1 });
    const lines = output.trim().split(/\r?\n/);
    // On Windows, python3 can be a stand-in that only points to the Microsoft Store.
    const version = lines.pop();
    if (problem || !/^\d+\.\d+$/.test(version)) {
      continue;
    }
    if (lines.length === 0) {
      return { python, version };
    }
    missing ??= lines;
  }
  const venv = 'python -m venv .venv';
  const pip = `${join('.venv', ...inside)} -m pip install -r ${requirements}`;
  if (missing) {
    return { problem: `Python lacks ${missing.join(', ')}. In the main folder, run: ${venv}   then: ${pip}` };
  }
  return { problem: `Python is not installed, or not on the PATH. Install Python 3.13, then run: ${venv}   then: ${pip}` };
}

/** Picks the Rust version. Cargo would download a missing one by itself, so this always names one that is here. */
async function findRust(folder) {
  const pinned = readFileSync(join(root, folder, 'rust-toolchain.toml'), 'utf8').match(/channel = "(.+)"/)[1];
  const { output, problem } = await run('rustup', ['toolchain', 'list'], { minutes: 1 });
  if (problem) {
    return { problem: `Rust: ${problem} Install it from https://rustup.rs` };
  }
  const installed = output.split(/\r?\n/);
  const has = (name) => installed.some((line) => line === name || line.startsWith(`${name}-`) || line.startsWith(`${name} `));
  if (has(pinned)) {
    return { toolchain: pinned };
  }
  if (has('stable')) {
    return { toolchain: 'stable', note: `Rust ${pinned} is not installed, so this used stable. GitHub uses ${pinned}.` };
  }
  return { problem: `Rust ${pinned} is not installed, and neither is stable. Run: rustup toolchain install ${pinned}` };
}

// ---- The areas. Each gives its checks, in order, and the names of GitHub's checks it leaves out. ----
// A check is { name, command, args, cwd, minutes, env, shell, tests, missing }.
// `tests: true` means it must report at least one test. `missing` is a sentence that fails it at once.

const areas = {
  async core(temporary) {
    const rust = await findRust('core');
    const cargo = (name, args, more) => ({ name, command: 'cargo', args, cwd: 'core', minutes: 20, env: { RUSTUP_TOOLCHAIN: rust.toolchain }, missing: rust.problem, ...more });
    const resaved = join(temporary, 'resaved');
    const examples = join(root, 'formats', 'examples');
    const pages = readdirSync(examples).filter((name) => name.endsWith('.json') && name !== 'latex.json' && name !== 'from-a-newer-app.json');
    const names = [...pages, 'new.json']; // resave also writes new.json
    return {
      note: rust.note,
      skipped: ['the builds for iPad and its simulator (they need a Mac)', 'the tests of Swift calling the core (GitHub runs them)'],
      checks: [
        cargo('cargo test', ['test', '--locked'], { tests: true }),
        cargo('cargo test of the link to Swift', ['test', '--locked', '--release', '-p', 'nibla-swift'], { tests: true }),
        cargo('cargo fmt', ['fmt', '--all', '--check']),
        cargo('cargo clippy', ['clippy', '--locked', '--workspace', '--all-targets', '--all-features', '--', '-D', 'warnings']),
        cargo('save the example pages again', ['run', '--locked', '--example', 'resave', '--', resaved, ...pages.map((name) => join(examples, name))]),
        { name: 'the saved pages are still valid', command: process.execPath, args: ['formats/validate.mjs', ...names.map((name) => join(resaved, name))], missing: rust.problem ?? npmProblem('formats') },
      ],
    };
  },

  async formats() {
    return { checks: [npmTest('formats', npmProblem('formats'))] };
  },

  async math() {
    // Without formats' packages, some math tests skip themselves.
    const packages = npmProblem('formats') ?? npmProblem('math');
    const { python, version, problem } = await findPython('math/tools/requirements.txt');
    const compare = (name, args) => ({ name, command: python, args, cwd: 'math', missing: packages ?? problem });
    return {
      python: version,
      checks: [
        npmTest('math', packages),
        { name: 'npm run bundle', command: process.execPath, args: ['tools/bundle.mjs'], cwd: 'math', missing: packages },
        { name: 'npm run test:bundles', command: process.execPath, args: ['tools/test-bundles.mjs', ...nameTests], cwd: 'math', tests: true, missing: packages },
        compare('algebra against SymPy', ['tools/compare_with_sympy.py', '4000']),
        compare('calculus against SymPy', ['tools/compare_calculus_with_sympy.py', '600']),
      ],
    };
  },

  async reader() {
    const rust = await findRust('reader');
    const cargo = (name, args, more) => ({ name, command: 'cargo', args, cwd: 'reader', minutes: 20, env: { RUSTUP_TOOLCHAIN: rust.toolchain }, missing: rust.problem, ...more });

    let noData = null;
    if (!existsSync(join(root, 'reader/data/mathnote.safetensors')) || !existsSync(join(root, 'reader/data/samples/mathnote'))) {
      noData = 'The reader\'s weights and samples are not downloaded. Run: python reader/tools/get_mathnote.py --samples';
    }
    const target = 'wasm32-unknown-unknown';
    let noWasm = rust.problem;
    if (!noWasm) {
      const { output, problem } = await run('rustup', ['target', 'list', '--installed', '--toolchain', rust.toolchain], { minutes: 1 });
      if (problem || !output.includes(target)) {
        noWasm = `Rust can't build for the web yet. Run: rustup target add ${target} --toolchain ${rust.toolchain}`;
      }
    }
    return {
      note: rust.note,
      skipped: ['the download of the weights (it uses the copy in reader/data)', 'the build for iPad'],
      checks: [
        ...rustStyle(cargo),
        cargo('cargo test', ['test', '--locked', '--release'], { tests: true, missing: rust.problem ?? noData }),
        cargo('score the samples', ['run', '--locked', '--release', '--bin', 'score', '--', 'data/samples/mathnote'], { missing: rust.problem ?? noData }),
        cargo('build for the web', ['build', '--locked', '--release', '--lib', '--target', target], { missing: noWasm }),
        { name: 'the web build reads a line', command: process.execPath, args: ['--test', ...nameTests, 'web/reader.test.mjs'], cwd: 'reader', tests: true, missing: noWasm ?? noData },
      ],
    };
  },

  async testsets(temporary) {
    const { python, version, problem } = await findPython('testsets/requirements.txt');
    const packages = npmProblem('formats');
    const check = (name, args, more) => ({ name, command: python, args, cwd: 'testsets', missing: problem, ...more });
    const node = (name, args, missing) => ({ name, command: process.execPath, args, cwd: 'testsets', missing });
    const book = join(temporary, 'book.pdf');
    const library = join(temporary, 'library');
    return {
      python: version,
      checks: [
        // -v prints each test's name as it starts.
        check('pytest', ['-m', 'pytest', '-v', '-rfEs'], { tests: true, minutes: 20 }),
        check('check the sets', ['tools/check.py'], { minutes: 20 }),
        node('check the proofs', ['tools/check-proofs.mjs'], packages),
        check('fresh steps of the same kinds', ['tools/make_steps.py', 'derivatives', 'units', '--seed', '2', '--out', join(temporary, 'fresh')]),
        check('make the 500-page PDF', ['tools/make_pdf.py', book]),
        check('check the 500-page PDF', ['tools/check_pdf.py', book]),
        check('make a library of 10,000 pages', ['tools/make_library.py', library, '--pages', '10000']),
        node('check the library', ['tools/check-library.mjs', library], problem ?? packages),
      ],
    };
  },
};

// Node's usual output, and the name of each test as it starts. The path is from an area's folder.
const nameTests = ['--test-reporter=spec', '--test-reporter-destination=stdout', '--test-reporter=../scripts/started.mjs', '--test-reporter-destination=stderr'];

/** npm is a script on Windows, so it needs a shell. */
function npmTest(folder, missing) {
  return { name: 'npm test', command: `npm test -- ${nameTests.join(' ')}`, args: [], cwd: folder, shell: true, tests: true, missing };
}

function rustStyle(cargo) {
  return [
    cargo('cargo fmt', ['fmt', '--check']),
    cargo('cargo clippy', ['clippy', '--locked', '--all-targets', '--', '-D', 'warnings']),
  ];
}

// ---- Reading the output of node --test, cargo test and pytest. ----

const failedTest = /^\s*(?:✖ |FAILED |ERROR |test .* FAILED$)/;
const errorMessage = /^\s*(?:error(?:\[\w+\])?:|Diff in |\w*Error(?: \[\w+\])?: )/;
const skippedTest = /^\s*(?:﹣ |SKIPPED |test .* \.\.\. ignored)/;
// From started.mjs, cargo (a file, or a test that is slow) and pytest.
const startedTest = /^(?:started: (.+)|\s+Running (.+?)(?: \(.*)?|test (.+) has been running for .*|(\S+\.py::.+?)(?: [A-Z]+ .*)?\s*)$/;

const linesOf = (output) => output.split(/\r?\n/).filter((line) => line.trim() !== '' && !/^(?:started|ended): /.test(line));

/** The first few lines, and how many more there are. */
function firstOf(lines, most) {
  const shown = lines.slice(0, most);
  if (lines.length > most) {
    shown.push(`and ${lines.length - most} more`);
  }
  return shown;
}

/** The names of the failed tests and the first errors or, if there are none, the end of the output. */
function failureLines(output, late) {
  // node --test names each failure as it happens, and again in a list at the end. Use only the list.
  const heading = '✖ failing tests:';
  const list = output.lastIndexOf(heading);
  let from = output;
  if (list >= 0) {
    from = output.slice(list + heading.length);
  }
  const names = [];
  const errors = [];
  for (const line of linesOf(from)) {
    if (failedTest.test(line)) {
      names.push(line.trim());
    } else if (errorMessage.test(line)) {
      errors.push(line.trim());
    }
  }
  if (names.length > 0) {
    return [...firstOf(names, mostLines), ...errors.slice(0, mostErrors)];
  }
  if (errors.length > 0) {
    return firstOf(errors, mostLines);
  }
  if (late) {
    return []; // The end of the output would only list tests that passed.
  }
  return linesOf(output).slice(-mostLines);
}

/** The last test or test file that started and, as far as the output says, didn't end. Or null. */
function lastStarted(output) {
  const open = [];
  for (const line of output.split(/\r?\n/)) {
    const match = line.match(startedTest);
    if (match) {
      open.push(match.slice(1).find(Boolean));
    } else if (line.startsWith('ended: ')) {
      const at = open.lastIndexOf(line.slice('ended: '.length));
      if (at >= 0) {
        open.splice(at, 1);
      }
    }
  }
  return open.at(-1) ?? null;
}

/** How many tests passed. A command that was stopped never prints its total, so count its lines. */
function countPassed(output, late) {
  let patterns = [
    /^ℹ pass (\d+)/gm, // node --test
    /^test result: \w+\. (\d+) passed/gm, // cargo test
    /(\d+) passed.* in [\d.]+s/g, // pytest
  ];
  if (late) {
    patterns = [/^\s*✔ /gm, /^test .* \.\.\. ok$/gm, /^\S+\.py::.* PASSED/gm];
  }
  let passed = 0;
  for (const pattern of patterns) {
    for (const [, count] of output.matchAll(pattern)) {
      passed += Number(count ?? 1);
    }
  }
  return passed;
}

/** Says when Node or Python here is not the version GitHub uses. */
function versionNotes(area, python) {
  const workflow = readFileSync(join(root, '.github', 'workflows', `${area}.yml`), 'utf8');
  const notes = [];
  const node = workflow.match(/node-version: "?(\d+)/)?.[1];
  const nodeHere = process.versions.node.split('.')[0];
  if (node && node !== nodeHere) {
    notes.push(`This used Node ${nodeHere}. GitHub uses ${node}.`);
  }
  const wanted = workflow.match(/python-version: "?(\d+\.\d+)/)?.[1];
  if (python && wanted && python !== wanted) {
    notes.push(`This used Python ${python}. GitHub uses ${wanted}.`);
  }
  return notes;
}

// ---- Running an area. ----

/** Runs one area's checks, one after another. Gives how many failed. */
async function runArea(area, logs) {
  const began = Date.now();
  temporary = mkdtempSync(join(tmpdir(), `nibla-${area}-`));
  const logFile = join(logs, `${area}.log`);
  const log = createWriteStream(logFile);
  let failed = 0;
  let passedTests = 0;
  let atLeast = '';
  const skipped = [];
  const cannotRun = new Map(); // what is missing, and the checks that need it
  try {
    const { checks, note, python, skipped: leftOut = [] } = await areas[area](temporary);
    skipped.push(...leftOut);
    const notes = versionNotes(area, python);
    if (note) {
      notes.unshift(note);
    }
    if (notes.length > 0) {
      console.log(`${area}: ${notes.join(' ')}`);
    }

    for (const { name, command, args, cwd = '.', minutes, env, shell, tests, missing } of checks) {
      log.write(`\n==== ${name}\n`);
      if (missing) {
        failed += 1;
        log.write(`${missing}\n`);
        cannotRun.set(missing, [...(cannotRun.get(missing) ?? []), name]);
        continue;
      }
      const { output, problem: ending, late } = await run(command, args, { cwd: join(root, cwd), minutes, env, shell, log });
      const passed = countPassed(output, late);
      passedTests += passed;
      let problem = ending;
      let lines = [];
      if (problem) {
        lines = failureLines(output, late);
      } else if (tests && passed === 0) {
        problem = 'It ran no tests.';
      }
      if (late && tests) {
        atLeast = 'at least ';
        const last = lastStarted(output);
        if (last) {
          problem += ` The last to start was: ${last}`;
        }
      }
      for (const line of output.split(/\r?\n/)) {
        if (skippedTest.test(line)) {
          skipped.push(line.trim());
        }
      }
      if (problem) {
        failed += 1;
        log.write(`\n${problem}\n`);
        console.log(`FAILED ${area}: ${name}. ${problem}`);
        for (const line of lines) {
          console.log(`    ${line.slice(0, 300)}`);
        }
      }
    }

    for (const [reason, names] of cannotRun) {
      console.log(`FAILED ${area}: could not run ${names.join(', ')}. ${reason}`);
    }

    const seconds = Math.round((Date.now() - began) / 1000);
    console.log(`${area}: ${checks.length - failed} of ${checks.length} checks passed, with ${atLeast}${passedTests} tests, in ${seconds} s. Full output: ${logFile}`);
    if (skipped.length > 0) {
      console.log(`    Not run: ${firstOf(skipped, mostSkipped).join('; ')}`);
    }
  } finally {
    await new Promise((closed) => log.end(closed));
    removeTemporary();
  }
  return failed;
}

function removeTemporary() {
  if (temporary) {
    try {
      rmSync(temporary, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    } catch (error) {
      console.log(`Could not remove ${temporary}: ${error.message}`);
    }
    temporary = null;
  }
}

for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.on(signal, () => {
    if (running) {
      stop(running);
    }
    removeTemporary();
    process.exit(130);
  });
}

const [choice = 'all', ...extra] = process.argv.slice(2);
const noSite = 'site: there are no site checks yet, so nothing was tested.';
if (choice === 'site') {
  console.log(noSite);
  process.exit(2);
}
if (extra.length > 0 || (choice !== 'all' && !Object.hasOwn(areas, choice))) {
  console.log(`Run: node scripts/test.mjs [${Object.keys(areas).join('|')}|all]`);
  process.exit(2);
}

let chosen = [choice];
if (choice === 'all') {
  chosen = Object.keys(areas);
}

// A new folder each time, so two copies of the project never write to the same log.
mkdirSync(join(tmpdir(), 'nibla-tests'), { recursive: true });
const logs = mkdtempSync(join(tmpdir(), 'nibla-tests', 'run-'));
let failed = 0;
// One area at a time: a laptop can't take two.
for (const area of chosen) {
  failed += await runArea(area, logs);
}
if (choice === 'all') {
  console.log(noSite);
}
if (failed > 0) {
  process.exitCode = 1;
}
