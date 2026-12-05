/**
 * Pure helpers shared by the popup, the service worker and the tests.
 *
 * Nothing here touches `chrome.*`, so it can be imported from Node tests after
 * `tsc` compiles the extension.
 */

import type { CollectionsResult, TagCount } from "./api.js";
import { parseTags } from "./config.js";

/** API id of Unsorted; the store represents it as `collectionId: null`. */
export const UNSORTED_COLLECTION = "-1";

/** One row of the collection picker. `id: null` is Unsorted. */
export interface CollectionChoice {
  id: string | null;
  label: string;
  count: number;
  depth: number;
  system: boolean;
}

/** A titled block inside the collection picker. */
export interface CollectionGroup {
  title: string;
  items: CollectionChoice[];
}

const collator = new Intl.Collator("es", { sensitivity: "base" });

/** Map an API/system id to the value sent in `collectionId`. */
export function toCollectionId(value: string | null | undefined): string | null {
  if (value === null || value === undefined) {
    return null;
  }
  const trimmed = value.trim();
  if (!trimmed || trimmed === UNSORTED_COLLECTION) {
    return null;
  }
  return trimmed;
}

/**
 * Build the picker contents: recent collections first, then the full tree,
 * filtered by a case-insensitive search. Trash is never a save destination.
 */
export function collectionGroups(
  data: CollectionsResult | null,
  recentIds: string[],
  query: string,
): CollectionGroup[] {
  const needle = query.trim().replace(/^#+/, "").toLowerCase();
  if (!data) {
    return [
      {
        title: "",
        items: [{ id: null, label: "Sin clasificar", count: 0, depth: 0, system: true }],
      },
    ];
  }

  const unsorted: CollectionChoice = {
    id: null,
    label: data.unsorted.title || "Sin clasificar",
    count: data.unsorted.count,
    depth: 0,
    system: true,
  };
  const collections = data.collections
    .map((collection): CollectionChoice => {
      const path = collection.path || collection.title;
      return {
        id: collection.id,
        label: path.replaceAll("/", " › "),
        count: collection.totalCount,
        depth: Math.max(0, path.split("/").length - 1),
        system: false,
      };
    })
    .filter((choice) => choice.label.toLowerCase().includes(needle))
    .sort((a, b) => collator.compare(a.label, b.label));

  const matchesUnsorted = !needle || unsorted.label.toLowerCase().includes(needle);

  if (needle) {
    const items = (matchesUnsorted ? [unsorted, ...collections] : collections).sort((a, b) => {
      if (a.system !== b.system) {
        return a.system ? -1 : 1;
      }
      return collator.compare(a.label, b.label);
    });
    return items.length > 0 ? [{ title: "Resultados", items }] : [];
  }

  const byId = new Map<string, CollectionChoice>();
  for (const choice of [unsorted, ...collections]) {
    byId.set(choice.id ?? UNSORTED_COLLECTION, choice);
  }

  const recent: CollectionChoice[] = [];
  const seen = new Set<string>();
  for (const id of recentIds) {
    const key = id || UNSORTED_COLLECTION;
    const choice = byId.get(key);
    if (choice && !seen.has(key)) {
      seen.add(key);
      recent.push(choice);
    }
  }

  const rest = [unsorted, ...collections].filter(
    (choice) => !seen.has(choice.id ?? UNSORTED_COLLECTION),
  );
  const groups: CollectionGroup[] = [];
  if (recent.length > 0) {
    groups.push({ title: "Recientes", items: recent });
  }
  groups.push({ title: "Colecciones", items: rest });
  return groups;
}

/**
 * Tags to offer below the input: the most used ones that are not selected yet,
 * optionally narrowed by what the user is typing after the last comma.
 */
export function tagSuggestions(
  all: TagCount[],
  selected: string[],
  query: string,
  limit = 8,
): TagCount[] {
  const chosen = new Set(selected);
  const needle = query.trim().replace(/^#+/, "").toLowerCase();
  return all
    .filter((row) => !chosen.has(row.tag) && (!needle || row.tag.includes(needle)))
    .sort((a, b) => b.count - a.count || collator.compare(a.tag, b.tag))
    .slice(0, Math.max(0, limit));
}

/** Text after the last comma, used to narrow the tag suggestions. */
export function currentTagQuery(input: string): string {
  const parts = input.split(",");
  return (parts[parts.length - 1] ?? "").trim();
}

/** Append a suggested tag to the comma separated input. */
export function appendTag(input: string, tag: string): string {
  return parseTags(`${input},${tag}`).join(", ");
}

/** Normalize text so "mismo texto" comparisons ignore case and whitespace. */
export function normalizeHighlightText(text: string): string {
  return text.replace(/\s+/g, " ").trim().toLowerCase();
}

/** Whether the same highlight text is already stored on a bookmark. */
export function hasHighlight(highlights: { text: string }[], text: string): boolean {
  const needle = normalizeHighlightText(text);
  return needle.length > 0 && highlights.some((row) => normalizeHighlightText(row.text) === needle);
}

/** One-line preview for the selection captured in the page. */
export function selectionPreview(text: string, max = 160): string {
  const clean = text.replace(/\s+/g, " ").trim();
  return clean.length > max ? `${clean.slice(0, max - 1)}…` : clean;
}
