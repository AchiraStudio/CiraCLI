// Release helper.
//   npm run release -- 0.1.3   bump, write the changelog, commit, tag and push
//   node scripts/release.mjs notes v0.1.3   release notes for a tag (used by CI)
//   node scripts/release.mjs check v0.1.3   fail if the tag and app version differ
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";

const CHANGELOG = "CHANGELOG.md";
const read = (path) => readFileSync(path, "utf8");
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const [command, argument = ""] = process.argv.slice(2);

function versions() {
  return {
    "package.json": JSON.parse(read("package.json")).version,
    "src-tauri/tauri.conf.json": JSON.parse(read("src-tauri/tauri.conf.json")).version,
    "src-tauri/Cargo.toml": /^version = "([^"]+)"/m.exec(read("src-tauri/Cargo.toml"))[1],
  };
}

/** The changelog section for a version, without its heading. */
function section(version) {
  if (!existsSync(CHANGELOG)) return "";
  const parts = read(CHANGELOG).replace(/\r\n/g, "\n").split(/^## /m);
  const found = parts.find((part) => part.split(/\s/)[0] === version);
  return found ? found.slice(found.indexOf("\n") + 1).trim() : "";
}

/** Commit subjects since the previous release tag, as a list. */
function commitsSinceLastTag(upTo) {
  let previous = "";
  try {
    previous = git("describe", "--tags", "--abbrev=0", "--match", "v*", `${upTo}^`);
  } catch {}
  const range = previous ? `${previous}..${upTo}` : upTo;
  return git("log", range, "--no-merges", "--pretty=- %s")
    .split("\n")
    .filter((line) => line && !/^- release /i.test(line))
    .join("\n");
}

if (command === "notes") {
  const version = argument.replace(/^v/, "");
  console.log(section(version) || commitsSinceLastTag(argument) || "Fixes and improvements.");
} else if (command === "check") {
  const version = argument.replace(/^v/, "");
  const wrong = Object.entries(versions()).filter(([, found]) => found !== version);
  if (wrong.length > 0) {
    console.error(`Tag ${argument} does not match: ${wrong.map(([f, v]) => `${f} is ${v}`).join(", ")}`);
    process.exit(1);
  }
} else if (/^\d+\.\d+\.\d+$/.test(command ?? "")) {
  if (git("status", "--porcelain", "--untracked-files=no")) {
    console.error("Commit or stash your changes first.");
    process.exit(1);
  }
  const version = command;
  const current = versions()["package.json"];
  const bump = (path, pattern, times = 1) => {
    let text = read(path);
    for (let i = 0; i < times; i++) text = text.replace(pattern, (_, start, end) => `${start}${version}${end}`);
    writeFileSync(path, text);
  };
  const escaped = current.replaceAll(".", "\\.");
  const json = new RegExp(`("version": ")${escaped}(")`);
  bump("package.json", json);
  bump("package-lock.json", json, 2);
  bump("src-tauri/tauri.conf.json", json);
  bump("src-tauri/Cargo.toml", new RegExp(`^(version = ")${escaped}(")`, "m"));
  const crate = /^name = "([^"]+)"/m.exec(read("src-tauri/Cargo.toml"))[1];
  bump("src-tauri/Cargo.lock", new RegExp(`(name = "${crate}"\\r?\\nversion = ")${escaped}(")`));

  if (!section(version)) {
    const today = new Date().toISOString().slice(0, 10);
    const notes = commitsSinceLastTag("HEAD") || "- Fixes and improvements.";
    const old = existsSync(CHANGELOG) ? read(CHANGELOG) : "# Changelog\n";
    const at = old.indexOf("\n## ");
    const entry = `\n## ${version} - ${today}\n\n${notes}\n`;
    writeFileSync(CHANGELOG, at < 0 ? old + entry : old.slice(0, at) + entry + old.slice(at));
  }

  git("add", "package.json", "package-lock.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock", CHANGELOG);
  git("commit", "-m", `Release ${version}`);
  git("tag", "-a", `v${version}`, "-m", `CiraCLI ${version}`);
  git("push", "--atomic", "origin", "HEAD", `v${version}`);
  console.log(`Pushed v${version}. GitHub Actions is building the release.`);
} else {
  console.error("Usage: npm run release -- <x.y.z>");
  process.exit(1);
}
