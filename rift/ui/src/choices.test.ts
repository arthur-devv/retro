import { expect, test } from "vitest";
import type { GameDetails, PlayOption, PortView, ProjectRow } from "./bindings";
import { bestNative, nativeWays, ranked, status } from "./choices";

const game = { id: "a", title: "Star", evidence: "title", recommended: "Has a full release" } as const;
const row = { id: "42", port: "", standing: "compatible", refusal: "", installed: false, games: [game] } as ProjectRow;

test("distinguishes a tentative title from an incompatible or unsupported build", () => {
  expect(status(row).label).toBe("Likely match");
  expect(status({ ...row, standing: "otherCopy" }).label).toBe("Incompatible copy");
  expect(status({ ...row, refusal: "Missing checksum" }).label).toBe("Unsupported");
  expect(status({ ...row, installed: true, standing: "installed" }).label).toBe("Needs setup");
});

test("recommendations are specific to the copy and linked runtime", () => {
  expect(bestNative("a", [row], [])).toBe(row);
  expect(bestNative("b", [row], [])).toBeUndefined();
  const installed = { ...row, installed: true, standing: "playable" } as const;
  const options = [{ version: { port: "project:42" }, problem: "Missing runtime" }] as GameDetails["options"];
  expect(bestNative("a", [installed], options)).toBeUndefined();
  expect(bestNative("a", [installed], [])).toBe(installed);
});

test("every native version is listed once, with how it starts", () => {
  const port = { id: "soh", guided: true } as PortView;
  const guided = { ...row, id: "7", port: "soh" };
  const options = [
    { key: "emulation", version: null },
    { key: "native:1", version: { port: "project:42" } },
    { key: "native:2", version: { port: "soh" } },
    { key: "native:3", version: { port: "" } },
  ] as PlayOption[];
  const ways = nativeWays([row, guided], [port, { id: "mine", guided: false } as PortView], options);
  expect(ways.map((w) => [w.key, w.option?.key])).toEqual([["42", "native:1"], ["7", "native:2"], ["native:3", "native:3"]]);
  expect(nativeWays([], [port], options.slice(2, 3)).map((w) => w.key)).toEqual(["soh"]);
});

test("only what has a value gets a rank for it", () => {
  const ways = nativeWays([row, { ...row, id: "b", stars: 9000 }, { ...row, id: "c" }], [], [{ key: "native:1", version: { port: "" } }] as PlayOption[]);
  const ranks = (value?: (p: ProjectRow) => number | null) => ranked(ways, value).map((r) => [r.way.key, r.rank]);
  expect(ranks()).toEqual([["42", 1], ["b", 2], ["c", 3], ["native:1", null]]);
  expect(ranks((p) => ({ 42: 50, c: 100 })[p.id] ?? null)).toEqual([["c", 1], ["42", 2], ["b", null], ["native:1", null]]);
});
