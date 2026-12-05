/**
 * Popup: the two-second interaction.
 *
 * It never fetches on its own; it asks the service worker and renders whatever
 * comes back (collections, tags, success, offline, bad token...).
 */

import type { CollectionsResult, HealthResult, TagCount } from "./api.js";
import type { ApiFailure } from "./api.js";
import {
  HIGHLIGHT_COLORS,
  HIGHLIGHT_COLOR_LABELS,
  loadSettings,
  parseTags,
} from "./config.js";
import type { HighlightColorName, Settings } from "./config.js";
import type {
  CollectionsResponse,
  HealthResponse,
  InspectResult,
  LookupResponse,
  PopupMessage,
  SaveResponse,
  TagsResponse,
} from "./messages.js";
import {
  appendTag,
  collectionGroups,
  currentTagQuery,
  selectionPreview,
  tagSuggestions,
} from "./model.js";
import type { CollectionChoice } from "./model.js";
import { loadRecentCollections, rememberCollection } from "./storage.js";

/** Colours shown in the picker; tokens match the API. */
const SWATCHES: Record<HighlightColorName, string> = {
  yellow: "#f2c94c",
  red: "#e5534b",
  orange: "#ea8a3c",
  green: "#57a773",
  teal: "#3fa6a0",
  blue: "#4c8fd8",
  indigo: "#5e6ad2",
  purple: "#9b6dd6",
  pink: "#e06c9f",
  brown: "#9a6b4f",
  gray: "#8a8a8a",
  cyan: "#3fb6c9",
};

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) {
    throw new Error(`falta el elemento #${id}`);
  }
  return found as T;
}

