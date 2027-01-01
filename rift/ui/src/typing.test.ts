import { beforeEach, expect, test } from "vitest";
import { closeTyping, current, keyAt, keyAt as named, openTyping, register, step, typeFromKeyboard, typeFromPad, type Spot } from "./typing";

const typed: string[] = [];
let gone = () => {};
beforeEach(() => {
  gone();
  typed.length = 0;
  const target = { current: { label: "Search", text: "", onText: (text: string) => typed.push((target.current.text = text)) } };
  gone = register(target);
});

/** Move there as a controller would. */
function type(key: string) {
  for (let row = 0; row < 5; row++) typeFromPad("ArrowUp");
  for (let row = 0; row < 5; row++) {
    for (let column = 0; column < 10; column++) {
      if (keyAt(current()!) === key) return typeFromPad("Enter");
      typeFromPad("ArrowRight");
    }
    typeFromPad("ArrowDown");
  }
  throw new Error(`no ${key}`);
}

test("types, corrects, clears and closes with a controller alone", () => {
  expect(openTyping()).toBe(true);
  ["z", "e", "l", "f"].forEach(type);
  typeFromPad("f");
  type("d");
  typeFromPad("t");
  type("2");
  expect(typed.at(-1)).toBe("zeld 2");
  type("Delete");
  type("Delete");
  type("a");
  expect(typed.at(-1)).toBe("zelda");
  type("Clear");
  expect(typed.at(-1)).toBe("");
  typeFromPad("Escape");
  expect(current()).toBeNull();
  typeFromPad("Enter");
  expect(typed.at(-1)).toBe("");
});

test("writes capitals and signs where they matter", () => {
  const gone = register({ current: { label: "Options", text: "", exact: true, limit: 12, onText: (text) => typed.push(text) } });
  openTyping();
  typeFromPad("e");
  type("S");
  ["t", "a", "r"].forEach(type);
  expect(typed.at(-1)).toBe("Star");
  typeFromPad("e");
  type("/");
  type(".");
  typeFromPad("e");
  type("{");
  type("}");
  expect(typed.at(-1)).toBe("Star/.{}");
  ["X", "X", "X", "X", "X"].forEach(type);
  expect(typed.at(-1)).toBe("Star/.{}XXXX");
  type("Shift");
  type("Done");
  expect(current()).toBeNull();
  gone();
});

test("the real keyboard goes on working", () => {
  openTyping();
  // On their own these are shortcuts.
  ["f", "t", "é", " ", "q"].forEach(typeFromKeyboard);
  expect(typed.at(-1)).toBe("fté q");
  typeFromKeyboard("Backspace");
  typeFromKeyboard("F5");
  typeFromKeyboard("Shift");
  expect(typed.at(-1)).toBe("fté ");
  typeFromKeyboard("Enter");
  expect(current()).toBeNull();
});

test("nothing behind a dialog is typed into", () => {
  const leave = register({ current: null });
  expect(openTyping()).toBe(false);
  leave();
  expect(openTyping()).toBe(true);
  closeTyping();
});

test("opens with what was typed, for the last field", () => {
  const over = { current: { label: "Other", text: "mario", onText: () => {} } };
  const leave = register(over);
  openTyping();
  expect(current()).toMatchObject({ label: "Other", text: "mario" });
  expect(openTyping()).toBe(false);
  // A page that closes takes the keyboard along.
  leave();
  expect(current()).toBeNull();
  openTyping();
  expect(current()?.label).toBe("Search");
  closeTyping();
});

test("every key can be reached and left again", () => {
  const keyAt = (at: Spot) => named({ label: "", text: "", at, exact: false, secret: false, layer: 0 });
  const go = (at: Spot, ...keys: string[]) => keys.reduce((spot, key) => step(spot, key), at);
  expect(go({ row: 1, column: 0 }, "ArrowLeft")).toEqual({ row: 1, column: 9 });
  const below = go({ row: 3, column: 6 }, "ArrowDown");
  expect(keyAt(below)).toBe("Clear");
  expect(go(below, "ArrowUp")).toEqual({ row: 3, column: 6 });
  expect(keyAt(go(below, "ArrowRight"))).toBe("Done");
  expect(keyAt(go(below, "ArrowRight", "ArrowRight"))).toBe("Space");
  expect(keyAt(go(below, "ArrowLeft", "ArrowLeft"))).toBe("Space");
  expect(go({ row: 0, column: 3 }, "ArrowUp")).toEqual({ row: 0, column: 3 });
});
