import { expect, test } from "vitest";
import type { ProjectRow } from "./bindings";
import { arrange, CAPTION, HEAD, picks, STACKED } from "./arrange";

const project = (id: string, more: Partial<ProjectRow> = {}) =>
  ({ id, repository: id, plays: id, games: [], standing: "discovered", refusal: "", installed: false, review: null, stars: 0, downloads: null, ...more }) as ProjectRow;
const ids = (items: ProjectRow[], ratings = {}, count = 9) => picks(items, { preview: false, ratings }, count).map((p) => p.id);

/** What the three rows need, from the top of the page to its end. */
function needed(width: number, height: number, unit: number, size: number) {
  const { beside, recent, added, cards } = arrange(width, height, unit, size);
  const fixed = 12 + 16 + 3 * HEAD + 2 * 20 + CAPTION + (beside ? 0 : STACKED + 20);
  return fixed * unit + 1.5 * (recent.tile + added.tile) + cards.height;
}
/** The window without the bar at its top. */
const page = (width: number, height: number) => {
  const unit = Math.min(2, Math.max(0.8, height / 1080));
  return [width, height - 64 * unit, unit] as const;
};

test("six games to continue, nine new ones and four native ones on a wide screen", () => {
  for (const [width, height] of [[1280, 720], [1600, 900], [1920, 1080], [2560, 1440], [3840, 2160]] as const) {
    const { beside, recent, added, cards } = arrange(...page(width, height), 2);
    expect([beside, recent.columns, added.columns, cards.columns]).toEqual([true, 6, 9, 4]);
  }
});

test("everything fits on one page", () => {
  for (const [width, height] of [[640, 600], [900, 700], [1280, 720], [1280, 1024], [1920, 1080], [1920, 1046], [3440, 1440], [3840, 2160]] as const) {
    for (const size of [0, 1, 2, 3, 4]) {
      const at = page(width, height);
      expect(needed(...at, size)).toBeLessThanOrEqual(at[1]);
      const { added, cards } = arrange(...at, size);
      for (const { columns, tile, gap } of [added, cards]) expect(columns * (tile + gap) - gap).toBeLessThanOrEqual(width - 36 * at[2] + 0.01);
    }
  }
});

test("covers follow the cover size", () => {
  const tiles = [0, 1, 2, 3, 4].map((size) => arrange(...page(1920, 1080), size).recent.tile);
  expect(tiles).toEqual([...new Set(tiles)].toSorted((a, b) => a - b));
});

test("suggests what is recommended, then what reviews praise", () => {
  const mine = { games: [{ id: "g", title: "G", evidence: "id", recommended: "Made for your copy" }] } as Partial<ProjectRow>;
  const ratings = { good: { great: 3, problems: 0, broken: 0 }, bad: { great: 0, problems: 0, broken: 2 }, so: { great: 0, problems: 1, broken: 0 } };
  expect(ids([project("so"), project("popular"), project("bad"), project("good"), project("mine", mine)], ratings)).toEqual(["mine", "good", "popular", "so"]);
});

test("leaves out what is installed, cannot be, or plays the same game", () => {
  const items = [
    project("first", { plays: "Star Quest" }),
    project("again", { plays: "star quest" }),
    project("here", { installed: true }),
    project("never", { refusal: "It has no build" }),
    project("other", { standing: "otherCopy" }),
    project("yours", { review: { verdict: "broken", note: "" } }),
    project("unnamed", { plays: "" }),
    project("nameless", { plays: "" }),
  ];
  expect(ids(items)).toEqual(["first", "unnamed", "nameless"]);
  expect(ids(items, {}, 2)).toEqual(["first", "unnamed"]);
});
