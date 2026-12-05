/**
 * Page capture.
 *
 * `readPage` is injected with `chrome.scripting.executeScript`, so it must be
 * completely self-contained: it is serialized and evaluated in the page, and it
 * cannot reference anything else in this module.
 *
 * What is captured is deliberately small: the tab title, the canonical URL, the
 * current selection and, only when the user enables it, the page HTML. The
 * desktop app does the actual article extraction.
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
}

/**
 * Read the interesting bits of a page.
 *
 * Kept free of imports and closures on purpose: it runs inside the page.
 */
export function readPage(options: CaptureOptions): PageCapture {
  const canonical = document.querySelector('link[rel="canonical"]');
  const description = document.querySelector('meta[name="description"]');
  const selection = window.getSelection()?.toString() ?? "";
  const capture: PageCapture = {
    url: location.href,
    title: document.title,
    selection: selection.trim(),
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
