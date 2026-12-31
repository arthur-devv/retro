import { expect, test } from "vitest";
import type { GameDetails } from "./bindings";
import { ago, bytes, fitTiles, hueOf, lastPlayed, longDate, measured, parseDuration, playTime, released, short } from "./format";

test("play time", () => {
  expect([0, 45, 60, 3600, 5400, 3599].map(playTime)).toEqual(["", "45s", "1 min", "1 h", "1 h 30 min", "1 h"]);
});

test("a time to beat as people write it", () => {
  expect(["", "8.5", "8h 30m", "8H30M", "45m", " 2 h "].map(parseDuration)).toEqual([0, 30600, 30600, 30600, 2700, 7200]);
  expect(["abc", "-1", "1:30", "1e99", "99999999999"].map(parseDuration)).toEqual([null, null, null, null, null]);
});

test("last played", () => {
  const now = Date.UTC(2026, 5, 15, 12);
  const ago = (days: number) => lastPlayed(now / 1000 - days * 86400, now);
  expect([lastPlayed(0, now), ago(0), ago(1), ago(29), ago(31)]).toEqual(["", "Today", "Yesterday", "29 days ago", "15 May 2026"]);
  // A clock that was set back.
  expect(ago(-1)).toBe("Today");
});

test("release dates", () => {
  expect(longDate("1996-06-23")).toBe("23 June 1996");
  expect(longDate("1996")).toBe("1996");
  const on = (release: string, releaseYear: number) => released({ release, releaseYear } as GameDetails);
  expect([on("1996-06-23", 1996), on("1996-01-01", 1996), on("", 1996), on("", 0)]).toEqual(["23 June 1996", "1996", "1996", ""]);
});

test("tiles fill the width", () => {
  for (const width of [1, 320, 1280, 1920, 3840]) {
    const { columns, tile } = fitTiles(width, 180, 12);
    expect(columns * (tile + 12) - 12).toBeLessThanOrEqual(Math.max(width, 1));
    expect(tile).toBeGreaterThan(0);
  }
});

test("sizes and measurements", () => {
  expect([0, 1, 1023, 1024, 131072, 33567543296].map(bytes)).toEqual(["0 bytes", "1 byte", "1023 bytes", "1.0 KB", "128 KB", "31 GB"]);
  expect(measured({ processor: 12.4, memory: 0, graphics: null, temperature: 61 })).toBe("Processor 12%  ·  61 °C");
});

test("shortens large numbers and times", () => {
  expect([999, 9576, 281_000, 999_900, 2_340_000].map(short)).toEqual(["999", "9.6K", "281K", "1M", "2.3M"]);
  const now = Date.parse("2026-12-31T12:00:00Z");
  expect(ago("2026-12-31T01:00:00Z", now)).toBe("today");
  expect(ago("2026-12-22T01:00:00Z", now)).toBe("last week");
  expect(ago("", now)).toBe("");
});

test("the colour of a name", () => {
  expect(hueOf("Star Quest")).toBe(hueOf("STAR QUEST"));
  const hues = new Set(["Star Quest", "Moon Racer", "Zakuro", "", "ポケモン"].map(hueOf));
  expect(hues.size).toBeGreaterThan(2);
  for (const hue of hues) expect(hue >= 205 && hue <= 333).toBe(true);
});
