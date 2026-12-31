import { expect, test } from "vitest";
import type { GameDetails, ProjectRow } from "./bindings";
import { bestNative, status } from "./choices";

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