async function send<T>(message: PopupMessage): Promise<T | undefined> {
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
  const library = element("library");
  const connection = element("connection");
  const connectionText = element("connection-text");
  const retryButton = element<HTMLButtonElement>("retry");
  const saveButton = element<HTMLButtonElement>("save");
  const highlightButton = element<HTMLButtonElement>("save-highlight");
  const tagsInput = element<HTMLInputElement>("tags");
  const tagsSuggestions = element("tag-suggestions");
  const notesInput = element<HTMLTextAreaElement>("notes");
  const message = element("message");
  const optionsLink = element<HTMLAnchorElement>("options");
  const picker = element("collection-picker");
  const pickerToggle = element<HTMLButtonElement>("collection-toggle");
  const pickerLabel = element("collection-label");
  const pickerCount = element("collection-count");
  const pickerDot = element("collection-dot");
  const pickerMenu = element("collection-menu");
  const pickerSearch = element<HTMLInputElement>("collection-search");
  const pickerList = element<HTMLUListElement>("collection-list");
  const selectionBox = element("selection-preview");
  const selectionText = element("selection-text");
  const selectionHint = element("selection-hint");
  const colors = element("highlight-colors");

  const settings: Settings = await loadSettings();
  let health: HealthResult | undefined;
  let collections: CollectionsResult | null = null;
  let recentIds: string[] = [];
  let allTags: TagCount[] = [];
  let selectedCollection: string | null = null;
  let collectionTouched = false;
  let selectedColor: HighlightColorName = settings.defaultHighlightColor;
  let selection = "";
  let restricted = false;
  let pickerOpen = false;
  let pickerSupported = false;
  let apiV2 = true;
  let saving = false;

  optionsLink.addEventListener("click", (event) => {
    event.preventDefault();
    void chrome.runtime.openOptionsPage();
  });

  const [inspect, recents] = await Promise.all([
    send<InspectResult>({ type: "open-pocket/inspect" }),
    loadRecentCollections(),
  ]);
  recentIds = recents;

  titleElement.textContent = inspect?.title || "Pestaña actual";
  urlElement.textContent = inspect?.url ? shorten(inspect.url) : "";
  selection = inspect?.selection.trim() ?? "";
  restricted = inspect?.restricted ?? false;
  tagsInput.placeholder =
    settings.defaultTags.length > 0 ? settings.defaultTags.join(", ") : "lectura, diseño";

  renderColors();
  applySelection();
  updateButtons();
  renderSuggestions();

  // -- connection ---------------------------------------------------------

  function setDot(kind: "ok" | "error" | ""): void {
    dot.className = kind ? `dot ${kind}` : "dot";
  }

  function showBanner(text: string): void {
    connection.hidden = false;
    connectionText.textContent = text;
  }

  function hideBanner(): void {
    connection.hidden = true;
    connectionText.textContent = "";
  }

  function handleHealth(response: HealthResponse | undefined): void {
    if (response?.ok) {
      health = response.result;
      setDot("ok");
      dot.title = `Conectado con Open Pocket ${health.version}`;
      library.textContent = `v${health.version}`;
      hideBanner();
      return;
    }
    health = undefined;
    setDot("error");
    library.textContent = "";
    dot.title = "Sin conexión con Open Pocket";
    showBanner(response?.error.message ?? "Open Pocket no está disponible.");
  }

  function handleCollections(response: CollectionsResponse | undefined): void {
    if (!response?.ok) {
      const failure = response?.error;
      if (failure?.kind === "unsupported") {
        apiV2 = false;
        pickerSupported = true;
        pickerLabel.textContent = "Sin clasificar · API v1";
        pickerCount.textContent = "";
        pickerToggle.disabled = true;
        pickerToggle.title = "Actualiza la aplicación para elegir colecciones.";
      } else {
        pickerSupported = false;
        pickerToggle.disabled = true;
        pickerLabel.textContent = "Sin clasificar";
        pickerCount.textContent = "";
      }
      selectedCollection = null;
      updateButtons();
      return;
    }

    apiV2 = true;
    collections = response.result;
    pickerSupported = true;
    pickerToggle.disabled = false;
    pickerToggle.title =
      "Si no eliges colección, un marcador nuevo va a Sin clasificar y uno existente conserva la suya.";

    if (
      selectedCollection !== null &&
      !collections.collections.some((row) => row.id === selectedCollection)
    ) {
      selectedCollection = null;
      collectionTouched = false;
    }
    renderPickerLabel();
    renderCollections();
    updateButtons();
  }

  function handleTags(response: TagsResponse | undefined): void {
    if (response?.ok) {
      allTags = response.result;
      renderSuggestions();
    }
  }

  /**
   * Show the collection an existing bookmark already has. It deliberately does
   * not mark the picker as touched: saving without changes omits `collectionId`
   * and keeps the bookmark where it is.
   */
  async function applyExistingLookup(url: string): Promise<void> {
    if (!isHttp(url)) {
      return;
    }
    const response = await send<LookupResponse>({ type: "open-pocket/lookup", url });
    if (!response?.ok || !response.result || collectionTouched) {
      return;
    }
    const id = response.result.collectionId;
    if (id !== null && collections && !collections.collections.some((row) => row.id === id)) {
      return;
    }
    selectedCollection = id;
    renderPickerLabel();
    renderCollections();
  }

  async function refresh(): Promise<void> {
    retryButton.disabled = true;
    retryButton.textContent = "Probando…";
    setDot("");
    dot.title = "Comprobando la conexión…";
    const [healthResponse, collectionsResponse, tagsResponse] = await Promise.all([
      send<HealthResponse>({ type: "open-pocket/health" }),
      send<CollectionsResponse>({ type: "open-pocket/collections" }),
      send<TagsResponse>({ type: "open-pocket/tags" }),
    ]);
    handleHealth(healthResponse);
    handleCollections(collectionsResponse);
    handleTags(tagsResponse);
    retryButton.disabled = false;
    retryButton.textContent = "Reintentar";
  }

  async function reloadCollections(): Promise<void> {
    const response = await send<CollectionsResponse>({ type: "open-pocket/collections" });
    handleCollections(response);
  }

  retryButton.addEventListener("click", () => {
    void refresh();
  });

  // -- collection picker --------------------------------------------------

  function renderPickerLabel(): void {
    if (!collections) {
      pickerLabel.textContent = "Sin clasificar";
      pickerCount.textContent = "";
      pickerDot.style.background = "var(--ink-faint)";
      return;
    }
    if (selectedCollection === null) {
      pickerLabel.textContent = collections.unsorted.title || "Sin clasificar";
      pickerCount.textContent = String(collections.unsorted.count);
      pickerDot.style.background = "var(--ink-faint)";
      return;
    }
    const found = collections.collections.find((row) => row.id === selectedCollection);
    if (!found) {
      selectedCollection = null;
      renderPickerLabel();
      return;
    }
    pickerLabel.textContent = found.path.replaceAll("/", " › ") || found.title;
    pickerCount.textContent = String(found.totalCount);
    pickerDot.style.background = found.color ?? "var(--accent)";
  }

  function renderCollections(): void {
    const groups = collectionGroups(collections, recentIds, pickerSearch.value);
    pickerList.replaceChildren();
    if (groups.length === 0) {
      const empty = document.createElement("li");
      empty.className = "picker-empty";
      empty.textContent = "Sin resultados";
      pickerList.append(empty);
      return;
    }
    for (const group of groups) {
      if (group.title) {
        const heading = document.createElement("li");
        heading.className = "picker-group";
        heading.textContent = group.title;
        pickerList.append(heading);
      }
      for (const choice of group.items) {
        pickerList.append(collectionItem(choice));
      }
    }
  }

  function collectionItem(choice: CollectionChoice): HTMLLIElement {
    const row = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.className = "collection-item";
    button.setAttribute("role", "option");
    button.setAttribute("aria-selected", String(choice.id === selectedCollection));
    button.style.paddingLeft = `${8 + choice.depth * 12}px`;

    const name = document.createElement("span");
    name.className = "name";
    name.textContent = choice.label;
    const count = document.createElement("span");
    count.className = "count";
    count.textContent = String(choice.count);
    button.append(name, count);

    button.addEventListener("click", () => {
      selectedCollection = choice.id;
      collectionTouched = true;
      closePicker();
      renderPickerLabel();
    });
    row.append(button);
    return row;
  }

  function openPicker(): void {
    if (!pickerSupported) {
      return;
    }
    pickerOpen = true;
    pickerMenu.hidden = false;
    pickerToggle.setAttribute("aria-expanded", "true");
    pickerSearch.value = "";
    renderCollections();
    pickerSearch.focus();
  }

  function closePicker(): void {
    pickerOpen = false;
    pickerMenu.hidden = true;
    pickerToggle.setAttribute("aria-expanded", "false");
  }

  pickerToggle.addEventListener("click", () => {
    if (pickerOpen) {
      closePicker();
    } else {
      openPicker();
    }
  });
  pickerSearch.addEventListener("input", renderCollections);
  pickerSearch.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      const first = pickerList.querySelector<HTMLButtonElement>(".collection-item");
      first?.click();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      pickerList.querySelector<HTMLButtonElement>(".collection-item")?.focus();
    }
  });
  pickerList.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") {
      return;
    }
    const items = [...pickerList.querySelectorAll<HTMLButtonElement>(".collection-item")];
    const index = items.indexOf(document.activeElement as HTMLButtonElement);
    if (index < 0) {
      return;
    }
    event.preventDefault();
    const next = items[index + (event.key === "ArrowDown" ? 1 : -1)];
    next?.focus();
  });
  document.addEventListener("pointerdown", (event) => {
    if (pickerOpen && !picker.contains(event.target as Node)) {
      closePicker();
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && pickerOpen) {
      closePicker();
      pickerToggle.focus();
    }
  });

  // -- tags and colours ---------------------------------------------------

  function renderSuggestions(): void {
    const chosen = parseTags(tagsInput.value);
    const rows = tagSuggestions(allTags, chosen, currentTagQuery(tagsInput.value));
    tagsSuggestions.replaceChildren();
    for (const row of rows) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "suggestion";
      button.textContent = `#${row.tag}`;
      button.title = `${row.count} marcador${row.count === 1 ? "" : "es"} con esta etiqueta`;
      button.addEventListener("click", () => {
        tagsInput.value = appendTag(tagsInput.value, row.tag);
        renderSuggestions();
        tagsInput.focus();
      });
      tagsSuggestions.append(button);
    }
  }

  function renderColors(): void {
    colors.replaceChildren();
    for (const color of HIGHLIGHT_COLORS) {
      const swatch = document.createElement("button");
      swatch.type = "button";
      swatch.className = "swatch";
      swatch.style.backgroundColor = SWATCHES[color];
      swatch.setAttribute("role", "radio");
      swatch.setAttribute("aria-checked", String(color === selectedColor));
      swatch.setAttribute("aria-label", HIGHLIGHT_COLOR_LABELS[color]);
      swatch.title = HIGHLIGHT_COLOR_LABELS[color];
      swatch.addEventListener("click", () => {
        selectedColor = color;
        renderColors();
      });
      colors.append(swatch);
    }
  }

  // -- state --------------------------------------------------------------

  function applySelection(): void {
    const hasSelection = selection.length > 0;
    selectionBox.hidden = !hasSelection;
    selectionHint.hidden = hasSelection;
    if (hasSelection) {
      selectionText.textContent = `«${selectionPreview(selection)}»`;
    }
  }

  function updateButtons(): void {
    saveButton.disabled = saving;
    highlightButton.disabled = saving || selection.length === 0 || restricted || !apiV2;
    if (restricted) {
      highlightButton.title = "Esta página no permite leer el texto seleccionado.";
    } else if (!apiV2) {
      highlightButton.title = "Actualiza Open Pocket para guardar resaltados.";
    } else if (!selection) {
      highlightButton.title = "Selecciona texto en la página antes de resaltar.";
    } else {
      highlightButton.title = `Resaltar en ${HIGHLIGHT_COLOR_LABELS[selectedColor].toLowerCase()}`;
    }
  }

  function setMessage(text: string, kind: "ok" | "error" | "warning" | ""): void {
    message.textContent = text;
    message.className = kind ? `message ${kind}` : "message";
  }

  function resetButtons(): void {
    saving = false;
    saveButton.textContent = "Guardar en mi biblioteca";
    highlightButton.textContent = "Guardar y resaltar selección";
    updateButtons();
  }

  function showFailure(failure: ApiFailure): void {
    setMessage(failure.message, failure.kind === "unsupported" ? "warning" : "error");
    if (
      failure.kind === "offline" ||
      failure.kind === "unauthorized" ||
      failure.kind === "config"
    ) {
      setDot("error");
      showBanner(failure.message);
    }
    if (failure.kind === "unsupported") {
      apiV2 = false;
    }
    if (failure.code === "collection_not_found") {
      selectedCollection = null;
      collectionTouched = false;
      setMessage("La colección ya no existe; elige otra.", "warning");
      void reloadCollections();
    }
    resetButtons();
  }

  async function submit(highlight: boolean): Promise<void> {
    if (saving) {
      return;
    }
    if (highlight && (selection.length === 0 || restricted || !apiV2)) {
      updateButtons();
      return;
    }

    saving = true;
    updateButtons();
    setMessage("", "");
    saveButton.textContent = "Guardando…";
    highlightButton.textContent = highlight ? "Guardando y resaltando…" : "Guardar y resaltar selección";

    const shared: { tags: string[]; notes: string; collectionId?: string | null } = {
      tags: parseTags(tagsInput.value),
      notes: notesInput.value.trim(),
    };
    // Only send a destination the user actually picked. Otherwise an existing
    // bookmark keeps its collection and a new one lands in Unsorted.
    if (apiV2 && collectionTouched) {
      shared.collectionId = selectedCollection;
    }
    const payload: PopupMessage = highlight
      ? { type: "open-pocket/save-highlight", ...shared, color: selectedColor }
      : { type: "open-pocket/save", ...shared };

    const response = await send<SaveResponse>(payload);
    if (!response) {
      resetButtons();
      setMessage("La extensión no pudo completar la petición.", "error");
      return;
    }
    if (!response.ok) {
      showFailure(response.error);
      return;
    }

    if (collectionTouched) {
      await rememberCollection(selectedCollection);
      recentIds = await loadRecentCollections();
    }

    if (highlight) {
      if (response.highlightError) {
        setMessage(
          `Guardado el marcador, pero el resaltado falló: ${response.highlightError.message}`,
          "warning",
        );
        if (response.highlightError.kind === "unsupported") {
          apiV2 = false;
        }
        resetButtons();
        return;
      }
      setMessage(
        response.duplicate
          ? "Guardado. Ese texto ya estaba resaltado."
          : "Guardado y resaltado en tu biblioteca.",
        "ok",
      );
    } else if (response.result.extractionFailed) {
      setMessage(`Guardado el enlace. ${response.result.message}`, "warning");
    } else if (response.result.alreadyExisted) {
      setMessage("Ya estaba en tu biblioteca; se ha actualizado.", "ok");
    } else {
      setMessage("Guardado en tu biblioteca.", "ok");
    }

    saveButton.textContent = "Guardado";
    highlightButton.textContent = "Guardado";
    window.setTimeout(() => window.close(), 1300);
  }

  saveButton.addEventListener("click", () => {
    void submit(false);
  });
  highlightButton.addEventListener("click", () => {
    void submit(true);
  });
  tagsInput.addEventListener("input", renderSuggestions);
  tagsInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      void submit(false);
    }
  });
  notesInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      void submit(false);
    }
  });

  if (restricted && !isHttp(inspect?.url ?? "")) {
    setMessage("Esta página del navegador no se puede guardar.", "warning");
  }

  void applyExistingLookup(inspect?.url ?? "");
  void refresh();
  tagsInput.focus();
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

function isHttp(url: string): boolean {
  return url.startsWith("http://") || url.startsWith("https://");
}

void main();
