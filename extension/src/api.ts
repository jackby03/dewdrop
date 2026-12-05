/**
 * Client for the Open Pocket local API.
 *
 * The only network endpoint is `http://127.0.0.1:<port>`: the extension never
 * talks to a project server because there is none. Every request carries the
 * token configured by the user.
 *
 * The extension speaks the v2 surface (`/v1/bookmarks`, `/v1/collections` and
 * highlights) and falls back to `POST /v1/articles` when the app is still a v1
 * build. `/v1/articles` remains supported by the server during 1.x.
 */

import type { HighlightColorName, Settings } from "./config.js";

/** Why a request failed, in terms the popup can explain. */
export interface ApiFailure {
  kind:
    | "offline"
    | "unauthorized"
    | "forbidden"
    | "invalid"
    | "server"
    | "config"
    | "notFound"
    | "unsupported";
  message: string;
  /** HTTP status, when the server answered. */
  status?: number;
  /** Stable error code from the API (`not_found`, `collection_not_found`...). */
  code?: string;
}

/** One collection returned by `GET /v1/collections`. */
export interface CollectionInfo {
  id: string;
  title: string;
  parentId: string | null;
  sort: number;
  icon: string | null;
  color: string | null;
  view: string;
  path: string;
  directCount: number;
  totalCount: number;
  createdAt: string;
  updatedAt: string;
}

/** Unsorted or Trash, represented by the API outside the collections file. */
export interface SystemCollection {
  id: string;
  title: string;
  path: string;
  count: number;
}

/** Response of `GET /v1/collections`. */
export interface CollectionsResult {
  schemaVersion: number;
  collections: CollectionInfo[];
  unsorted: SystemCollection;
  trash: SystemCollection;
  count: number;
}

/** One row of `GET /v1/tags`. */
export interface TagCount {
  tag: string;
  count: number;
}

/** Payload accepted by `POST /v1/bookmarks` (and, as a fallback, v1). */
export interface SaveBookmarkPayload {
  url: string;
  title?: string;
  html?: string;
  selection?: string;
  tags: string[];
  notes?: string;
  /** `null` means Unsorted; `undefined` lets the server decide. */
  collectionId?: string | null;
  description?: string;
}

/** Article metadata returned by `POST /v1/bookmarks` or `POST /v1/articles`. */
export interface SaveResult {
  id: string;
  title: string;
  url: string;
  status: string;
  tags: string[];
  type?: string;
  collectionId?: string | null;
  description?: string;
  favorite?: boolean;
  highlights?: number;
  wordCount: number;
  readingMinutes: number;
  savedAt: string;
  alreadyExisted: boolean;
  extractionFailed: boolean;
  message: string;
}

/** Response of `GET /v1/health`. */
export interface HealthResult {
  status: string;
  name: string;
  version: string;
  library: string;
  articles: number;
  unread: number;
  baseUrl: string;
  tokenRequired: boolean;
}

/** One row of `GET /v1/bookmarks`, used to detect an existing bookmark. */
export interface BookmarkSummary {
  id: string;
  title: string;
  url: string;
  tags: string[];
  collectionId: string | null;
  description: string;
  type?: string;
  trashed?: boolean;
  favorite?: boolean;
  savedAt?: string;
  wordCount?: number;
  readingMinutes?: number;
}

/** Bookmark returned by `PATCH /v1/bookmarks/{id}`. */
export interface BookmarkDetail extends BookmarkSummary {
  notes: string;
  status: string;
  highlights?: Highlight[];
}

/** Fields accepted by `PATCH /v1/bookmarks/{id}`. */
export interface BookmarkPatch {
  title?: string;
  tags?: string[];
  notes?: string;
  collectionId?: string | null;
  trashed?: boolean;
}

/** Text offsets accepted by the highlight endpoint. */
export interface HighlightPosition {
  start: number;
  end: number;
}

/** One highlight attached to a bookmark. */
export interface Highlight {
  id: string;
  text: string;
  note: string;
  color: HighlightColorName;
  createdAt: string;
  updatedAt?: string | null;
  position?: HighlightPosition | null;
}

/** Payload accepted by `POST /v1/bookmarks/{id}/highlights`. */
export interface HighlightPayload {
  text: string;
  note?: string;
  color?: HighlightColorName;
  position?: HighlightPosition;
}

interface ErrorBody {
  error?: { code?: string; message?: string };
}

interface LegacySaveResult extends SaveResult {
  highlights?: number;
}

