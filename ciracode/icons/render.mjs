// Renders ciracode.svg into the PNG and ICO files the Windows build needs.
//   node ciracode/icons/render.mjs
// Uses the Edge that ships with Windows, so no image library is required.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const edge = [
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
].find(existsSync);
if (!edge) throw new Error("Microsoft Edge was not found.");

const svg = readFileSync(join(here, "ciracode.svg"), "utf8");
const work = mkdtempSync(join(tmpdir(), "ciracode-icons-"));

function render(size) {
  const page = join(work, `${size}.html`);
  const png = join(work, `${size}.png`);
  writeFileSync(page, `<style>*{margin:0}svg{display:block;width:${size}px;height:${size}px}</style>${svg}`);
  // Edge will not open a window smaller than a few hundred pixels, so crop with the viewport scale.
  execFileSync(edge, [
    "--headless=new",
    "--disable-gpu",
    "--hide-scrollbars",
    "--default-background-color=00000000",
    `--window-size=${size},${size}`,
    `--screenshot=${png}`,
    `--user-data-dir=${join(work, "profile")}`,
    pathToFileURL(page).href,
  ], { stdio: "ignore" });
  return readFileSync(png);
}

/** An .ico is a small directory followed by the images, which may be PNG. */
function ico(images) {
  const header = Buffer.alloc(6 + 16 * images.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  let offset = header.length;
  images.forEach(({ size, data }, i) => {
    const at = 6 + 16 * i;
    header.writeUInt8(size >= 256 ? 0 : size, at);
    header.writeUInt8(size >= 256 ? 0 : size, at + 1);
    header.writeUInt16LE(1, at + 4);
    header.writeUInt16LE(32, at + 6);
    header.writeUInt32LE(data.length, at + 8);
    header.writeUInt32LE(offset, at + 12);
    offset += data.length;
  });
  return Buffer.concat([header, ...images.map((image) => image.data)]);
}

try {
  writeFileSync(join(here, "code.ico"), ico([16, 24, 32, 48, 64, 128, 256].map((size) => ({ size, data: render(size) }))));
  writeFileSync(join(here, "code_70x70.png"), render(70));
  writeFileSync(join(here, "code_150x150.png"), render(150));
  writeFileSync(join(here, "preview.png"), render(512));
  console.log("Icons written.");
} finally {
  rmSync(work, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
}
