/**
 * Popup: the two-second interaction.
 *
 * It never fetches on its own; it asks the service worker to save and renders
 * whatever comes back (success, offline, bad token...).
 */

import type { ApiFailure, SaveResult } from "./api.js";
import { loadSettings, parseTags } from "./config.js";

type SaveResponse = { ok: true; result: SaveResult } | { ok: false; error: ApiFailure };

interface HealthResponse {
  ok: boolean;
  message: string;
  articles?: number;
  version?: string;
}

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) {
    throw new Error(`falta el elemento #${id}`);
  }
  return found as T;
}

async function send<T>(message: unknown): Promise<T | undefined> {
  try {
    return (await chrome.runtime.sendMessage(message)) as T;
  } catch {
    return undefined;
  }
}

async function main(): Promise<void> {
  const titleElement = element("page-title");
  const urlElement = element("page-url");
  const dot = element("status");
  const saveButton = element<HTMLButtonElement>("save");
  const tagsInput = element<HTMLInputElement>("tags");
  const message = element("message");
  const optionsLink = element<HTMLAnchorElement>("options");
  const library = element("library");

  optionsLink.addEventListener("click", (event) => {
    event.preventDefault();
    void chrome.runtime.openOptionsPage();
  });

  const settings = await loadSettings();
  const tab = await send<{ title: string; url: string }>({ type: "open-pocket/active-tab" });
  titleElement.textContent = tab?.title || "Pestaña actual";
  urlElement.textContent = tab?.url ? shorten(tab.url) : "";
  tagsInput.placeholder =
    settings.defaultTags.length > 0
      ? settings.defaultTags.join(", ")
      : "lectura, diseño";

  const status = await send<HealthResponse>({ type: "open-pocket/health" });
  if (status?.ok) {
    dot.className = "dot ok";
    dot.title = status.message;
    library.textContent = status.version ? `v${status.version}` : "";
  } else {
    dot.className = "dot error";
    dot.title = "Sin conexión con Open Pocket";
    setMessage(message, status?.message ?? "Open Pocket no está disponible.", "error");
  }

  if (!settings.token) {
    setMessage(
      message,
      "Falta el token. Cópialo de Open Pocket → Ajustes → API local.",
      "warning",
    );
  }

  saveButton.addEventListener("click", () => {
    void (async () => {
      saveButton.disabled = true;
      saveButton.textContent = "Guardando…";
      setMessage(message, "", "");

      const response = await send<SaveResponse>({
        type: "open-pocket/save",
        tags: parseTags(tagsInput.value),
      });

      if (!response) {
        saveButton.disabled = false;
        saveButton.textContent = "Guardar en mi biblioteca";
        setMessage(message, "La extensión no pudo completar la petición.", "error");
        return;
      }

      if (response.ok) {
        const { result } = response;
        if (result.extractionFailed) {
          setMessage(message, `Guardado el enlace. ${result.message}`, "warning");
        } else if (result.alreadyExisted) {
          setMessage(message, "Ya estaba en tu biblioteca; se ha actualizado.", "ok");
        } else {
          setMessage(
            message,
            `Guardado con ${result.readingMinutes} min de lectura.`,
            "ok",
          );
        }
        saveButton.textContent = "Guardado";
        window.setTimeout(() => window.close(), 1400);
        return;
      }

      saveButton.disabled = false;
      saveButton.textContent = "Guardar en mi biblioteca";
      const failure = response.error;
      setMessage(message, failure.message, "error");
      if (failure.kind === "unauthorized" || failure.kind === "config") {
        dot.className = "dot error";
      }
    })();
  });

  tagsInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      saveButton.click();
    }
  });
}

function setMessage(target: HTMLElement, text: string, kind: "ok" | "error" | "warning" | ""): void {
  target.textContent = text;
  target.className = kind ? `message ${kind}` : "message";
}

function shorten(url: string): string {
  try {
    const parsed = new URL(url);
    const path = parsed.pathname === "/" ? "" : parsed.pathname;
    return `${parsed.host}${path}`.slice(0, 60);
  } catch {
    return url.slice(0, 60);
  }
}

void main();
