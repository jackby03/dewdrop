/**
 * Service worker: the only place that talks to the local API.
 *
 * It also owns the context menu, the keyboard shortcuts and the toolbar badge,
 * so a save from the menu keeps working with the popup closed.
 */

import {
  asFailure,
  bookmarkHighlights,
  createHighlight,
  findBookmarkByUrl,
  health,
  listCollections,
  listTags,
  saveBookmark,
  updateBookmark,
} from "./api.js";
import type {
  ApiFailure,
  BookmarkPatch,
  BookmarkSummary,
  SaveBookmarkPayload,
  SaveResult,
} from "./api.js";
import { readPage } from "./capture.js";
import type { CaptureOptions, PageCapture } from "./capture.js";
import { isHighlightColor, loadSettings, mergeTags } from "./config.js";
import type { Settings } from "./config.js";
import type {
  CollectionsResponse,
  HealthResponse,
  InspectResult,
  LookupMessage,
  LookupResponse,
  PopupMessage,
  SaveHighlightMessage,
  SaveMessage,
  SaveResponse,
  TagsResponse,
} from "./messages.js";
import { hasHighlight, toCollectionId } from "./model.js";

const MAX_HIGHLIGHT_CHARS = 10_000;
const MAX_NOTE_CHARS = 2_000;
const MAX_HTML_CHARS = 900_000;
const MAX_SELECTION_CHARS = 10_000;

const MENU_ROOT = "open-pocket-root";
const MENU_SAVE = "open-pocket-save-page";
const MENU_HIGHLIGHT = "open-pocket-save-highlight";
const MENU_OPTIONS = "open-pocket-options";

/** The menus API is `menus` in Firefox and `contextMenus` in Chromium. */
const chromeMenus = chrome.contextMenus;
const browserMenus = (
  globalThis as unknown as { browser?: { menus?: typeof chrome.contextMenus } }
).browser?.menus;
const menus = chromeMenus ?? browserMenus;
/** Firefox's `browser.menus` is promise-based; the `chrome` alias is callback-based. */
const menusUsePromises = !chromeMenus && Boolean(browserMenus);

chrome.runtime.onMessage.addListener((message: unknown, _sender, sendResponse) => {
  const request = message as Partial<PopupMessage> | undefined;
  switch (request?.type) {
    case "open-pocket/save":
      void saveFromMessage(request as SaveMessage).then(sendResponse);
      return true;
    case "open-pocket/save-highlight":
      void saveFromMessage(request as SaveHighlightMessage).then(sendResponse);
      return true;
    case "open-pocket/health":
      void handleHealth().then(sendResponse);
      return true;
    case "open-pocket/inspect":
      void handleInspect().then(sendResponse);
      return true;
    case "open-pocket/collections":
      void handleCollections().then(sendResponse);
      return true;
    case "open-pocket/tags":
      void handleTags().then(sendResponse);
      return true;
    case "open-pocket/lookup":
      void handleLookup((request as LookupMessage).url).then(sendResponse);
      return true;
    default:
      return false;
  }
});

// ---------------------------------------------------------------------------
// Save
// ---------------------------------------------------------------------------

