import { expect, test } from "vitest";
import { asUsername, initials, usernameProblem } from "./profile";

test("turns what you type into a username", () => {
  expect(asUsername("Ann Plays")).toBe("ann_plays");
  expect(asUsername("ann.b-c")).toBe("ann_b_c");
  expect(asUsername("Zoë!<b>")).toBe("zob");
  expect(asUsername("x".repeat(30))).toHaveLength(20);
});

test("says what is wrong with one before the server is asked", () => {
  expect(usernameProblem("an")).toMatch("3 to 20");
  expect(usernameProblem("_ann")).toMatch("Start and end");
  expect(usernameProblem("ann_")).toMatch("Start and end");
  expect(usernameProblem("ann_1")).toBe("");
});

test("shows someone without a picture by their letters", () => {
  expect(initials("Ann")).toBe("A");
  expect(initials(" ann  of green gables ")).toBe("AG");
  expect(initials("🎮 Ann")).toBe("🎮A");
  expect(initials("  ")).toBe("?");
});
