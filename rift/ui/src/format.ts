import type { GameDetails, Performance, Sort, Status } from "./bindings";

export const STATUS_LABELS: Record<Status, string> = {
  unplayed: "Not started",
  playing: "Playing",
  beaten: "Beaten",
  completed: "Mastered",
};
export const STATUSES: Status[] = ["unplayed", "playing", "beaten", "completed"];

/** The labels are what the shared preferences store, unless `saved` is. */
export const SORTS: { label: string; saved?: string; key: Sort; ascending: boolean }[] = [
  { label: "Status", key: "status", ascending: true },
  { label: "Franchise", key: "franchise", ascending: true },
  { label: "Title", key: "title", ascending: true },
  { label: "Release year", key: "releaseYear", ascending: true },
  { label: "Last played", key: "lastPlayed", ascending: false },
  { label: "Play time", key: "playTime", ascending: false },
  { label: "Recently added", saved: "New to Library", key: "added", ascending: false },
];

/** How many rows of covers fit the window, from small covers to large. */
export const COVER_ROWS = [6, 5, 4, 3, 2];
export const COVER_NAMES = ["Smallest", "Small", "Medium", "Large", "Largest"];

export const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** 9576 as "9.6K". */
export function short(n: number): string {
  if (n < 1000) return String(n);
  const [value, unit] = n < 999_500 ? [n / 1000, "K"] : [n / 1_000_000, "M"];
  return `${value.toFixed(value < 9.95 ? 1 : 0).replace(/\.0$/, "")}${unit}`;
}

/** How long ago "2026-12-31T11:37:56Z" was. */
export function ago(time: string, now = Date.now()): string {
  if (!time) return "";
  const days = Math.floor((now - Date.parse(time)) / 86_400_000);
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return `${days} days ago`;
  if (days < 14) return "last week";
  if (days < 60) return `${Math.floor(days / 7)} weeks ago`;
  if (days < 365) return `${Math.floor(days / 30)} months ago`;
  return `on ${date(new Date(time), "short")}`;
}

/** Only the day of "2026-12-31T11:37:56Z". */
export const day = (time: string) => (time ? date(new Date(time), "short") : "");

export function playTime(seconds: number): string {
  if (seconds <= 0) return "";
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const rest = minutes % 60;
  return `${Math.floor(minutes / 60)} h${rest ? ` ${rest} min` : ""}`;
}

const date = (when: Date, month: "short" | "long") =>
  when.toLocaleDateString("en-GB", { day: "numeric", month, year: "numeric" });

export function lastPlayed(seconds: number, now = Date.now()): string {
  if (seconds <= 0) return "";
  const days = Math.floor((now / 1000 - seconds) / 86400);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  return days < 30 ? `${days} days ago` : date(new Date(seconds * 1000), "short");
}

/** "2 Jan 2026, 18:04" */
export const when = (seconds: number) =>
  new Date(seconds * 1000).toLocaleString("en-GB", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });

export function bytes(n: number): string {
  if (n < 1024) return plural(n, "byte", "bytes");
  const units = ["KB", "MB", "GB", "TB"];
  const step = Math.min(units.length, Math.floor(Math.log2(n) / 10));
  const value = n / 1024 ** step;
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units[step - 1]}`;
}

export const measured = (p: Performance) =>
  [
    `Processor ${p.processor.toFixed(0)}%`,
    p.memory > 0 && `Memory ${bytes(p.memory)}`,
    p.graphics !== null && `Graphics ${p.graphics.toFixed(0)}%`,
    p.temperature !== null && `${p.temperature.toFixed(0)} °C`,
  ]
    .filter(Boolean)
    .join("  ·  ");

/** "1996-06-23" as a date; a year alone, or anything else, as it is. */
export function longDate(text: string): string {
  const [, year, month, day] = /^(\d{4})-(\d\d)-(\d\d)/.exec(text) ?? [];
  return year ? date(new Date(Number(year), Number(month) - 1, Number(day)), "long") : text;
}

/** Imports often know only the year, and store it as 1 January. */
export function released(game: GameDetails): string {
  if (game.release && !/-01-01/.test(game.release)) return longDate(game.release);
  return game.releaseYear > 0 ? String(game.releaseYear) : "";
}

/** "8h 30m", "45m" or "8.5" hours, in seconds. Empty is 0, nonsense null. */
export function parseDuration(text: string): number | null {
  const t = text.trim().toLowerCase();
  if (t === "") return 0;
  const hours = /^\d+(?:\.\d+)?$/.exec(t);
  const units = /^(?:(\d+(?:\.\d+)?)\s*h\s*)?(?:(\d+(?:\.\d+)?)\s*m)?$/.exec(t);
  if (!hours && !units) return null;
  const seconds = Math.round(hours ? Number(t) * 3600 : Number(units![1] ?? 0) * 3600 + Number(units![2] ?? 0) * 60);
  return seconds <= 2147483647 ? seconds : null;
}

/** Columns for tiles of about this width, and the width that fills them. */
export function fitTiles(width: number, tile: number, gap: number): { columns: number; tile: number } {
  const columns = Math.max(1, Math.ceil((width + gap) / (tile + gap) - 0.001));
  return { columns, tile: Math.max(1, Math.floor((width + gap) / columns) - gap) };
}

/** A colour for a name, from the blue of the logo to its pink. */
export function hueOf(name: string): number {
  let sum = 0;
  for (const letter of name.toLowerCase()) sum = (sum * 31 + letter.codePointAt(0)!) % 9973;
  return 205 + (sum % 9) * 16;
}
