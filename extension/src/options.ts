/**
 * Options page: connection, token and what gets sent.
 *
 * The token is stored only in this browser profile (`chrome.storage.local`) and
 * is sent only to the loopback API.
 */

import { health } from "./api.js";
import type { ApiFailure } from "./api.js";
import { asFailure } from "./api.js";
import { loadSettings, normalize, parseTags, saveSettings } from "./config.js";
import type { Settings } from "./config.js";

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
  const timeout = element<HTMLInputElement>("timeout");
  const saveButton = element<HTMLButtonElement>("save");
  const testButton = element<HTMLButtonElement>("test");
  const status = element("status");

  const settings = await loadSettings();
  baseUrl.value = settings.baseUrl;
  token.value = settings.token;
  sendHtml.checked = settings.sendHtml;
  defaultTags.value = settings.defaultTags.join(", ");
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
        setStatus(
          status,
          `Conectado con Open Pocket ${result.version}: ${result.articles} artículos en la biblioteca.`,
          "ok",
        );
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