async function saveFromMessage(
  message: SaveMessage | SaveHighlightMessage,
  tabOverride?: chrome.tabs.Tab,
  selectionFallback?: string,
): Promise<SaveResponse> {
  const settings = await loadSettings();
  if (!settings.token) {
    return fail({
      kind: "config",
      message: "Falta el token. Cópialo de Open Pocket → Ajustes → API local.",
    });
  }

  let tab: chrome.tabs.Tab;
  try {
    tab = tabOverride ?? (await getActiveTab());
  } catch (error) {
    return fail(asFailure(error));
  }
  if (typeof tab.id !== "number") {
    return fail(invalid("No hay una pestaña activa que guardar."));
  }

  const wantsHighlight = message.type === "open-pocket/save-highlight";
  const capture = await capturePage(tab.id, settings.sendHtml);
  const url = capture?.url || tab.url || "";
  if (!isSavableUrl(url)) {
    return fail(invalid("Sólo se pueden guardar páginas http o https."));
  }

  const selection = (capture?.selection || selectionFallback || "")
    .trim()
    .slice(0, MAX_SELECTION_CHARS);
  if (wantsHighlight && !selection) {
    return fail(invalid("Selecciona texto en la página antes de resaltar."));
  }

  const payload: SaveBookmarkPayload = {
    url,
    tags: mergeTags(settings.defaultTags, message.tags ?? []),
    notes: (message.notes ?? "").trim().slice(0, MAX_NOTE_CHARS),
  };
  // Omit the collection unless the caller chose one: the server then keeps an
  // existing bookmark in its collection instead of moving it to Unsorted.
  if (message.collectionId !== undefined) {
    payload.collectionId = toCollectionId(message.collectionId);
  }
  const title = capture?.title || tab.title;
  if (title) {
    payload.title = title;
  }
  if (capture?.html) {
    payload.html = capture.html;
  }
  // Deliberately no `selection` here: it is only the highlight text. Sending it
  // as article content could replace the readable copy of an existing bookmark.

  let result: SaveResult;
  try {
    const existing = await findExistingBookmark(settings, url);
    result = existing
      ? await updateExistingBookmark(settings, existing, payload)
      : await saveBookmark(settings, payload);
    await rememberLastSave(result);
  } catch (error) {
    return fail(asFailure(error));
  }

  if (!wantsHighlight) {
    return { ok: true, result };
  }

  const existing = await bookmarkHighlights(settings, result.id);
  if (hasHighlight(existing, selection)) {
    return { ok: true, result, duplicate: true };
  }

  const color =
    message.type === "open-pocket/save-highlight" && isHighlightColor(message.color)
      ? message.color
      : settings.defaultHighlightColor;
  try {
    const highlight = await createHighlight(settings, result.id, {
      text: selection.slice(0, MAX_HIGHLIGHT_CHARS),
      color,
    });
    return { ok: true, result, highlight };
  } catch (error) {
    // The bookmark is saved; tell the user exactly which half failed.
    return { ok: true, result, highlightError: asFailure(error) };
  }
}

async function rememberLastSave(result: SaveResult): Promise<void> {
  await chrome.storage.local.set({
    openPocketLastSave: {
      id: result.id,
      title: result.title,
      url: result.url,
      savedAt: new Date().toISOString(),
    },
  });
}

/**
 * Locate an existing bookmark before writing. Saving through `POST` always
 * rewrites `content.md`, so an existing bookmark is updated with `PATCH`
 * instead; the search is best-effort and a failure falls back to the normal
 * save flow.
 */
async function findExistingBookmark(
  settings: Settings,
  url: string,
): Promise<BookmarkSummary | null> {
  try {
    return await findBookmarkByUrl(settings, url);
  } catch (error) {
    const failure = asFailure(error);
    if (
      failure.kind === "offline" ||
      failure.kind === "unauthorized" ||
      failure.kind === "forbidden" ||
      failure.kind === "config"
    ) {
      throw failure;
    }
    return null;
  }
}

async function updateExistingBookmark(
  settings: Settings,
  existing: BookmarkSummary,
  payload: SaveBookmarkPayload,
): Promise<SaveResult> {
  const patch: BookmarkPatch = {
    tags: mergeTags(existing.tags ?? [], payload.tags),
  };
  if (payload.title) {
    patch.title = payload.title;
  }
  if (payload.notes) {
    patch.notes = payload.notes;
  }
  if (payload.collectionId !== undefined) {
    patch.collectionId = payload.collectionId;
  }
  if (existing.trashed) {
    patch.trashed = false;
  }

  const article = await updateBookmark(settings, existing.id, patch);
  return {
    id: article.id,
    title: article.title,
    url: article.url,
    status: article.status,
    tags: article.tags,
    type: article.type,
    collectionId: article.collectionId ?? null,
    description: article.description ?? "",
    favorite: article.favorite ?? false,
    highlights: article.highlights?.length ?? 0,
    wordCount: article.wordCount ?? 0,
    readingMinutes: article.readingMinutes ?? 0,
    savedAt: article.savedAt ?? new Date().toISOString(),
    alreadyExisted: true,
    extractionFailed: false,
    message: "Ese marcador ya estaba guardado; se ha actualizado",
  };
}

// ---------------------------------------------------------------------------
// Read-only requests
// ---------------------------------------------------------------------------

async function handleHealth(): Promise<HealthResponse> {
  const settings = await loadSettings();
  try {
    return { ok: true, result: await health(settings) };
  } catch (error) {
    return fail(asFailure(error));
  }
}

async function handleInspect(): Promise<InspectResult> {
  try {
    const tab = await getActiveTab();
    const capture =
      typeof tab.id === "number" ? await capturePage(tab.id, false) : undefined;
    return {
      title: capture?.title || tab.title || "",
      url: capture?.url || tab.url || "",
      selection: capture?.selection ?? "",
      restricted: capture === undefined,
    };
  } catch {
    return { title: "", url: "", selection: "", restricted: true };
  }
}

