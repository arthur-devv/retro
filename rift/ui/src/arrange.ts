// How Home is laid out, and which native games it suggests.
import type { ProjectRow } from "./bindings";
import { type Known, signalsOf } from "./Signals";

/** How large covers are for each cover size, from small to large. Larger ones
    take their room from the native games, which need some. */
const SCALES = [0.8, 0.9, 1, 1.04, 1.08];
/** All in spacing steps. The statistics have at least this width. */
const SIDE = 340;
const BESIDE = 24;
const GAP = 20;
export const HEAD = 42;
export const CAPTION = 44;
const TOP = 12;
const BOTTOM = 16;
const BETWEEN = 20;
/** The statistics on a row of their own, in a narrow window. */
export const STACKED = 164;
/** What the covers and the native games share at the least. Below that the page scrolls. */
const LEAST = 380;
/** Of that, for the covers of each row. */
const RECENT = 0.445;
const ADDED = 0.376;
const CARD = { width: 430, low: 92, high: 200 };

interface Row {
  columns: number;
  tile: number;
  gap: number;
}

/** Tiles of about this width over the whole width. They are never wider, so
    that they are never higher: what is left goes between them. */
function spread(width: number, wanted: number): Row {
  const columns = Math.max(1, Math.floor((width + GAP) / (wanted + GAP) + 0.6));
  const tile = Math.min(wanted, (width + GAP) / columns - GAP);
  return { columns, tile, gap: columns > 1 ? (width - columns * tile) / (columns - 1) : GAP };
}

/** Everything on one page: the height decides how large covers are, the width
    how many there are. `unit` is the length of a spacing step. */
export function arrange(width: number, height: number, unit: number, coverSize: number) {
  const room = width / unit - 36;
  const beside = room >= 640;
  const fixed = TOP + BOTTOM + 3 * HEAD + 2 * BETWEEN + CAPTION + (beside ? 0 : STACKED + BETWEEN);
  const share = Math.max(LEAST, height / unit - fixed - 2);
  const scale = Math.min(SCALES[coverSize] ?? 1, (share - CARD.low) / (share * (RECENT + ADDED)));

  const wanted = (share * RECENT * scale) / 1.5;
  const shelf = beside ? room - SIDE - BESIDE : room;
  const columns = Math.max(1, Math.floor((shelf + GAP) / (wanted + GAP) + 0.2));
  const recent = { columns, tile: Math.min(wanted, (shelf + GAP) / columns - GAP), gap: GAP };
  const added = spread(room, (share * ADDED * scale) / 1.5);
  const left = share - 1.5 * (recent.tile + added.tile);
  const count = Math.max(1, Math.round((room + GAP) / (CARD.width + GAP)));
  const cards = { columns: count, tile: (room + GAP) / count - GAP, gap: GAP, height: Math.max(CARD.low, Math.min(CARD.high, left)) };
  const px = ({ columns, tile, gap }: Row) => ({ columns, tile: Math.floor(tile * unit), gap: gap * unit });
  return { beside, recent: px(recent), added: px(added), cards: { ...px(cards), height: Math.floor(cards.height * unit) } };
}

/** The native games to suggest, from a list with the likeliest first. Those
    Rift recommends for your games lead, then what reviews praise. Left out is
    what you have, what will not run, and a second version of the same game. */
export function picks(items: ProjectRow[], known: Known, count: number): ProjectRow[] {
  const rank = (p: ProjectRow) => {
    const { recommended, verdict } = signalsOf(p, known);
    if (p.installed || p.refusal || p.standing === "otherCopy" || verdict === "broken") return null;
    if (verdict === "problems") return 3;
    return recommended ? 0 : verdict === "great" ? 1 : 2;
  };
  const seen = new Set<string>();
  return items
    .flatMap((p) => {
      const at = rank(p);
      return at === null ? [] : [{ p, at }];
    })
    .sort((a, b) => a.at - b.at)
    .filter(({ p }) => {
      const game = (p.games[0]?.id ?? p.plays.toLowerCase()) || p.id;
      return !seen.has(game) && seen.add(game);
    })
    .slice(0, count)
    .map(({ p }) => p);
}
