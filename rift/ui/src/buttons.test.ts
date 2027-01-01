import { expect, test } from "vitest";
import { buttonActions, buttonName, buttonOf, hintsFor, shortName } from "./buttons";

test("lists the buttons of each action", () => {
  const map = { start: "Enter", a: "Enter", b: "Escape", back: "Backspace", "lefty-": "ArrowUp", dpup: "ArrowUp" };
  expect(buttonActions(map)).toEqual([
    ["Open, play or select", ["a", "start"]],
    ["Go back", ["b", "back"]],
    ["Move up", ["dpup", "lefty-"]],
  ]);
});

test("leaves out what does nothing in Rift", () => {
  expect(buttonActions({ rightstick: "z", paddle9: "Enter" })).toEqual([]);
});

test("search has a button, and every button a name", () => {
  const map = { rightstick: "h", x: "f", start: "Enter", a: "Enter" };
  expect(buttonActions(map)).toContainEqual(["Search with the on-screen keyboard", ["rightstick"]]);
  expect([buttonOf(map, "Enter"), buttonOf(map, "f"), buttonOf(map, "t")]).toEqual(["a", "x", ""]);
  expect(buttonName("rightstick")).toBe("Right stick click");
});

test("follows your own shortcuts", () => {
  const meaning = (key: string) => (key === "t" ? "q" : key);
  expect(buttonActions({ y: "t" }, meaning)).toEqual([["Previous tab", ["y"]]]);
  expect(hintsFor([["q", "Tab"], ["t", "Filters"]], { y: "t" }, meaning)).toEqual([{ buttons: ["y"], what: "Tab" }]);
});

test("names the buttons as the controller does", () => {
  expect(["a", "leftshoulder", "start"].map((b) => buttonName(b, "playStation"))).toEqual(["Cross", "L1", "Options"]);
  expect(["a", "leftshoulder", "start"].map((b) => buttonName(b, "nintendo"))).toEqual(["A", "L", "+"]);
  expect(["a", "rightstick", "start"].map((b) => shortName(b))).toEqual(["A", "RS", "Start"]);
});

test("hints follow the map, and leave out what has no button", () => {
  const swapped = { a: "Escape", b: "Enter", leftshoulder: "q", rightshoulder: "e" };
  const hints = hintsFor([["Enter", "Open"], [["q", "e"], "Tabs"], ["f", "Favourite"]], swapped);
  expect(hints).toEqual([
    { buttons: ["b"], what: "Open" },
    { buttons: ["leftshoulder", "rightshoulder"], what: "Tabs" },
  ]);
});
