// Checks a library made by make_library.py. Usage: node tools/check-library.mjs DIR [EVERY]
// (run `npm ci` in ../formats first)
//
// It checks every page against the shared page format, or one page in EVERY to save time,
// and that library.json and the pages agree. Then it runs every search again by reading
// all the text, which shares no code with the Python that wrote the answers.
import { createHash } from 'node:crypto';
import { createReadStream, readFileSync, readdirSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { createGunzip } from 'node:zlib';
import { pageProblems } from '../../formats/validate.mjs';

const [dir, every = '1'] = process.argv.slice(2);
const json = (name) => JSON.parse(readFileSync(`${dir}/${name}`, 'utf8'));
const lines = (name) => createInterface({ input: createReadStream(`${dir}/${name}`).pipe(createGunzip()), crlfDelay: Infinity });
let failed = 0;
const fail = (what) => {
  failed += 1;
  if (failed <= 30) console.log(what);
};

const { folders, notebooks, starred_pages: starred, trashed_pages: thrown } = json('library.json');
const folderIds = new Map(folders.map((f) => [f.id, f]));
const inTrash = (folder) => {
  // No real folder is this deep, so stop there in case two folders are inside each other.
  for (let f = folderIds.get(folder), depth = 0; f && depth <= folders.length; f = folderIds.get(f.parent), depth += 1) if (f.trashed) return true;
  return false;
};
for (const f of folders) if (f.parent && !folderIds.has(f.parent)) fail(`folder ${f.name} is inside a missing folder`);
for (const f of folders) {
  let up = f;
  for (let depth = 0; up && depth <= folders.length; depth += 1) up = folderIds.get(up.parent);
  if (up) fail(`folder ${f.name} is inside itself`);
}
const owner = new Map();
const byFile = new Map();
for (const book of notebooks) {
  if (book.folder && !folderIds.has(book.folder)) fail(`notebook ${book.title} is in a missing folder`);
  if (book.file) byFile.set(book.file, book);
  for (const id of book.pages) {
    if (owner.has(id)) fail(`page ${id} is in two notebooks`);
    owner.set(id, book);
  }
}

for (const id of [...starred, ...thrown]) if (!owner.has(id)) fail(`page ${id} is starred or in the trash, but in no notebook`);
const gone = new Set(thrown);
if (new Set(starred).size !== starred.length || gone.size !== thrown.length) fail('a page is starred or thrown away twice');

const words = (text) => new Set(text.toLowerCase().match(/[\p{L}\p{N}\p{M}_]+/gu) ?? []);
const searches = json('searches.json').map((s) => ({ ...s, wanted: s.search.toLowerCase().split(' '), kept: [], trash: 0 }));
if (!searches.length) fail('there are no searches');
function look(where, text, trashed) {
  const has = words(text);
  for (const s of searches) {
    if (!s.wanted.every((w) => has.has(w))) continue;
    if (trashed) s.trash += 1;
    else s.kept.push(where);
  }
}

const pdfText = new Map();
for await (const line of lines('pdf-text.jsonl.gz')) {
  const { file, page, text } = JSON.parse(line);
  pdfText.set(byFile.get(file).pages[page - 1], text);
}
let count = 0;
let strokes = 0;
const seen = new Set();
for (const name of readdirSync(dir).filter((f) => f.startsWith('pages-')).sort()) {
  for await (const line of lines(name)) {
    const page = JSON.parse(line);
    const book = owner.get(page.id);
    if (!book) fail(`page ${page.id} is in no notebook`);
    if (seen.has(page.id)) fail(`page ${page.id} is saved twice`);
    seen.add(page.id);
    if (page.paper.kind === 'file' && (page.paper.file !== book.file || book.pages[page.paper.page - 1] !== page.id)) {
      fail(`page ${page.id} shows the wrong PDF page`);
    }
    strokes += page.items.length;
    if (count % Number(every) === 0) for (const p of pageProblems(page)) fail(`page ${page.id}: ${p}`);
    look(`page ${page.id}`, `${pdfText.get(page.id) ?? ''} ${page.bookmark?.note ?? ''}`, gone.has(page.id) || book.trashed || inTrash(book.folder));
    count += 1;
  }
}
if (seen.size !== owner.size) fail(`${owner.size} pages listed, ${seen.size} saved`);
for (const book of notebooks) look(`notebook ${book.id}`, book.title, book.trashed || inTrash(book.folder));

for (const s of searches) {
  const found = s.kept.sort();
  const print = createHash('sha256').update(found.join('\n')).digest('hex');
  const same = s.finds ? JSON.stringify(found) === JSON.stringify(s.finds) : print === s.fingerprint;
  if (!same || found.length !== s.count || s.trash !== s.in_trash) fail(`search "${s.search}": found ${found.length}, expected ${s.count}`);
}
console.log(`${count} pages, ${strokes} strokes and typed lines, ${searches.length} searches, ${failed} wrong`);
process.exitCode = failed ? 1 : 0;
