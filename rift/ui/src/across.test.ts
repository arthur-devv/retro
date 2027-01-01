import { expect, test } from "vitest";
import { nearest, type Box } from "./across";

const box = (left: number, top: number, width: number, height = 30): Box => ({ left, top, right: left + width, bottom: top + height });
// As on the page of a game: a cover, two rows of buttons beside it, a list and pictures.
const boxes = {
  cover: box(0, 0, 200, 300),
  play: box(220, 20, 170, 40),
  method: box(400, 20, 200, 40),
  playing: box(220, 90, 80),
  beaten: box(310, 90, 80),
  way: box(220, 150, 500, 54),
  manage: box(730, 162, 80),
  other: box(220, 208, 500, 54),
  install: box(730, 220, 80),
  shot: box(0, 330, 250, 180),
};
type Name = keyof typeof boxes;
const go = (from: Name, key: string) => Object.keys(boxes)[nearest(boxes[from], Object.values(boxes), key)];

test("leads to what is beside, above and below", () => {
  expect(go("play", "ArrowRight")).toBe("method");
  expect(go("play", "ArrowDown")).toBe("playing");
  expect(go("play", "ArrowLeft")).toBe("cover");
  expect(go("cover", "ArrowRight")).toBe("play");
  expect(go("way", "ArrowDown")).toBe("other");
  expect(go("manage", "ArrowDown")).toBe("install");
  expect(go("install", "ArrowUp")).toBe("manage");
  expect(go("install", "ArrowLeft")).toBe("other");
  expect(go("other", "ArrowDown")).toBe("shot");
});

test("stays where nothing is ahead", () => {
  expect(go("method", "ArrowRight")).toBeUndefined();
  expect(go("play", "ArrowUp")).toBeUndefined();
  expect(go("shot", "ArrowDown")).toBeUndefined();
  expect(go("shot", "ArrowRight")).toBeUndefined();
});

test("everything can be reached from the play button", () => {
  const seen = new Set<string>(["play"]);
  for (const at of seen) for (const key of ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"]) seen.add(go(at as Name, key) ?? at);
  expect([...seen].sort()).toEqual(Object.keys(boxes).sort());
});
