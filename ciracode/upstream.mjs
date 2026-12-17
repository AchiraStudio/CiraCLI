// Finds the newest stable Code - OSS release and, when it is ahead of the pin,
// moves upstream.json to it. Nothing is published from here: the change goes to
// a pull request, where the build and smoke test decide whether it can ship.
//   node ciracode/upstream.mjs check            print what is newer, if anything
//   node ciracode/upstream.mjs bump [out.md]    rewrite upstream.json, and describe the change
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const pinPath = join(here, "upstream.json");
const repo = "microsoft/vscode";

async function github(path) {
  const headers = { accept: "application/vnd.github+json", "user-agent": "ciracode-upstream" };
  if (process.env.GITHUB_TOKEN) headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  const response = await fetch(`https://api.github.com/repos/${repo}/${path}`, { headers });
  if (!response.ok) throw new Error(`GitHub answered ${response.status} for ${path}`);
  return response.json();
}

const raw = async (commit, file) => {
  const response = await fetch(`https://raw.githubusercontent.com/${repo}/${commit}/${file}`);
  if (!response.ok) throw new Error(`No ${file} at ${commit}`);
  return response.text();
};

export function compare(a, b) {
  const numbers = (tag) => tag.split(".").map(Number);
  const [x, y] = [numbers(a), numbers(b)];
  return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
}

async function main(command, notes) {
  const pin = JSON.parse(readFileSync(pinPath, "utf8"));
  const { tag_name: tag } = await github("releases/latest");
  if (!/^\d+\.\d+\.\d+$/.test(tag)) throw new Error(`Unexpected release tag ${tag}`);
  const newer = compare(tag, pin.tag) > 0;
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `newer=${newer}\ntag=${tag}\n`);
  if (!newer) return console.log(`CiraCode is on ${pin.tag}, the newest release.`);
  console.log(`Code - OSS ${tag} is newer than ${pin.tag}.`);
  if (command !== "bump") return;

  const { sha: commit } = await github(`commits/${tag}`);
  const node = (await raw(commit, ".nvmrc")).trim();
  const manager = JSON.parse(await raw(commit, "package.json")).packageManager ?? "";
  const pnpm = manager.startsWith("pnpm@") ? manager.slice(5).split("+")[0] : pin.pnpm;
  const { files = [], total_commits: commits } = await github(`compare/${pin.commit}...${commit}`);
  // The files apply.mjs writes to: a change here can break branding.
  const watched = [
    "product.json", "package.json", "build/gulpfile.reh.ts", "resources/server/", "src/vs/server/node/",
    "src/vs/platform/extensionManagement/node/", "src/vs/workbench/contrib/extensions/browser/extensions.contribution.ts",
    "src/vs/workbench/contrib/chat/browser/chat.shared.contribution.ts", "src/vs/workbench/browser/",
  ];
  const touched = files.map((f) => f.filename).filter((name) => watched.some((w) => name.startsWith(w)));

  writeFileSync(pinPath, `${JSON.stringify({ ...pin, tag, commit, node, pnpm, revision: 1 }, null, 2)}\n`);
  if (notes) {
    writeFileSync(notes, [
      `Moves CiraCode from Code - OSS ${pin.tag} to ${tag} (${commits} commits).`,
      "",
      `Compare: https://github.com/${repo}/compare/${pin.tag}...${tag}`,
      `Node ${pin.node} to ${node}, pnpm ${pin.pnpm} to ${pnpm}.`,
      "",
      touched.length ? `Check these, which CiraCode edits or depends on:\n${touched.map((f) => `- ${f}`).join("\n")}` : "No file CiraCode edits was changed (the comparison lists at most 300).",
      "",
      "Merge only after the `ciracode` workflow has built it and the smoke test passed. Publishing happens from main.",
      "",
    ].join("\n"));
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  await main(process.argv[2] ?? "check", process.argv[3]);
}