/** Check that the desktop app is running and the token works. */
export async function health(settings: Settings, timeoutMs = 4000): Promise<HealthResult> {
  return request<HealthResult>(settings, "/v1/health", { method: "GET" }, timeoutMs);
}

/** Collections, including Unsorted and Trash counts. Requires a v2 app. */
export async function listCollections(
  settings: Settings,
  timeoutMs = 5000,
): Promise<CollectionsResult> {
  return request<CollectionsResult>(settings, "/v1/collections", { method: "GET" }, timeoutMs);
}

/** Tags in use, ordered by the server. */
export async function listTags(settings: Settings, timeoutMs = 5000): Promise<TagCount[]> {
  return request<TagCount[]>(settings, "/v1/tags", { method: "GET" }, timeoutMs);
}

/**
 * Find a bookmark by its normalized URL, using the search index. Returns `null`
 * on a v1 app or when the search expression cannot be parsed: the caller then
 * falls back to the normal `POST /v1/bookmarks` flow.
 */
export async function findBookmarkByUrl(
  settings: Settings,
  url: string,
  timeoutMs = 5000,
): Promise<BookmarkSummary | null> {
  const phrase = `"${url.replaceAll('"', " ")}"`;
  const key = bookmarkUrlKey(url);
  const search = async (trash: boolean): Promise<BookmarkSummary | null> => {
    const suffix = trash ? "&trash=true" : "";
    const response = await request<{ items: BookmarkSummary[] }>(
      settings,
      `/v1/bookmarks?q=${encodeURIComponent(phrase)}&limit=50&includeArchived=true${suffix}`,
      { method: "GET" },
      timeoutMs,
    );
    return response.items.find((item) => bookmarkUrlKey(item.url) === key) ?? null;
  };
  try {
    const active = await search(false);
    if (active) {
      return active;
    }
    // A trashed bookmark is not returned by the normal list; look there before
    // saving, so re-saving restores it instead of rewriting its content.
    return await search(true);
  } catch (error) {
    const failure = asFailure(error);
    if (
      failure.kind === "unsupported" ||
      failure.kind === "notFound" ||
      failure.kind === "invalid"
    ) {
      return null;
    }
    throw failure;
  }
}

/** Update metadata of an existing bookmark without touching `content.md`. */
export async function updateBookmark(
  settings: Settings,
  bookmarkId: string,
  patch: BookmarkPatch,
): Promise<BookmarkDetail> {
  return request<BookmarkDetail>(
    settings,
    `/v1/bookmarks/${encodeURIComponent(bookmarkId)}`,
    { method: "PATCH", body: patch },
    settings.timeoutSeconds * 1000,
  );
}

/**
 * URL key compatible with the desktop app: lower-case host without `www.`,
 * no fragment, no trailing slash and the query preserved.
 */
export function bookmarkUrlKey(input: string): string {
  try {
    const parsed = new URL(input);
    const host = parsed.hostname.toLowerCase().replace(/^www\./, "");
    const path = parsed.pathname.replace(/\/+$/, "");
    return `${parsed.protocol}//${host}${path}${parsed.search}`;
  } catch {
    return input.trim();
  }
}

/**
 * Save one page in the local library.
 *
 * Uses the v2 endpoint so `collectionId` and `notes` are stored in one request.
 * When the app predates v2 (`404 not_found`), it retries against the v1 alias
 * with the fields v1 understands; the collection is lost, which is the only
 * possible degradation because v1 has no collections.
 */
export async function saveBookmark(
  settings: Settings,
  payload: SaveBookmarkPayload,
): Promise<SaveResult> {
  try {
    return await request<SaveResult>(
      settings,
      "/v1/bookmarks",
      { method: "POST", body: payload },
      settings.timeoutSeconds * 1000,
    );
  } catch (error) {
    const failure = asFailure(error);
    if (!isMissingRoute(failure)) {
      throw failure;
    }
    const legacy = await request<LegacySaveResult>(
      settings,
      "/v1/articles",
      { method: "POST", body: toV1Payload(payload) },
      settings.timeoutSeconds * 1000,
    );
    return {
      ...legacy,
      type: "link",
      collectionId: null,
      description: "",
      favorite: false,
      highlights: legacy.highlights ?? 0,
    };
  }
}

/** Create a highlight on a bookmark. v2 only. */
export async function createHighlight(
  settings: Settings,
  bookmarkId: string,
  payload: HighlightPayload,
): Promise<Highlight> {
  return request<Highlight>(
    settings,
    `/v1/bookmarks/${encodeURIComponent(bookmarkId)}/highlights`,
    { method: "POST", body: payload },
    settings.timeoutSeconds * 1000,
  );
}

