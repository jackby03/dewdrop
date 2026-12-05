/**
 * Page capture.
 *
 * `readPage` is injected with `chrome.scripting.executeScript`, so it must be
 * completely self-contained: it is serialized and evaluated in the page, and it
 * cannot reference anything else in this module. Every helper it needs is
 * therefore declared inside it.
 *
 * What is captured is deliberately small: the tab title, the current selection
 * and, only when the user enables it, the page HTML. The desktop app does the
 * actual article extraction.
 */

/** Data sent from the page to the extension. */
export interface PageCapture {
  url: string;
  title: string;
  selection: string;
  canonical?: string;
  description?: string;
  html?: string;
}

/** Options for {@link readPage}. */
export interface CaptureOptions {
  includeHtml: boolean;
  maxHtmlChars: number;
  maxSelectionChars: number;
}

/**
 * Read the interesting bits of a page.
 *
 * Kept free of imports and closures on purpose: it runs inside the page.
 */
export function readPage(options: CaptureOptions): PageCapture {
  function currentSelection(): string {
    const fromWindow = window.getSelection()?.toString() ?? "";
    if (fromWindow.trim()) {
      return fromWindow.trim().slice(0, options.maxSelectionChars);
    }
    const active = document.activeElement;
    if (active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement) {
      const start = active.selectionStart ?? 0;
      const end = active.selectionEnd ?? 0;
      if (end > start) {
        return active.value.slice(start, end).trim().slice(0, options.maxSelectionChars);
      }
    }
    return "";
  }

  const canonical = document.querySelector('link[rel="canonical"]');
  const description = document.querySelector('meta[name="description"]');
  const openGraphTitle = document.querySelector('meta[property="og:title"]');
  const title =
    document.title.trim() ||
    (openGraphTitle instanceof HTMLMetaElement ? openGraphTitle.content.trim() : "");
  const capture: PageCapture = {
    url: location.href,
    title,
    selection: currentSelection(),
  };

  if (canonical instanceof HTMLLinkElement && canonical.href) {
    capture.canonical = canonical.href;
  }
  if (description instanceof HTMLMetaElement && description.content) {
    capture.description = description.content.slice(0, 500);
  }
  if (options.includeHtml) {
    capture.html = document.documentElement.outerHTML.slice(0, options.maxHtmlChars);
  }
  return capture;
}
