// Packaging checks: the built manifest must expose the v2 UI, the context menu
// permission and both shortcuts for every supported browser.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const root = new URL("../", import.meta.url);
const chromium = JSON.parse(await readFile(new URL("dist/manifest.json", root), "utf8"));
const firefox = JSON.parse(
  await readFile(new URL("manifest.firefox.json", root), "utf8"),
);
const packageJson = JSON.parse(await readFile(new URL("package.json", root), "utf8"));
const popup = await readFile(new URL("dist/popup.html", root), "utf8");
const background = await readFile(new URL("dist/background.js", root), "utf8");

test("Chromium manifest has the v2 permissions and shortcuts", () => {
  assert.equal(chromium.manifest_version, 3);
  assert.equal(chromium.version, packageJson.version);
  assert.equal(chromium.minimum_chrome_version, "114");
  assert.deepEqual(chromium.permissions, [
    "activeTab",
    "scripting",
    "storage",
    "contextMenus",
  ]);
  assert.deepEqual(chromium.host_permissions, [
    "http://127.0.0.1/*",
    "http://localhost/*",
  ]);
  assert.equal(chromium.commands["save-page"].suggested_key.default, "Alt+Shift+S");
  assert.equal(chromium.commands["highlight-selection"].suggested_key.default, "Alt+Shift+H");
});

test("Firefox uses the menus permission and an event page", () => {
  assert.equal(firefox.version, packageJson.version);
  assert.deepEqual(firefox.permissions, ["activeTab", "scripting", "storage", "menus"]);
  assert.deepEqual(firefox.background.scripts, ["background.js"]);
  assert.equal(firefox.commands["save-page"].suggested_key.default, "Alt+Shift+S");
  assert.equal(firefox.commands["highlight-selection"].suggested_key.default, "Alt+Shift+H");
});

test("the manifest does not ask for permanent content scripts", () => {
  assert.equal("content_scripts" in chromium, false);
  assert.equal("content_scripts" in firefox, false);
  assert.equal("tabs" in chromium.permissions, false);
});

test("the popup ships the v2 controls", () => {
  for (const id of [
    "collection-toggle",
    "collection-search",
    "collection-list",
    "tag-suggestions",
    "notes",
    "selection-preview",
    "highlight-colors",
    "save-highlight",
    "retry",
  ]) {
    assert.match(popup, new RegExp(`id="${id}"`));
  }
});

test("the service worker registers both context menu actions", () => {
  assert.match(background, /open-pocket-save-page/);
  assert.match(background, /open-pocket-save-highlight/);
  assert.match(background, /open-pocket\/save-highlight/);
});
