import { expect, test } from "vitest";
import type { Hardware } from "./bindings";
import { mostSay, specsOf, worthOf } from "./outcome";

test("says what most people say, and the worse one between two", () => {
  expect(mostSay({ great: 8, problems: 3, broken: 1 })).toBe("great");
  expect(mostSay({ great: 2, problems: 2, broken: 0 })).toBe("problems");
  expect(mostSay({ great: 1, problems: 0, broken: 1 })).toBe("broken");
  expect(worthOf({ great: 1, problems: 0, broken: 1 })).toBe(50);
  expect(worthOf("great")).toBe(100);
});

test("names a computer the way people do", () => {
  const computer = (processor: string, memory: number, names: string[], system: string) =>
    specsOf({ processor, memory: memory * 2 ** 30, graphics: names.map((name) => ({ name, driver: "", vulkan: "" })), system } as Hardware);
  expect(computer("AMD Ryzen 7 5800X 8-Core Processor", 31.3, ["NVIDIA GeForce RTX 4060 Ti"], "Arch Linux")).toBe(
    "AMD Ryzen 7 5800X · NVIDIA GeForce RTX 4060 Ti · 32 GB RAM · Arch Linux",
  );
  expect(computer("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz", 15.5, ["A", "A", "B"], "Windows 11 24H2")).toBe(
    "Intel Core i7-9700K · A + B · 16 GB RAM · Windows 11 24H2",
  );
  expect(computer("", 0, [], "")).toBe("");
});
