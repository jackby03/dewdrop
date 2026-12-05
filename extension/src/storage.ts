/**
 * Small UI state kept next to the settings: recent collections used as save
 * destinations. It never contains page content or tokens.
 */

import { UNSORTED_COLLECTION } from "./model.js";

const RECENT_KEY = "openPocketRecentCollections";

/** How many collections the picker remembers. */
export const RECENT_LIMIT = 6;

/** Recent collection ids, most recent first. `-1` means Unsorted. */
export async function loadRecentCollections(): Promise<string[]> {
  const stored = await chrome.storage.local.get(RECENT_KEY);
  const value = stored[RECENT_KEY];
  if (!Array.isArray(value)) {
    return [];
  }
  return value
    .filter((entry): entry is string => typeof entry === "string" && entry.length > 0)
    .slice(0, RECENT_LIMIT);
}

/**
 * Remember a collection the user picked for a save. Passing `null` stores
 * Unsorted as `-1`, which is the id the collections API uses for it.
 */
export async function rememberCollection(id: string | null): Promise<void> {
  const key = id ?? UNSORTED_COLLECTION;
  const previous = await loadRecentCollections();
  const next = [key, ...previous.filter((entry) => entry !== key)].slice(0, RECENT_LIMIT);
  await chrome.storage.local.set({ [RECENT_KEY]: next });
}
