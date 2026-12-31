import { useCallback } from "react";
import { fitTiles } from "./format";
import * as ipc from "./ipc";
import { Card } from "./Poster";
import { useRift } from "./store";
import { Tiles, type Layout } from "./Tiles";

/** Every matching game. */
export function Grid(props: {
  ids: string[];
  rows: number;
  selected: string | null;
  onSelect: (id: string) => void;
  onOpen: (id: string) => void;
  active: boolean;
}) {
  const { rows, onOpen } = props;
  const games = useRift((s) => s.games);
  const play = useCallback((id: string) => void ipc.launch(id), []);

  const layout = (width: number, height: number, unit: number): Layout => {
    const pad = 18 * unit;
    const gap = Math.round(18 * unit);
    const top = Math.round(8 * unit);
    // As wide as lets this many rows fit, then stretched to fill the width.
    const wanted = ((innerHeight / unit - 64 - 4 - 58 - 8 - 4 - 8) / rows - 18) / 1.5;
    const { columns, tile } = fitTiles(width - 2 * pad, wanted * unit, gap);
    const rowHeight = Math.max(Math.round(tile * 1.5) + gap, Math.ceil((height - top) / rows));
    return { columns, tile, gap, rowHeight, pad, top };
  };
  return (
    <Tiles
      ids={props.ids}
      layout={layout}
      selected={props.selected}
      onSelect={props.onSelect}
      onOpen={onOpen}
      active={props.active}
      onKey={(key, id) => {
        const game = games.get(id);
        if (key === "i") onOpen(id);
        else if (key === "f" && game) ipc.setFavorite(id, !game.favorite);
        else return false;
        return true;
      }}
      className="mb-12"
    >
      {(id, { width, selected, hoverable }) => {
        const game = games.get(id);
        return game && <Card game={game} width={width} selected={selected} hoverable={hoverable} onPlay={play} onOpen={onOpen} />;
      }}
    </Tiles>
  );
}
