/**
 * Canonical TypeScript types for the Open Pocket data formats.
 *
 * These interfaces mirror `docs/data-format.md` and the JSON Schemas in
 * `shared/schemas/`. They are for third-party tools (scripts, mirroring tools,
 * other clients); the desktop app itself is written in Rust and the browser
 * extension only models what it needs in `extension/src/`.
 */

/** Reading state of an article. */
export type ArticleStatus = "unread" | "read" | "archived";

/** `articles/<id>/article.json`. */
export interface Article {
  schemaVersion: 1;
  id: string;
  url: string;
  title?: string;
  author?: string | null;
  siteName?: string | null;
  publishedAt?: string | null;
  savedAt: string;
  updatedAt: string;
  status?: ArticleStatus;
  favorite?: boolean;
  tags?: string[];
  notes?: string;
  excerpt?: string | null;
  wordCount?: number | null;
  readingMinutes?: number | null;
  lang?: string | null;
  contentFile?: string;
  originalHtmlFile?: string | null;
  contentHash?: string | null;
  syncExcluded?: boolean;
  /** Fields written by newer versions are preserved verbatim. */
  [extra: string]: unknown;
}

/** `library.json`. */
export interface LibraryMeta {
  schemaVersion: number;
  createdAt: string;
  name?: string | null;
  generator?: string | null;
}

/** One article inside a JSON bundle. */
export interface BundleArticle {
  article: Article;
  content: string;
  originalHtml?: string | null;
}

/** Single-file backup produced by `pocket export backup.json`. */
export interface Bundle {
  schemaVersion: number;
  exportedAt: string;
  generator: string;
  libraryName?: string | null;
  articles: BundleArticle[];
}

/** Extension settings, stored with `chrome.storage.local`. */
export interface ExtensionSettings {
  baseUrl: string;
  token: string;
  sendHtml: boolean;
  defaultTags: string[];
  timeoutSeconds: number;
}

/** Response of `GET /v1/health`. */
export interface HealthResponse {
  status: "ok";
  name: "open-pocket";
  version: string;
  library: string;
  articles: number;
  unread: number;
  baseUrl: string;
  tokenRequired: true;
}

/** Response of `POST /v1/articles`. */
export interface SaveResponse {
  id: string;
  title: string;
  url: string;
  status: ArticleStatus;
  tags: string[];
  wordCount: number;
  readingMinutes: number;
  savedAt: string;
  alreadyExisted: boolean;
  extractionFailed: boolean;
  message: string;
}

/** Error envelope returned by the local API. */
export interface ApiErrorResponse {
  error: {
    code: string;
    message: string;
  };
}
