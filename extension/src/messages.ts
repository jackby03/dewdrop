/**
 * Messages exchanged between the popup and the service worker.
 *
 * The popup never fetches directly: it sends one of these messages and renders
 * the wrapped result. Types live in their own module so importing them does not
 * execute the service worker.
 */

import type {
  ApiFailure,
  CollectionsResult,
  HealthResult,
  Highlight,
  SaveResult,
  TagCount,
} from "./api.js";
import type { HighlightColorName } from "./config.js";

/** Result of a background request: a value or a typed failure. */
export type Wrapped<T> = { ok: true; result: T } | { ok: false; error: ApiFailure };

export interface SaveMessage {
  type: "open-pocket/save";
  tags?: string[];
  notes?: string;
  /** `null` is Unsorted; omit to let the server decide. */
  collectionId?: string | null;
}

export interface SaveHighlightMessage {
  type: "open-pocket/save-highlight";
  tags?: string[];
  notes?: string;
  collectionId?: string | null;
  color?: HighlightColorName;
}

export interface HealthMessage {
  type: "open-pocket/health";
}

export interface InspectMessage {
  type: "open-pocket/inspect";
}

export interface CollectionsMessage {
  type: "open-pocket/collections";
}

export interface TagsMessage {
  type: "open-pocket/tags";
}

export interface LookupMessage {
  type: "open-pocket/lookup";
  url: string;
}

export type PopupMessage =
  | SaveMessage
  | SaveHighlightMessage
  | HealthMessage
  | InspectMessage
  | CollectionsMessage
  | TagsMessage
  | LookupMessage;

/** Existing bookmark found for the current page, if any. */
export interface BookmarkLookup {
  id: string;
  collectionId: string | null;
}

/** What the popup sees of the current page, including the selection. */
export interface InspectResult {
  title: string;
  url: string;
  selection: string;
  /** True when the browser refused to inject the capture function. */
  restricted: boolean;
}

/** Successful save, optionally with the highlight it created. */
export interface SaveSuccess {
  result: SaveResult;
  highlight?: Highlight;
  /** The bookmark was saved but the highlight could not be created. */
  highlightError?: ApiFailure;
  /** The same highlight text already existed; nothing new was written. */
  duplicate?: boolean;
}

export type SaveResponse = ({ ok: true } & SaveSuccess) | { ok: false; error: ApiFailure };

/** Convenience aliases used by the popup. */
export type HealthResponse = Wrapped<HealthResult>;
export type CollectionsResponse = Wrapped<CollectionsResult>;
export type TagsResponse = Wrapped<TagCount[]>;
export type LookupResponse = Wrapped<BookmarkLookup | null>;
