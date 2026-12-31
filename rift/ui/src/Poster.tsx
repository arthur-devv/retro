import { memo, useState } from "react";
import type { Game } from "./bindings";
import { Icon } from "./icons";
import { picture } from "./ipc";
import { StatusMark } from "./marks";
import { useRift } from "./store";

/** A 2:3 cover, or the title on a plate when there is no art. */
export function Cover(props: {
  kind: "poster" | "release" | "project";
  id: string;
  /** Changes with the picture; empty when there is none. */
  version: string;
  title: string;
  note: string;
  width: number;
  /** Something you do not have. */
  dimmed?: boolean;
  /** It may take a while, so the title is there until then. */
  slow?: boolean;
}) {
  const { version, title, dimmed } = props;
  // Which cover loaded or failed, so a changed one starts over.
  const [shown, setShown] = useState("");
  const [failed, setFailed] = useState("");
  const missing = !version || failed === version;
  return (
    <div
      className={`@container relative aspect-2/3 w-full overflow-hidden rounded-[4.5%/3%] bg-linear-to-b from-surface-up to-surface`}
    >
      {(missing || (props.slow && shown !== version)) && (
        <div className="absolute inset-0 flex h-full flex-col items-center justify-center gap-[5cqw] px-[9cqw] text-center">
          <div className={`line-clamp-5 font-display text-[11.5cqw] leading-tight font-bold ${dimmed ? "text-dim" : "text-mid"}`}>{title}</div>
          <div className="line-clamp-2 text-[7.5cqw] text-dim">{props.note}</div>
        </div>
      )}
      {!missing && (
        <img
          src={picture(props.kind, props.id, version, props.width)}
          alt={title}
          decoding="async"
          onLoad={() => setShown(version)}
          onError={() => setFailed(version)}
          className={`relative size-full object-cover transition-opacity duration-200 ${shown !== version ? "opacity-0" : dimmed ? "opacity-34" : ""}`}
        />
      )}
      <div className="absolute inset-0 rounded-[inherit] border border-white/9" />
    </div>
  );
}

export function Poster({ game, width }: { game: Game; width: number }) {
  const console = useRift((s) => s.consoles.find((c) => c.shortName === game.console)?.name ?? "");
  return <Cover kind="poster" id={game.id} version={game.cover} title={game.title} note={console} width={width} />;
}

/** The frame of the selected cover. */
export function Selection({ on }: { on: boolean }) {
  return (
    <div
      className={`pointer-events-none absolute -inset-4 rounded-[5.5%/3.8%] border-[max(2px,calc(var(--spacing)*2.5))] border-accent transition-opacity duration-150 ${on ? "" : "opacity-0"}`}
    />
  );
}

const badge = "absolute grid size-22 place-items-center rounded-full bg-black/62";

/** A cover you can pick. On Home a click plays; in the library it opens the
    game's page, and a right click or a double click plays. */
export const Card = memo(function Card(props: {
  game: Game;
  width: number;
  selected: boolean;
  hoverable?: boolean;
  clickPlays?: boolean;
  onPlay: (id: string) => void;
  onOpen: (id: string) => void;
}) {
  const { game, width, selected, hoverable = true, clickPlays = false, onPlay, onOpen } = props;
  const marked = game.status !== "unplayed";
  const lift = hoverable ? "hover:z-2 hover:scale-103 hover:shadow-[0_8px_24px_#000b]" : "";
  return (
    <div
      role="button"
      aria-label={game.title}
      onClick={() => (clickPlays ? onPlay : onOpen)(game.id)}
      onDoubleClick={() => clickPlays || onPlay(game.id)}
      onContextMenu={(event) => {
        event.preventDefault();
        (clickPlays ? onOpen : onPlay)(game.id);
      }}
      className={`group relative cursor-pointer rounded-[4.5%/3%] transition-[scale,box-shadow] duration-200 ease-out ${
        selected ? "z-2 scale-103 shadow-[0_8px_24px_#000b]" : "shadow-[0_4px_12px_#0006]"
      } ${lift}`}
      style={{ width }}
    >
      <Poster game={game} width={width} />
      <div
        className={`pointer-events-none absolute inset-0 rounded-[inherit] bg-linear-to-b from-white/13 to-transparent to-45% transition-opacity duration-200 ${
          selected ? "" : hoverable ? "opacity-0 group-hover:opacity-100" : "opacity-0"
        }`}
      />
      {clickPlays && (
        <span className="absolute top-1/2 left-1/2 grid size-[min(36%,calc(var(--spacing)*52))] -translate-1/2 place-items-center rounded-full border border-white/25 bg-black/62 opacity-0 transition-opacity duration-150 group-hover:opacity-100">
          <Icon name="play" className="size-[56%]" />
        </span>
      )}
      {game.favorite && (
        <span className={`${badge} top-7 right-7`}>
          <Icon name="starred" className="size-13 text-gold" />
        </span>
      )}
      {marked && (
        <span className="absolute right-7 bottom-7">
          <StatusMark status={game.status} className="size-22 text-[calc(var(--spacing)*20)]" />
        </span>
      )}
      {game.ambiguous && game.version && (
        <span
          className={`absolute bottom-7 left-7 h-20 truncate rounded-full bg-black/72 px-6 text-center text-micro leading-[calc(var(--spacing)*20)] font-semibold ${
            marked ? "max-w-[calc(100%-var(--spacing)*44)]" : "max-w-[calc(100%-var(--spacing)*14)]"
          }`}
        >
          {game.version}
        </span>
      )}
      <Selection on={selected} />
    </div>
  );
});
