// Contract tests for the local API client. A fake `fetch` records the exact
// request the extension makes, including the v1 fallback.

import assert from "node:assert/strict";
import test from "node:test";

import {
  asFailure,
  bookmarkUrlKey,
  createHighlight,
  findBookmarkByUrl,
  health,
  isMissingRoute,
  isUnsupported,
  listCollections,
  saveBookmark,
  updateBookmark,
} from "../dist/api.js";
import { DEFAULT_SETTINGS } from "../dist/config.js";

const settings = { ...DEFAULT_SETTINGS, token: "secret-token" };

function jsonResponse(status, body) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

async function withFetch(handler, run) {
  const original = globalThis.fetch;
  globalThis.fetch = handler;
  try {
    return await run();
  } finally {
    globalThis.fetch = original;
  }
}

test("saving uses /v1/bookmarks with collection, note and bearer token", async () => {
  const calls = [];
  const saved = {
    id: "20261205T120000Z-abc",
    title: "Título",
    url: "https://example.com/a",
    status: "unread",
    tags: ["rust"],
    type: "link",
    collectionId: "c_seg",
    wordCount: 0,
    readingMinutes: 0,
    savedAt: "2026-12-05T12:00:00Z",
    alreadyExisted: false,
    extractionFailed: false,
    message: "Marcador guardado",
  };
  const result = await withFetch(
    async (url, init) => {
      calls.push({ url, init });
      return jsonResponse(201, saved);
    },
    () =>
      saveBookmark(settings, {
        url: "https://example.com/a",
        title: "Título",
        tags: ["rust"],
        notes: "mi nota",
        collectionId: "c_seg",
      }),
  );

  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "http://127.0.0.1:47821/v1/bookmarks");
  assert.equal(calls[0].init.method, "POST");
  assert.equal(calls[0].init.headers.Authorization, "Bearer secret-token");
  assert.equal(calls[0].init.headers["Content-Type"], "application/json");
  const body = JSON.parse(calls[0].init.body);
  assert.equal(body.collectionId, "c_seg");
  assert.equal(body.notes, "mi nota");
  assert.deepEqual(body.tags, ["rust"]);
  assert.equal(result.id, saved.id);
});

test("a v1 server gets the v1 payload after a 404 not_found", async () => {
  const calls = [];
  const legacy = {
    id: "legacy-1",
    title: "Título",
    url: "https://example.com/a",
    status: "unread",
    tags: ["rust"],
    wordCount: 2,
    readingMinutes: 1,
    savedAt: "2026-12-05T12:00:00Z",
    alreadyExisted: false,
    extractionFailed: false,
    message: "Artículo guardado",
  };
  const result = await withFetch(
    async (url, init) => {
      calls.push({ url, init });
      if (calls.length === 1) {
        return jsonResponse(404, {
          error: { code: "not_found", message: "esa ruta no existe" },
        });
      }
      return jsonResponse(201, legacy);
    },
    () =>
      saveBookmark(settings, {
        url: "https://example.com/a",
        tags: ["rust"],
        notes: "mi nota",
        collectionId: "c_seg",
      }),
  );

  assert.equal(calls.length, 2);
  assert.equal(calls[0].url, "http://127.0.0.1:47821/v1/bookmarks");
  assert.equal(calls[1].url, "http://127.0.0.1:47821/v1/articles");
  const legacyBody = JSON.parse(calls[1].init.body);
  assert.equal("collectionId" in legacyBody, false);
  assert.equal(legacyBody.notes, "mi nota");
  assert.equal(result.collectionId, null);
  assert.equal(result.type, "link");
  assert.equal(result.highlights, 0);
});

test("a missing collection is not mistaken for an old server", async () => {
  await withFetch(
    async () =>
      jsonResponse(404, {
        error: { code: "collection_not_found", message: "colección inexistente" },
      }),
    async () => {
      await assert.rejects(
        () =>
          saveBookmark(settings, {
            url: "https://example.com/a",
            tags: [],
            collectionId: "c_missing",
          }),
        (error) => {
          const failure = asFailure(error);
          assert.equal(failure.kind, "notFound");
          assert.equal(failure.code, "collection_not_found");
          assert.equal(isMissingRoute(failure), false);
          return true;
        },
      );
    },
  );
});

