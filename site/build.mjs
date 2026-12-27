// Copies the page to an output folder and stamps in which build it is.
// The version comes from the iPad project, so the two can't drift apart.
// Usage: node site/build.mjs <commit> <output folder>
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);

export function versionFrom(project) {
  const versions = new Set([...project.matchAll(/MARKETING_VERSION = (.*);/g)].map((m) => m[1]));
  const [version] = versions;
  if (versions.size !== 1 || !/^\d+$/.test(version)) {
    throw new Error(`Expected one whole-number version in the iPad project, found: ${[...versions].join(", ") || "none"}`);
  }
  return version;
}

export async function build(commit, outputFolder) {
  if (!/^[0-9a-f]{7,40}$/.test(commit)) throw new Error(`Not a commit: ${commit}`);
  const project = await readFile(new URL("ios/Nibla.xcodeproj/project.pbxproj", root), "utf8");

  const page = await readFile(new URL("site/index.html", root), "utf8");
  const stamped = page.replaceAll("{{VERSION}}", versionFrom(project)).replaceAll("{{COMMIT}}", commit.slice(0, 7));
  if (stamped.includes("{{")) throw new Error("The page has a placeholder that nothing fills in");

  await mkdir(outputFolder, { recursive: true });
  await writeFile(join(outputFolder, "index.html"), stamped);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await build(process.argv[2] ?? "", process.argv[3] ?? "build/site");