async function handleCollections(): Promise<CollectionsResponse> {
  const settings = await loadSettings();
  try {
    return { ok: true, result: await listCollections(settings) };
  } catch (error) {
    return fail(asFailure(error));
  }
}

async function handleTags(): Promise<TagsResponse> {
  const settings = await loadSettings();
  try {
    return { ok: true, result: await listTags(settings) };
  } catch (error) {
    return fail(asFailure(error));
  }
}

/** Best-effort lookup so the popup can show the collection of an existing bookmark. */
async function handleLookup(url: string): Promise<LookupResponse> {
  const settings = await loadSettings();
  if (!settings.token || !isSavableUrl(url)) {
    return { ok: true, result: null };
  }
  try {
    const existing = await findBookmarkByUrl(settings, url);
    return {
      ok: true,
      result: existing
        ? { id: existing.id, collectionId: existing.collectionId ?? null }
        : null,
    };
  } catch {
    return { ok: true, result: null };
  }
}

// ---------------------------------------------------------------------------
// Context menu and keyboard shortcuts
// ---------------------------------------------------------------------------

let menuSetup: Promise<void> = Promise.resolve();

function createMenuItems(
  create: (properties: chrome.contextMenus.CreateProperties) => void,
): void {
  create({
    id: MENU_ROOT,
    title: "Open Pocket",
    contexts: ["page", "selection"],
  });
  create({
    id: MENU_SAVE,
    parentId: MENU_ROOT,
    title: "Guardar esta página",
    contexts: ["page"],
  });
  create({
    id: MENU_HIGHLIGHT,
    parentId: MENU_ROOT,
    title: "Guardar y resaltar selección",
    contexts: ["selection"],
  });
  create({
    id: MENU_OPTIONS,
    parentId: MENU_ROOT,
    title: "Abrir ajustes",
    contexts: ["page", "selection"],
  });
}

function setupContextMenus(): void {
  if (!menus) {
    return;
  }
  if (menusUsePromises) {
    menuSetup = menuSetup.then(async () => {
      try {
        await menus.removeAll();
      } catch {
        // A missing menu must not abort the extension startup.
      }
      createMenuItems((properties) => {
        void menus.create(properties);
      });
    });
    return;
  }
  menuSetup = menuSetup.then(
    () =>
      new Promise<void>((resolve) => {
        menus.removeAll(() => {
          void chrome.runtime.lastError;
          createMenuItems((properties) => {
            menus.create(properties, () => void chrome.runtime.lastError);
          });
          resolve();
        });
      }),
  );
}

menus?.onClicked.addListener((info, tab) => {
  void handleMenuClick(info, tab);
});

chrome.commands.onCommand.addListener((command, tab) => {
  void handleCommand(command, tab);
});

async function handleMenuClick(
  info: chrome.contextMenus.OnClickData,
  tab?: chrome.tabs.Tab,
): Promise<void> {
  if (info.menuItemId === MENU_OPTIONS) {
    chrome.runtime.openOptionsPage();
    return;
  }
  const highlight = info.menuItemId === MENU_HIGHLIGHT;
  if (info.menuItemId !== MENU_SAVE && !highlight) {
    return;
  }
  // Menu saves omit the collection: a new bookmark lands in Unsorted and an
  // existing one keeps the collection it already had.
  const response = highlight
    ? await saveFromMessage(
        {
          type: "open-pocket/save-highlight",
        },
        tab,
        info.selectionText,
      )
    : await saveFromMessage({ type: "open-pocket/save" }, tab);
  await report(tab?.id, response, highlight ? "highlight" : "save");
}

async function handleCommand(command: string, tab?: chrome.tabs.Tab): Promise<void> {
  if (command === "save-page") {
    const response = await saveFromMessage({ type: "open-pocket/save" }, tab);
    await report(tab?.id, response, "save");
    return;
  }
  if (command === "highlight-selection") {
    const response = await saveFromMessage(
      { type: "open-pocket/save-highlight" },
      tab,
    );
    await report(tab?.id, response, "highlight");
  }
}