test("collections report an unsupported v1 server", async () => {
  await withFetch(
    async () =>
      jsonResponse(404, {
        error: { code: "not_found", message: "esa ruta no existe" },
      }),
    async () => {
      await assert.rejects(
        () => listCollections(settings),
        (error) => {
          const failure = asFailure(error);
          assert.equal(failure.kind, "unsupported");
          assert.equal(isUnsupported(failure), true);
          assert.equal(isMissingRoute(failure), true);
          return true;
        },
      );
    },
  );
});

test("highlights are posted to the bookmark subresource", async () => {
  const calls = [];
  const highlight = {
    id: "h_12345678",
    text: "texto",
    note: "",
    color: "blue",
    createdAt: "2026-12-05T12:00:00Z",
    position: null,
  };
  const result = await withFetch(
    async (url, init) => {
      calls.push({ url, init });
      return jsonResponse(201, highlight);
    },
    () => createHighlight(settings, "id con espacio", { text: "texto", color: "blue" }),
  );

  assert.equal(calls[0].url, "http://127.0.0.1:47821/v1/bookmarks/id%20con%20espacio/highlights");
  const body = JSON.parse(calls[0].init.body);
  assert.deepEqual(body, { text: "texto", color: "blue" });
  assert.equal(result.id, highlight.id);
});

test("a 401 is reported as an invalid token", async () => {
  await withFetch(
    async () => jsonResponse(401, { error: { code: "unauthorized", message: "falta el token" } }),
    async () => {
      await assert.rejects(
        () => health(settings),
        (error) => {
          const failure = asFailure(error);
          assert.equal(failure.kind, "unauthorized");
          assert.equal(failure.status, 401);
          return true;
        },
      );
    },
  );
});

test("URL keys match the desktop normalization", () => {
  assert.equal(
    bookmarkUrlKey("https://www.Example.com/a/?x=1#top"),
    "https://example.com/a?x=1",
  );
  assert.equal(
    bookmarkUrlKey("https://example.com/a"),
    bookmarkUrlKey("https://example.com/a/"),
  );
});

test("an existing bookmark is found by normalized URL", async () => {
  const calls = [];
  const item = {
    id: "abc",
    title: "Título",
    url: "https://example.com/a/",
    tags: ["rust"],
    collectionId: "c_1",
    description: "",
  };
  const found = await withFetch(
    async (url) => {
      calls.push(url);
      return jsonResponse(200, { items: [item], count: 1, total: 1 });
    },
    () => findBookmarkByUrl(settings, "https://www.example.com/a#section"),
  );
  assert.equal(found?.id, "abc");
  assert.match(calls[0], /^http:\/\/127\.0\.0\.1:47821\/v1\/bookmarks\?q=/);
  assert.match(calls[0], /includeArchived=true/);
  assert.match(decodeURIComponent(calls[0]), /"https:\/\/www\.example\.com\/a#section"/);
});

test("updating an existing bookmark uses PATCH, not POST", async () => {
  const calls = [];
  const article = {
    id: "abc",
    title: "Título",
    url: "https://example.com/a",
    tags: ["rust", "datos"],
    collectionId: null,
    description: "",
    notes: "nota",
    status: "unread",
    type: "link",
    favorite: false,
    highlights: [],
    wordCount: 10,
    readingMinutes: 1,
    savedAt: "2026-12-05T12:00:00Z",
  };
  const result = await withFetch(
    async (url, init) => {
      calls.push({ url, init });
      return jsonResponse(200, article);
    },
    () =>
      updateBookmark(settings, "abc", {
        title: "Título",
        tags: ["rust", "datos"],
        notes: "nota",
        collectionId: null,
      }),
  );

  assert.equal(calls[0].url, "http://127.0.0.1:47821/v1/bookmarks/abc");
  assert.equal(calls[0].init.method, "PATCH");
  const body = JSON.parse(calls[0].init.body);
  assert.deepEqual(body.tags, ["rust", "datos"]);
  assert.equal(body.collectionId, null);
  assert.equal(result.status, "unread");
  assert.equal(result.highlights.length, 0);
});

test("a missing token fails before any network request", async () => {
  let called = false;
  await withFetch(
    async () => {
      called = true;
      return jsonResponse(200, {});
    },
    async () => {
      await assert.rejects(
        () => health({ ...settings, token: "" }),
        (error) => asFailure(error).kind === "config",
      );
    },
  );
  assert.equal(called, false);
});
