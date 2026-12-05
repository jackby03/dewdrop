/**
 * Client for the Open Pocket local API.
 *
 * The only network endpoint is `http://127.0.0.1:<port>`: the extension never
 * talks to a project server because there is none. Every request carries the
 * token configured by the user.
 */

import type { Settings } from "./config.js";

/** Why a request failed, in terms the popup can explain. */
export type ApiFailure =
  | { kind: "offline"; message: string }
  | { kind: "unauthorized"; message: string }
  | { kind: "forbidden"; message: string }
  | { kind: "invalid"; message: string }
  | { kind: "server"; message: string }
  | { kind: "config"; message: string };

/** Payload accepted by `POST /v1/articles`. */
export interface SavePayload {
  url: string;
  title?: string;
  html?: string;
  selection?: string;
  tags: string[];
}

/** Article metadata returned by the API. */
export interface SaveResult {
  id: string;
  title: string;
  url: string;
  status: string;
  tags: string[];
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

interface ErrorBody {
  error?: { code?: string; message?: string };
}

/** Check that the desktop app is running and the token works. */
export async function health(settings: Settings, timeoutMs = 4000): Promise<HealthResult> {
  return request<HealthResult>(settings, "/v1/health", { method: "GET" }, timeoutMs);
}

/** Save one page in the local library. */
export async function saveArticle(settings: Settings, payload: SavePayload): Promise<SaveResult> {
  return request<SaveResult>(
    settings,
    "/v1/articles",
    { method: "POST", body: JSON.stringify(payload) },
    settings.timeoutSeconds * 1000,
  );
}

async function request<T>(
  settings: Settings,
  path: string,
  init: { method: string; body?: string },
  timeoutMs: number,
): Promise<T> {
  if (!settings.token) {
    throw failure("config", "Falta el token. Cópialo de Open Pocket → Ajustes → API local.");
  }

  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  let response: Response;
  try {
    response = await fetch(`${settings.baseUrl}${path}`, {
      method: init.method,
      body: init.body,
      signal: controller.signal,
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${settings.token}`,
      },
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
    const body = await safeJson<ErrorBody>(response);
    const detail = body?.error?.message ?? `HTTP ${response.status}`;
    switch (response.status) {
      case 401:
        throw failure("unauthorized", "El token no es válido. Vuelve a copiarlo desde la aplicación.");
      case 403:
        throw failure("forbidden", "La aplicación ha rechazado el origen de la extensión.");
      case 400:
      case 422:
        throw failure("invalid", detail);
      default:
        throw failure("server", detail);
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

function failure(kind: ApiFailure["kind"], message: string): ApiFailure {
  return { kind, message };
}

/** Narrow an unknown thrown value to an `ApiFailure`. */
export function asFailure(error: unknown): ApiFailure {
  if (typeof error === "object" && error !== null && "kind" in error && "message" in error) {
    return error as ApiFailure;
  }
  return failure("server", String(error));
}
