// Describes a release for CiraCLI's updater. CI signs the file this writes, and
// CiraCLI only installs a zip whose hash is in a manifest with a valid signature.
//   node ciracode/manifest.mjs <zip> <download url> <out.json>
import { createHash } from "node:crypto";
import { createReadStream, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { version } from "./apply.mjs";

const [zip, url, out] = process.argv.slice(2);
if (!zip || !url || !out) {
  console.error("Usage: node manifest.mjs <zip> <download url> <out.json>");
  process.exit(1);
}
const upstream = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), "upstream.json"), "utf8"));

const hash = createHash("sha256");
for await (const chunk of createReadStream(zip)) hash.update(chunk);

writeFileSync(out, `${JSON.stringify({
  version,
  upstream: { tag: upstream.tag, commit: upstream.commit },
  file: basename(zip),
  url,
  sha256: hash.digest("hex"),
  size: statSync(zip).size,
}, null, 2)}\n`);
console.log(readFileSync(out, "utf8"));
