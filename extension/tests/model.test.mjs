// Pure model helpers: collection tree, tag suggestions and highlight matching.

import assert from "node:assert/strict";
import test from "node:test";

import {
  appendTag,
  collectionGroups,
  currentTagQuery,
  hasHighlight,
  normalizeHighlightText,
  selectionPreview,
  tagSuggestions,
  toCollectionId,
} from "../dist/model.js";

const data = {
  schemaVersion: 1,
  collections: [
    {
      id: "c_seg",
      title: "Seguridad",
      parentId: null,
      sort: 0,
      icon: "shield",
      color: "#e5484d",
      view: "list",
      path: "Seguridad",
      directCount: 1,
      totalCount: 3,
      createdAt: "2026-12-05T04:00:00Z",
      updatedAt: "2026-12-05T04:00:00Z",
    },
    {
      id: "c_hack",
      title: "Hacking",
      parentId: "c_seg",
      sort: 0,
      icon: null,
      color: null,
      view: "list",
      path: "Seguridad/Hacking",
      directCount: 2,
      totalCount: 2,
      createdAt: "2026-12-05T04:00:00Z",
      updatedAt: "2026-12-05T04:00:00Z",
    },
  ],
  unsorted: { id: "-1", title: "Sin clasificar", path: "Sin clasificar", count: 4 },
  trash: { id: "-99", title: "Papelera", path: "Papelera", count: 1 },
  count: 2,
};

test("collection ids map Unsorted to null", () => {
  assert.equal(toCollectionId("-1"), null);
  assert.equal(toCollectionId(""), null);
  assert.equal(toCollectionId(null), null);
  assert.equal(toCollectionId(" c_seg "), "c_seg");
});

test("recent collections come first and are not repeated", () => {
  const groups = collectionGroups(data, ["c_hack", "-1"], "");
  assert.deepEqual(
    groups.map((group) => group.title),
    ["Recientes", "Colecciones"],
  );
  assert.deepEqual(
    groups[0].items.map((item) => item.id),
    ["c_hack", null],
  );
  assert.deepEqual(
    groups[1].items.map((item) => item.id),
    ["c_seg"],
  );
});

test("search flattens the path and filters collections", () => {
  const groups = collectionGroups(data, [], "hack");
  assert.equal(groups.length, 1);
  assert.equal(groups[0].title, "Resultados");
  assert.equal(groups[0].items.length, 1);
  assert.equal(groups[0].items[0].label, "Seguridad › Hacking");
  assert.equal(groups[0].items[0].depth, 1);
});

test("trash is never offered as a destination", () => {
  const labels = collectionGroups(data, [], "").flatMap((group) =>
    group.items.map((item) => item.label),
  );
  assert.equal(labels.includes("Papelera"), false);
  assert.equal(labels.includes("Sin clasificar"), true);
});

test("without a collections response the picker still offers Unsorted", () => {
  const groups = collectionGroups(null, [], "");
  assert.deepEqual(
    groups[0].items.map((item) => item.label),
    ["Sin clasificar"],
  );
});

test("tag suggestions skip selected tags and prefer the most used", () => {
  const all = [
    { tag: "rust", count: 9 },
    { tag: "datos", count: 3 },
    { tag: "diseno", count: 7 },
    { tag: "lectura", count: 2 },
  ];
  assert.deepEqual(
    tagSuggestions(all, ["datos"], "").map((row) => row.tag),
    ["rust", "diseno", "lectura"],
  );
  assert.deepEqual(
    tagSuggestions(all, [], "di").map((row) => row.tag),
    ["diseno"],
  );
});

test("current tag query only looks after the last comma", () => {
  assert.equal(currentTagQuery("rust, dis"), "dis");
  assert.equal(currentTagQuery("rust"), "rust");
  assert.equal(currentTagQuery(""), "");
});

test("clicking a suggestion appends without duplicating", () => {
  assert.equal(appendTag("", "#Rust"), "rust");
  assert.equal(appendTag("rust", "Rust"), "rust");
  assert.equal(appendTag("rust, datos", "lectura"), "rust, datos, lectura");
});

test("the same highlight is detected ignoring case and whitespace", () => {
  assert.equal(normalizeHighlightText("  Hola\n mundo "), "hola mundo");
  assert.equal(hasHighlight([{ text: "Hola   mundo" }], "hola mundo"), true);
  assert.equal(hasHighlight([{ text: "hola" }], "hola mundo"), false);
  assert.equal(hasHighlight([], "hola"), false);
});

test("selection previews collapse whitespace and truncate", () => {
  assert.equal(selectionPreview("uno\n dos   tres"), "uno dos tres");
  assert.equal(selectionPreview("abcdef", 5), "abcd…");
});