async function report(
  tabId: number | undefined,
  response: SaveResponse,
  action: "save" | "highlight",
): Promise<void> {
  if (!response.ok) {
    flashBadge("!", "#a33b32");
    await showToast(tabId, response.error.message, "error");
    return;
  }
  if (response.highlightError) {
    flashBadge("!", "#b07a1f");
    await showToast(
      tabId,
      `Marcador guardado, pero el resaltado falló: ${response.highlightError.message}`,
      "error",
    );
    return;
  }
  if (action === "highlight") {
    flashBadge("✓", "#4f774a");
    await showToast(
      tabId,
      response.duplicate
        ? "Ese texto ya estaba resaltado en Open Pocket"
        : "Guardado y resaltado en Open Pocket",
      "ok",
    );
    return;
  }
  flashBadge("✓", "#4f774a");
  await showToast(
    tabId,
    response.result.alreadyExisted
      ? "Actualizado en Open Pocket"
      : "Guardado en Open Pocket",
    "ok",
  );
}

let badgeTimer: ReturnType<typeof setTimeout> | undefined;

function flashBadge(text: string, color: string): void {
  chrome.action.setBadgeBackgroundColor({ color });
  chrome.action.setBadgeText({ text });
  if (badgeTimer) {
    clearTimeout(badgeTimer);
  }
  badgeTimer = setTimeout(() => {
    chrome.action.setBadgeText({ text: "" });
  }, 4000);
}

/**
 * Small confirmation in the page itself. The badge is the fallback when the
 * page forbids injection (browser pages, PDF viewer).
 */
async function showToast(
  tabId: number | undefined,
  message: string,
  kind: "ok" | "error" | "info",
): Promise<void> {
  if (typeof tabId !== "number") {
    return;
  }
  try {
    await chrome.scripting.executeScript({
      target: { tabId },
      func: (text: string, tone: string) => {
        const id = "open-pocket-toast-host";
        document.getElementById(id)?.remove();
        const host = document.createElement("div");
        host.id = id;
        host.style.position = "fixed";
        host.style.right = "18px";
        host.style.bottom = "18px";
        host.style.zIndex = "2147483647";
        host.style.pointerEvents = "none";
        const shadow = host.attachShadow({ mode: "open" });
        const style = document.createElement("style");
        style.textContent = [
          ".toast{font:13px/1.45 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;",
          "background:#241f1a;color:#fbf8f2;padding:9px 13px;border-radius:9px;",
          "box-shadow:0 6px 24px rgba(0,0,0,.28);max-width:340px;}",
          ".toast.error{background:#a33b32;color:#fff;}",
          ".toast.info{background:#4a443d;}",
        ].join("");
        const box = document.createElement("div");
        box.className = `toast ${tone}`;
        box.setAttribute("role", "status");
        box.textContent = text;
        shadow.append(style, box);
        document.documentElement.append(host);
        window.setTimeout(() => host.remove(), 4200);
      },
      args: [message, kind],
    });
  } catch {
    // Restricted page: the toolbar badge is still visible.
  }
}

// ---------------------------------------------------------------------------
// Tabs, capture and validation
// ---------------------------------------------------------------------------

async function getActiveTab(): Promise<chrome.tabs.Tab> {
  const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!tab || typeof tab.id !== "number") {
    throw invalid("No hay una pestaña activa.");
  }
  return tab;
}

/**
 * Inject the capture function. Some pages (browser settings, the extension
 * store) refuse injection; in that case the URL is still saved.
 */
async function capturePage(tabId: number, includeHtml: boolean): Promise<PageCapture | undefined> {
  const options: CaptureOptions = {
    includeHtml,
    maxHtmlChars: MAX_HTML_CHARS,
    maxSelectionChars: MAX_SELECTION_CHARS,
  };
  try {
    const results = await chrome.scripting.executeScript({
      target: { tabId },
      func: readPage,
      args: [options],
    });
    const first = results[0];
    return first?.result as PageCapture | undefined;
  } catch (error) {
    console.warn("Open Pocket: no se pudo leer la página, se guardará sólo la URL", error);
    return undefined;
  }
}

function isSavableUrl(url: string): boolean {
  return url.startsWith("http://") || url.startsWith("https://");
}

function invalid(message: string): ApiFailure {
  return { kind: "invalid", message };
}

function fail(error: ApiFailure): { ok: false; error: ApiFailure } {
  return { ok: false, error };
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

chrome.runtime.onInstalled.addListener(() => {
  setupContextMenus();
});

chrome.runtime.onStartup.addListener(() => {
  setupContextMenus();
});

// Also covers an unpacked extension reloaded from chrome://extensions, which is
// the normal workflow while developing. `removeAll` makes it idempotent.
setupContextMenus();
