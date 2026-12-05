#!/usr/bin/env node
/**
 * Build script for the Open Pocket browser extension.
 *
 * There is no bundler on purpose: the extension is a handful of ES modules, so
 * `tsc` plus a copy of the static files is enough and the output stays readable.
 *
 *   node build.mjs             # Chromium (Chrome, Edge, Brave, Vivaldi)
 *   node build.mjs --firefox   # Firefox manifest
 *   node build.mjs --clean     # remove dist/
 */

import { execFileSync } from "node:child_process";
import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(fileURLToPath(import.meta.url));
const dist = path.join(root, "dist");
const args = new Set(process.argv.slice(2));
const firefox = args.has("--firefox");

async function main() {
  if (args.has("--clean")) {
    await rm(dist, { recursive: true, force: true });
    console.log("dist/ eliminado");
    return;
  }

  await rm(dist, { recursive: true, force: true });
  await mkdir(dist, { recursive: true });

  const tsc = path.join(root, "node_modules", "typescript", "bin", "tsc");
  if (!existsSync(tsc)) {
    throw new Error(
      "No encuentro TypeScript. Ejecuta `pnpm install` dentro de extension/ primero.",
    );
  }
  console.log("compilando TypeScript…");
  execFileSync(process.execPath, [tsc, "-p", path.join(root, "tsconfig.json")], {
    stdio: "inherit",
    cwd: root,
  });

  const manifestSource = firefox ? "manifest.firefox.json" : "manifest.json";
  const manifest = JSON.parse(await readFile(path.join(root, manifestSource), "utf8"));
  await writeFile(
    path.join(dist, "manifest.json"),
    `${JSON.stringify(manifest, null, 2)}\n`,
    "utf8",
  );

  for (const file of ["popup.html", "options.html", "styles.css"]) {
    await cp(path.join(root, "assets", file), path.join(dist, file));
  }
  await cp(path.join(root, "icons"), path.join(dist, "icons"), { recursive: true });

  const files = [
    "manifest.json",
    "background.js",
    "popup.js",
    "options.js",
    "api.js",
    "capture.js",
    "config.js",
    "messages.js",
    "model.js",
    "storage.js",
    "popup.html",
    "options.html",
    "styles.css",
    "icons/",
  ];
  console.log(`\nExtensión construida (${firefox ? "Firefox" : "Chromium"}) en dist/`);
  console.log(`  ${files.join("\n  ")}`);
  console.log(
    "\nCárgala como extensión desempaquetada desde extension/dist (ver docs/extension-dev-mode.md).",
  );
}

main().catch((error) => {
  console.error(`\nerror: ${error.message}`);
  process.exit(1);
});
