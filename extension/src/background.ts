/**
 * Service worker: the only place that talks to the local API.
 *
 * The popup sends a small message and gets a plain result back, so all the
 * network, capture and error handling lives here (and can be inspected from the
 * extension's service worker console).
 */

import { asFailure, health, saveArticle } from "./api.js";
import type { ApiFailure, SaveResult } from "./api.js";
import type { PageCapture, CaptureOptions } from "./capture.js";
import { readPage } from "./capture.js";
import { loadSettings } from "./config.js";

/** Result of a save request. */
type SaveResponse = { ok: true; result: SaveResult } | { ok: false; error: ApiFailure };

/** Result of a health request. */
interface HealthResponse {
  ok: boolean;
  message: string;
  articles?: number;
  version?: string;
}

interface SaveMessage {
  type: "open-pocket/save";
  tags?: string[];
}

interface HealthMessage {
  type: "open-pocket/health";
}

interface ActiveTabMessage {
  type: "open-pocket/active-tab";
}

type Message = SaveMessage | HealthMessage | ActiveTabMessage;

chrome.runtime.onMessage.addListener((message: unknown, _sender, sendResponse) => {
  const request = message as Partial<Message> | undefined;
  switch (request?.type) {
    case "open-pocket/save":
      void handleSave((request as SaveMessage).tags ?? []).then(sendResponse);
      return true;
    case "open-pocket/health":
      void handleHealth().then(sendResponse);
      return true;
    case "open-pocket/active-tab":
      void handleActiveTab().then(sendResponse);
      return true;
    default:
      return false;
  }
});

async function handleSave(extraTags: string[]): Promise<SaveResponse> {
  const settings = await loadSettings();
  let tab: chrome.tabs.Tab;
  try {
    tab = await getActiveTab();
  } catch (error) {
    return { ok: false, error: asFailure(error) };
  }

  if (typeof tab.id !== "number") {
    return {
      ok: false,
      error: { kind: "invalid", message: "No hay una pestaña activa que guardar." },
    };
  }

  const capture = await capturePage(tab.id, settings.sendHtml);
  const url = capture?.url ?? tab.url ?? "";
  if (!url.startsWith("http://") && !url.startsWith("https://")) {
    return {
      ok: false,
      error: {
        kind: "invalid",
        message: "Sólo se pueden guardar páginas http o https.",
      },
    };
  }

  const tags = [...settings.defaultTags, ...extraTags];
  const payload: Parameters<typeof saveArticle>[1] = { url, tags };
  const title = capture?.title || tab.title;
  if (title) {
    payload.title = title;
  }
  if (capture?.html) {
    payload.html = capture.html;
  }
  if (capture?.selection) {
    payload.selection = capture.selection;
  }

  try {
    const result = await saveArticle(settings, payload);
    await chrome.storage.local.set({
      openPocketLastSave: { id: result.id, title: result.title, savedAt: new Date().toISOString() },
    });
    return { ok: true, result };
  } catch (error) {
    return { ok: false, error: asFailure(error) };
  }
}

async function handleHealth(): Promise<HealthResponse> {
  const settings = await loadSettings();
  try {
    const result = await health(settings);
    return {
      ok: true,
      message: `Conectado · ${result.articles} artículo${result.articles === 1 ? "" : "s"}`,
      articles: result.articles,
      version: result.version,
    };
  } catch (error) {
    const failure = asFailure(error);
    return { ok: false, message: failure.message };
  }
}

async function handleActiveTab(): Promise<{ title: string; url: string }> {
  try {
    const tab = await getActiveTab();
    return { title: tab.title ?? "", url: tab.url ?? "" };
  } catch {
    return { title: "", url: "" };
  }
}

async function getActiveTab(): Promise<chrome.tabs.Tab> {
  const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!tab || typeof tab.id !== "number") {
    throw { kind: "invalid", message: "No hay una pestaña activa." } satisfies ApiFailure;
  }
  return tab;
}

/**
 * Inject the capture function. Some pages (browser settings, the extension
 * store) refuse injection; in that case the URL is still saved.
 */
async function capturePage(tabId: number, includeHtml: boolean): Promise<PageCapture | undefined> {
  const options: CaptureOptions = { includeHtml, maxHtmlChars: 900_000 };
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
