// What the library shows and how. The parts worth keeping are saved in the
// preferences this app shares with the Qt one.
import { useCallback, useEffect, useState } from "react";
import type { GameQuery, Status } from "./bindings";
import { COVER_ROWS, SORTS } from "./format";
import * as ipc from "./ipc";

export interface Filters {
  console: string;
  favourites: boolean | null;
  status: Status | null;
  genres: string[];
  decades: string[];
  franchises: string[];
}
export const NO_FILTERS: Filters = {
  console: "",
  favourites: null,
  status: null,
  genres: [],
  decades: [],
  franchises: [],
};

export type Place = "home" | "library" | "discover";
/** In the order of their tabs. */
export const PLACES: Place[] = ["home", "library", "discover"];

export interface View {
  place: Place;
  filters: Filters;
  sort: number;
  descending: boolean;
  coverSize: number;
}

/** Read preferences the Qt app may have written, whatever they hold. */
export function restore(saved: Record<string, unknown>): View {
  const place = typeof saved.collectionKey === "string" ? saved.collectionKey : "home";
  const sort = Math.max(0, SORTS.findIndex((s) => savedSort(s) === saved.sortMode));
  const size = Math.round(Number(saved.coverSize ?? 2));
  return {
    place: place === "home" ? "home" : "library",
    filters: { ...NO_FILTERS, console: place.startsWith("console:") ? place.slice(8) : "" },
    sort,
    descending: !(typeof saved.sortAscending === "boolean" ? saved.sortAscending : SORTS[sort]!.ascending),
    coverSize: Number.isFinite(size) ? Math.min(COVER_ROWS.length - 1, Math.max(0, size)) : 2,
  };
}

const savedSort = (s: (typeof SORTS)[number]) => s.saved ?? s.label;

const collectionKey = (view: View) =>
  view.place === "home" ? "home" : view.filters.console ? `console:${view.filters.console}` : "games";

export function toQuery(view: View, search: string): GameQuery {
  return { ...view.filters, search, played: false, sort: SORTS[view.sort]!.key, descending: view.descending };
}

/** Null until the preferences are read. */
export function useView(): [View | null, (change: Partial<View>) => void] {
  const [view, setView] = useState<View | null>(null);
  useEffect(() => {
    ipc.preferences().then((saved) => setView(restore(saved)));
  }, []);
  const change = useCallback((change: Partial<View>) => {
    setView((old) => {
      if (!old) return old;
      const next = { ...old, ...change };
      queueMicrotask(() => {
        // The Qt app has no such place, so the last one it knows stays.
        if (next.place !== "discover" && collectionKey(next) !== collectionKey(old)) ipc.setPreference("collectionKey", collectionKey(next));
        if (next.coverSize !== old.coverSize) ipc.setPreference("coverSize", next.coverSize);
        if (next.sort !== old.sort) ipc.setPreference("sortMode", savedSort(SORTS[next.sort]!));
        if (next.descending !== old.descending) ipc.setPreference("sortAscending", !next.descending);
      });
      return next;
    });
  }, []);
  return [view, change];
}
