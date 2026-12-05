/**
 * Options page: connection, token and what gets sent.
 *
 * The token is stored only in this browser profile (`chrome.storage.local`) and
 * is sent only to the loopback API.
 */

import { asFailure, health, isUnsupported, listCollections } from "./api.js";
import type { ApiFailure } from "./api.js";
import {
  HIGHLIGHT_COLORS,
  HIGHLIGHT_COLOR_LABELS,
  loadSettings,
  normalize,
  parseTags,
  saveSettings,
} from "./config.js";
import type { HighlightColorName, Settings } from "./config.js";

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) {
    throw new Error(`falta el elemento #${id}`);
  }
  return found as T;
}

async function main(): Promise<void> {
  const baseUrl = element<HTMLInputElement>("base-url");
  const token = element<HTMLInputElement>("token");
  const reveal = element<HTMLInputElement>("reveal");
  const sendHtml = element<HTMLInputElement>("send-html");
  const defaultTags = element<HTMLInputElement>("default-tags");
  const defaultColor = element<HTMLSelectElement>("default-highlight-color");
  const timeout = element<HTMLInputElement>("timeout");
  const saveButton = element<HTMLButtonElement>("save");
  const testButton = element<HTMLButtonElement>("test");
  const status = element("status");

  for (const color of HIGHLIGHT_COLORS) {
    const option = document.createElement("option");
    option.value = color;
    option.textContent = HIGHLIGHT_COLOR_LABELS[color];
    defaultColor.append(option);
  }

  const settings = await loadSettings();
  baseUrl.value = settings.baseUrl;
  token.value = settings.token;
  sendHtml.checked = settings.sendHtml;
  defaultTags.value = settings.defaultTags.join(", ");
  defaultColor.value = settings.defaultHighlightColor;
  timeout.value = String(settings.timeoutSeconds);

  reveal.addEventListener("change", () => {
    token.type = reveal.checked ? "text" : "password";
  });

  const readForm = (): Settings =>
    normalize({
      baseUrl: baseUrl.value,
      token: token.value,
      sendHtml: sendHtml.checked,
      defaultTags: parseTags(defaultTags.value),
      defaultHighlightColor: defaultColor.value as HighlightColorName,
      timeoutSeconds: Number.parseInt(timeout.value, 10) || settings.timeoutSeconds,
    });

  saveButton.addEventListener("click", () => {
    void (async () => {
      const value = readForm();
      if (!isLoopback(value.baseUrl)) {
        setStatus(status, "La dirección debe ser 127.0.0.1 o localhost.", "error");
        return;
      }
      await saveSettings(value);
      setStatus(status, "Ajustes guardados.", "ok");
    })();
  });

  testButton.addEventListener("click", () => {
    void (async () => {
      const value = readForm();
      if (!isLoopback(value.baseUrl)) {
        setStatus(status, "La dirección debe ser 127.0.0.1 o localhost.", "error");
        return;
      }
      setStatus(status, "Probando…", "");
      try {
        const result = await health(value);
        let detail = `Conectado con Open Pocket ${result.version}: ${result.articles} artículos.`;
        try {
          const collections = await listCollections(value);
          detail += ` ${collections.count} colecciones.`;
        } catch (error) {
          if (isUnsupported(asFailure(error))) {
            detail += " API v1: sin colecciones ni resaltados.";
          }
        }
        setStatus(status, detail, "ok");
      } catch (error) {
        const failure: ApiFailure = asFailure(error);
        setStatus(status, failure.message, "error");
      }
    })();
  });
}

function setStatus(target: HTMLElement, text: string, kind: "ok" | "error" | ""): void {
  target.textContent = text;
  target.className = kind ? `status ${kind}` : "status";
}

function isLoopback(value: string): boolean {
  try {
    const parsed = new URL(value);
    return (
      parsed.protocol === "http:" &&
      (parsed.hostname === "127.0.0.1" || parsed.hostname === "localhost" || parsed.hostname === "[::1]")
    );
  } catch {
    return false;
  }
}

void main();
