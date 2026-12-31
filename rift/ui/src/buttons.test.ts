import { expect, test } from "vitest";
import { buttonActions } from "./buttons";

test("lists the buttons of each action", () => {
  const map = { start: "Enter", a: "Enter", b: "Escape", back: "Backspace", "lefty-": "ArrowUp", dpup: "ArrowUp" };
  expect(buttonActions(map)).toEqual([
    ["Open, then play", ["A", "Start"]],
    ["Go back", ["B", "Back"]],
    ["Move up", ["D-pad up", "Left stick up"]],
  ]);
});

test("leaves out what does nothing in Rift", () => {
  expect(buttonActions({ rightstick: "h", paddle9: "Enter" })).toEqual([]);
});

test("follows your own shortcuts", () => {
  expect(buttonActions({ y: "t" }, (key) => (key === "t" ? "q" : key))).toEqual([["Previous tab", ["Y"]]]);
});
