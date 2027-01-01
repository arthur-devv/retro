import { expect, test } from "vitest";
import { buttonActions, buttonOf } from "./buttons";

test("lists the buttons of each action", () => {
  const map = { start: "Enter", a: "Enter", b: "Escape", back: "Backspace", "lefty-": "ArrowUp", dpup: "ArrowUp" };
  expect(buttonActions(map)).toEqual([
    ["Open, then play", ["A", "Start"]],
    ["Go back", ["B", "Back"]],
    ["Move up", ["D-pad up", "Left stick up"]],
  ]);
});

test("leaves out what does nothing in Rift", () => {
  expect(buttonActions({ rightstick: "z", paddle9: "Enter" })).toEqual([]);
});

test("search has a button, and every button a name", () => {
  const map = { rightstick: "h", x: "f", start: "Enter", a: "Enter" };
  expect(buttonActions(map)).toContainEqual(["Search with the on-screen keyboard", ["Right stick click"]]);
  expect([buttonOf(map, "Enter"), buttonOf(map, "f"), buttonOf(map, "t")]).toEqual(["A", "X", ""]);
});

test("follows your own shortcuts", () => {
  expect(buttonActions({ y: "t" }, (key) => (key === "t" ? "q" : key))).toEqual([["Previous tab", ["Y"]]]);
});
