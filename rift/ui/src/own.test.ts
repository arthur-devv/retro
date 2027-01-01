import { expect, test } from "vitest";
import { titleOf } from "./AddNative";

test("a PC game is named after its folder, unless that says nothing", () => {
  expect(titleOf("/home/me/Games/Star Ship/game.x86_64")).toBe("Star Ship");
  expect(titleOf("/home/me/Games/Star_Ship.AppImage")).toBe("Star Ship");
  expect(titleOf("C:\\Games\\Star Ship\\game.exe")).toBe("Star Ship");
  expect(titleOf("/home/me/apps/soh/bin/Ship of Harkinian")).toBe("Ship of Harkinian");
  expect(titleOf("/usr/bin/supertux2")).toBe("supertux2");
});
