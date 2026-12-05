// Tests for the pure parts of the extension (no `chrome.*` needed).
//
// Run after building: `pnpm build && pnpm test`

import assert from "node:assert/strict";
import test from "node:test";

import {
  DEFAULT_SETTINGS,
  isHighlightColor,
  mergeTags,
  normalize,
  parseTags,
} from "../dist/config.js";

test("normalize trims the base URL and removes trailing slashes", () => {
  const settings = normalize({ ...DEFAULT_SETTINGS, baseUrl: "  http://127.0.0.1:47821///  " });
  assert.equal(settings.baseUrl, "http://127.0.0.1:47821");
});

test("normalize falls back to the default URL when empty", () => {
  const settings = normalize({ ...DEFAULT_SETTINGS, baseUrl: "" });
  assert.equal(settings.baseUrl, DEFAULT_SETTINGS.baseUrl);
});

test("normalize clamps the timeout to a sane range", () => {
  assert.equal(normalize({ ...DEFAULT_SETTINGS, timeoutSeconds: 1 }).timeoutSeconds, 5);
  assert.equal(normalize({ ...DEFAULT_SETTINGS, timeoutSeconds: 9999 }).timeoutSeconds, 120);
  assert.equal(normalize({ ...DEFAULT_SETTINGS, timeoutSeconds: 30 }).timeoutSeconds, 30);
  assert.equal(normalize({ ...DEFAULT_SETTINGS, timeoutSeconds: Number.NaN }).timeoutSeconds, 25);
});

test("tokens are trimmed but not modified otherwise", () => {
  const settings = normalize({ ...DEFAULT_SETTINGS, token: "  abc123  " });
  assert.equal(settings.token, "abc123");
});

test("tags are lowercased, de-duplicated and stripped of hashes", () => {
  assert.deepEqual(parseTags("#Rust, rust , Lectura Lenta,,  "), ["rust", "lectura lenta"]);
});

test("tags are capped at 40 characters", () => {
  const [tag] = parseTags("x".repeat(80));
  assert.equal(tag?.length, 40);
});

test("sendHtml is coerced to a boolean", () => {
  assert.equal(normalize({ ...DEFAULT_SETTINGS, sendHtml: 1 }).sendHtml, true);
  assert.equal(normalize({ ...DEFAULT_SETTINGS, sendHtml: 0 }).sendHtml, false);
});

test("default settings point at loopback", () => {
  assert.match(DEFAULT_SETTINGS.baseUrl, /^http:\/\/127\.0\.0\.1:\d+$/);
  assert.equal(DEFAULT_SETTINGS.token, "");
  assert.equal(DEFAULT_SETTINGS.sendHtml, false);
});

test("default tags come before the ones typed in the popup", () => {
  assert.deepEqual(mergeTags(["#Lectura"], ["rust", "lectura "]), ["lectura", "rust"]);
});

test("the highlight colour is validated and falls back to yellow", () => {
  assert.equal(DEFAULT_SETTINGS.defaultHighlightColor, "yellow");
  assert.equal(
    normalize({ ...DEFAULT_SETTINGS, defaultHighlightColor: "blue" }).defaultHighlightColor,
    "blue",
  );
  assert.equal(
    normalize({ ...DEFAULT_SETTINGS, defaultHighlightColor: "chartreuse" })
      .defaultHighlightColor,
    "yellow",
  );
  assert.equal(isHighlightColor("purple"), true);
  assert.equal(isHighlightColor("violet"), false);
});
