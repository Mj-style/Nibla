import assert from "node:assert/strict";
import { mkdtemp, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { build, versionFrom } from "./build.mjs";

const folder = () => mkdtemp(join(tmpdir(), "nibla-site-"));

test("the page shows its version and short commit", async () => {
  const out = await folder();
  await build("0123456789abcdef0123456789abcdef01234567", out);
  const page = await readFile(join(out, "index.html"), "utf8");
  assert.match(page, /<h1>Nibla<\/h1>/);
  const project = await readFile(new URL("../ios/Nibla.xcodeproj/project.pbxproj", import.meta.url), "utf8");
  assert.ok(page.includes(`Version ${versionFrom(project)}<`));
  assert.match(page, /<code>0123456<\/code>/);
  assert.doesNotMatch(page, /\{\{/);
});

test("a build without a real commit is refused", async () => {
  await assert.rejects(build("", await folder()), /Not a commit/);
  await assert.rejects(build("<script>", await folder()), /Not a commit/);
});

test("the version comes from the iPad project, and a mismatch is refused", () => {
  assert.equal(versionFrom("MARKETING_VERSION = 7;\nMARKETING_VERSION = 7;"), "7");
  assert.throws(() => versionFrom("MARKETING_VERSION = 1;\nMARKETING_VERSION = 2;"), /found: 1, 2/);
  assert.throws(() => versionFrom("MARKETING_VERSION = 1;\nMARKETING_VERSION = 1.1;"), /found: 1, 1.1/);
  assert.throws(() => versionFrom(""), /found: none/);
});