/**
 * Highlights already stored on a bookmark. Used to make the "highlight
 * selection" action idempotent when the same text is selected twice.
 *
 * A missing route returns an empty list: the caller will try to create the
 * highlight next and surface the real "unsupported" error there.
 */
export async function bookmarkHighlights(
  settings: Settings,
  bookmarkId: string,
): Promise<Highlight[]> {
  try {
    const detail = await request<{ highlights?: Highlight[] }>(
      settings,
      `/v1/bookmarks/${encodeURIComponent(bookmarkId)}`,
      { method: "GET" },
      Math.min(settings.timeoutSeconds * 1000, 5000),
    );
    return detail.highlights ?? [];
  } catch {
    return [];
  }
}

/** Whether the app is too old for a v2 route (as opposed to a missing item). */
export function isMissingRoute(failure: ApiFailure): boolean {
  return failure.status === 404 && failure.code === "not_found";
}

/** Whether a failure means "this app version does not support the feature". */
export function isUnsupported(failure: ApiFailure): boolean {
  return failure.kind === "unsupported";
}

async function request<T>(
  settings: Settings,
  path: string,
  init: { method: string; body?: unknown },
  timeoutMs: number,
): Promise<T> {
  if (!settings.token) {
    throw failure("config", "Falta el token. Cópialo de Open Pocket → Ajustes → API local.");
  }

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  const headers: Record<string, string> = {
    Accept: "application/json",
    Authorization: `Bearer ${settings.token}`,
  };
  let body: string | undefined;
  if (init.body !== undefined) {
    headers["Content-Type"] = "application/json";
    body = JSON.stringify(init.body);
  }

  let response: Response;
  try {
    response = await fetch(`${settings.baseUrl}${path}`, {
      method: init.method,
      body,
      signal: controller.signal,
      headers,
    });
  } catch {
    throw failure(
      "offline",
      "No se pudo conectar con Open Pocket. Comprueba que la aplicación está abierta.",
    );
  } finally {
    clearTimeout(timer);
  }

  if (!response.ok) {
    const responseBody = await safeJson<ErrorBody>(response);
    const code = responseBody?.error?.code;
    const detail = responseBody?.error?.message ?? `HTTP ${response.status}`;
    switch (response.status) {
      case 401:
        throw failure(
          "unauthorized",
          "El token no es válido. Vuelve a copiarlo desde la aplicación.",
          401,
          code,
        );
      case 403:
        throw failure(
          "forbidden",
          "La aplicación ha rechazado el origen de la extensión.",
          403,
          code,
        );
      case 404:
        if (code === "not_found") {
          throw failure(
            "unsupported",
            "Esta versión de Open Pocket no tiene la API de colecciones y resaltados.",
            404,
            code,
          );
        }
        throw failure("notFound", detail, 404, code);
      case 400:
      case 409:
      case 422:
        throw failure("invalid", detail, response.status, code);
      default:
        throw failure("server", detail, response.status, code);
    }
  }

  return (await response.json()) as T;
}

async function safeJson<T>(response: Response): Promise<T | undefined> {
  try {
    return (await response.json()) as T;
  } catch {
    return undefined;
  }
}

function failure(
  kind: ApiFailure["kind"],
  message: string,
  status?: number,
  code?: string,
): ApiFailure {
  const result: ApiFailure = { kind, message };
  if (status !== undefined) {
    result.status = status;
  }
  if (code !== undefined) {
    result.code = code;
  }
  return result;
}

/** Payload for the v1 alias; only the fields that version knows. */
function toV1Payload(payload: SaveBookmarkPayload): Record<string, unknown> {
  const legacy: Record<string, unknown> = {
    url: payload.url,
    tags: payload.tags,
  };
  if (payload.title !== undefined) {
    legacy.title = payload.title;
  }
  if (payload.html !== undefined) {
    legacy.html = payload.html;
  }
  if (payload.selection !== undefined) {
    legacy.selection = payload.selection;
  }
  if (payload.notes !== undefined) {
    legacy.notes = payload.notes;
  }
  return legacy;
}

/** Narrow an unknown thrown value to an `ApiFailure`. */
export function asFailure(error: unknown): ApiFailure {
  if (typeof error === "object" && error !== null && "kind" in error && "message" in error) {
    return error as ApiFailure;
  }
  return failure("server", String(error));
}
