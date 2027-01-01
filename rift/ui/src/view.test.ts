import { expect, test } from "vitest";
import { restore, toQuery } from "./view";

test("starts at home when nothing is saved", () => {
  expect(restore({})).toMatchObject({ place: "home", sort: 0, descending: false, coverSize: 2 });
});

test("knows the order by the name the Qt app saves", () => {
  const view = restore({ collectionKey: "games", sortMode: "New to Library" });
  expect(toQuery(view, "")).toMatchObject({ sort: "added", descending: true });
});

test("reads what the Qt app saved", () => {
  const view = restore({ collectionKey: "console:n64", coverSize: 3, sortMode: "Last played", sortAscending: false });
  expect(view).toMatchObject({ place: "library", coverSize: 3, descending: true });
  expect(toQuery(view, "zelda")).toMatchObject({ console: "n64", sort: "lastPlayed", descending: true, search: "zelda" });
});

test("survives preferences it does not know", () => {
  const view = restore({ collectionKey: 7, coverSize: "huge", sortMode: "Colour", sortAscending: "yes" });
  expect(view).toMatchObject({ place: "home", sort: 0, coverSize: 2, descending: false });
  expect(restore({ coverSize: 99 }).coverSize).toBe(4);
  expect(restore({ collectionKey: "collection:mario" })).toMatchObject({ place: "library", filters: { console: "" } });
});
