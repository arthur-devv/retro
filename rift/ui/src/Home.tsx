import { useMemo, useRef, useState, type ReactNode } from "react";
import type { Game } from "./bindings";
import { fitTiles, lastPlayed, playTime, plural } from "./format";
import { useSize } from "./Tiles";
import { Icon, type IconName } from "./icons";
import * as ipc from "./ipc";
import { isAccept, useKeys } from "./keys";
import { Card, Poster } from "./Poster";
import { useGlide } from "./scroll";
import { everything, useQuery, useRift } from "./store";

const RECENT = { ...everything, played: true, sort: "lastPlayed", descending: true } as const;
const PLAYING = { ...everything, status: "playing", sort: "lastPlayed", descending: true } as const;
const ADDED = { ...everything, sort: "added", descending: true } as const;
const RESUME = 5;

const play = (id: string) => void ipc.launch(id);

export function Home({ active, onOpen }: { active: boolean; onOpen: (id: string) => void }) {
  const view = useRef<HTMLDivElement>(null);
  const { width, unit } = useSize(view);
  const glide = useGlide(view, () => (view.current?.clientHeight ?? 0) * 0.2);
  const games = useRift((s) => s.games);
  const error = useRift((s) => s.error);
  const find = (ids: string[] | null) => (ids ?? []).flatMap((id) => games.get(id) ?? []);
  const recent = find(useQuery(RECENT)).slice(0, RESUME);
  const current = find(useQuery(PLAYING))[0];
  // Only when the game you are in the middle of is not in the first shelf.
  const featured = current && !recent.includes(current) ? current : undefined;

  const gap = Math.round(18 * unit);
  const room = width - 36 * unit;
  const tile = Math.max(120, ((innerHeight / unit - 64 - 118) / 2 - 38) / 1.5) * unit;
  const added = fitTiles(room, tile, gap);
  const newest = find(useQuery(ADDED)).slice(0, added.columns);
  const split = recent.length > 0 && room >= 1040 * unit;
  const shelf = split ? Math.min(room - 400 * unit - 22 * unit, RESUME * tile + (RESUME - 1) * gap) : room;
  const resume = Math.max(1, Math.floor((shelf + gap) / RESUME) - gap);

  const random = () => {
    const all = [...games.keys()];
    const pick = all[Math.floor(Math.random() * all.length)];
    if (pick !== undefined) onOpen(pick);
  };

  // Rows of things to pick, in the order they are on screen.
  const rows: (() => void)[][] = [
    recent.map((g) => () => onOpen(g.id)),
    [...(featured ? [() => onOpen(featured.id)] : []), ...(games.size ? [random] : [])],
    newest.map((g) => () => onOpen(g.id)),
  ];
  const [at, setAt] = useState<[number, number] | null>(null);
  const picked = (row: number, column: number) => active && at?.[0] === row && at[1] === column;
  const moveRow = (step: number) => {
    let next = (at?.[0] ?? (step > 0 ? -1 : rows.length)) + step;
    while (rows[next]?.length === 0) next += step;
    if (!rows[next]) return;
    setAt([next, Math.min(at?.[1] ?? 0, rows[next]!.length - 1)]);
    // The first two rows are the top of the page, the last one its end.
    glide.to(next === 2 ? Infinity : 0);
  };
  useKeys(({ key, repeat }) => {
    if (key === "ArrowDown" || key === "ArrowUp") moveRow(key === "ArrowDown" ? 1 : -1);
    else if (key === "ArrowLeft" || key === "ArrowRight") {
      if (!at) moveRow(1);
      else {
        const last = (rows[at[0]]?.length ?? 1) - 1;
        setAt([at[0], Math.min(last, Math.max(0, at[1] + (key === "ArrowRight" ? 1 : -1)))]);
      }
    } else if (isAccept(key)) {
      if (!repeat) at ? rows[at[0]]?.[at[1]]?.() : moveRow(1);
    } else if (key === "PageUp" || key === "PageDown") {
      glide.to(glide.target() + (view.current?.clientHeight ?? 0) * (key === "PageUp" ? -0.85 : 0.85));
    } else return false;
    return true;
  }, active);

  const surprise = (
    <button
      onClick={random}
      className={`group relative flex min-h-74 flex-1 items-center overflow-hidden rounded-panel border bg-linear-to-r px-20 text-left transition active:scale-[0.985] ${
        picked(1, featured ? 1 : 0)
          ? "border-accent from-[#3a4f9c] to-[#6a49b0] ring-1 ring-accent"
          : "border-white/12 from-[#2c3c74] to-[#4b3683] hover:from-[#3a4f9c] hover:to-[#6a49b0]"
      }`}
    >
      <span>
        <span className="block font-display text-large font-bold text-white">Surprise me</span>
        <span className="mt-3 block text-small text-white/75">Open a random game</span>
      </span>
      <Icon
        name="dice"
        className="absolute right-14 size-[min(80%,calc(var(--spacing)*120))] w-auto -rotate-8 text-white opacity-20 transition duration-300 group-hover:rotate-14 group-hover:opacity-34"
      />
    </button>
  );

  return (
    <div ref={view} className="scroll-hidden min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-18 pt-8">
      {width > 0 && (
        <div className="flex flex-col gap-22 pb-24">
          <div className={`flex ${split ? "gap-22" : "flex-col gap-22"}`}>
            {recent.length > 0 && (
              <Shelf title="Continue playing" note="Click to resume" gap={gap}>
                {recent.map((game, i) => (
                  <Card key={game.id} game={game} width={resume} selected={picked(0, i)} clickPlays onPlay={play} onOpen={onOpen} />
                ))}
              </Shelf>
            )}
            {games.size > 0 && (
              <div className={`flex min-w-0 flex-1 flex-col gap-14 ${split ? "pt-36" : ""}`}>
                <Stats games={[...games.values()]} wide={(split ? room - shelf : room) >= 760 * unit} />
                {surprise}
              </div>
            )}
          </div>

          {games.size === 0 && (
            <p className="text-mid">{error || "No games found. Add files to a configured folder and refresh the library."}</p>
          )}
          {featured && <Featured game={featured} selected={picked(1, 0)} width={112 * unit} onOpen={onOpen} />}
          {games.size > 0 && recent.length === 0 && !featured && (
            <div className="py-12 text-center">
              <div className="text-large font-semibold text-mid">Nothing played yet</div>
              <div className="mt-6 text-dim">Launch something and it will be waiting here.</div>
            </div>
          )}
          {newest.length > 0 && (
            <Shelf title="New to Library" note="Newest first" gap={gap}>
              {newest.map((game, i) => (
                <Card key={game.id} game={game} width={added.tile} selected={picked(2, i)} clickPlays onPlay={play} onOpen={onOpen} />
              ))}
            </Shelf>
          )}
        </div>
      )}
    </div>
  );
}

function Shelf({ title, note, gap, children }: { title: string; note: string; gap: number; children: ReactNode }) {
  return (
    <section>
      <SectionTitle title={title} note={note} />
      <div className="mt-11 flex" style={{ gap }}>
        {children}
      </div>
    </section>
  );
}

export function SectionTitle({ title, note }: { title: string; note: string }) {
  return (
    <h2 className="flex h-25 items-baseline gap-10">
      <span className="font-display text-large font-bold tracking-[-0.01em]">{title}</span>
      <span className="text-small text-dim">{note}</span>
    </h2>
  );
}

function Stats({ games, wide }: { games: Game[]; wide: boolean }) {
  const consoles = useRift((s) => s.consoles.length);
  const { total, beaten, mastered, blocked } = useMemo(() => {
    const count = (test: (g: Game) => boolean) => games.filter(test).length;
    return {
      total: games.reduce((sum, g) => sum + g.playTime, 0),
      beaten: count((g) => g.status === "beaten"),
      mastered: count((g) => g.status === "completed"),
      blocked: count((g) => !g.playable),
    };
  }, [games]);
  const share = (n: number) => (n ? `max(calc(var(--spacing) * 6), ${(100 * n) / games.length}%)` : "0");
  const finished = beaten + mastered;
  return (
    <div className="rounded-panel border border-stroke bg-surface p-18">
      <div className={`grid gap-y-16 ${wide ? "grid-cols-4" : "grid-cols-2"}`}>
        <Figure
          icon="games"
          tint="bg-accent/14 text-accent"
          value={String(games.length)}
          label={`Games · ${plural(consoles, "console", "consoles")}${blocked ? `  ·  ${blocked} can't launch` : ""}`}
        />
        <Figure icon="clock" tint="bg-gold/14 text-gold" value={playTime(total) || "—"} label="Play time" />
        <Figure icon="flag" tint="bg-good/14 text-good" value={String(beaten)} label="Beaten" />
        <Figure icon="trophy" tint="bg-purple/14 text-purple" value={String(mastered)} label="Mastered" />
      </div>
      <div className="mt-18 flex items-baseline justify-between">
        <span className="font-semibold">Progress</span>
        <span className="tabular text-small whitespace-pre text-mid">
          {finished} / {games.length} finished{"  ·  "}
          {Math.round((100 * finished) / games.length)}%
        </span>
      </div>
      <div className="relative mt-8 h-6 overflow-hidden rounded-full bg-surface-up">
        <div className="absolute inset-y-0 left-0 rounded-full bg-good transition-[width] duration-300" style={{ width: share(finished) }} />
        <div className="absolute inset-y-0 left-0 rounded-full bg-purple transition-[width] duration-300" style={{ width: share(mastered) }} />
      </div>
    </div>
  );
}

function Figure({ icon, tint, value, label }: { icon: IconName; tint: string; value: string; label: string }) {
  return (
    <div className="flex min-w-0 items-center gap-11">
      <span className={`grid size-38 shrink-0 place-items-center rounded-[calc(var(--spacing)*11)] ${tint}`}>
        <Icon name={icon} className="size-20" />
      </span>
      <span className="min-w-0">
        <span className="tabular block truncate font-display text-figure leading-tight font-bold">{value}</span>
        <span className="tabular block truncate text-micro whitespace-pre text-dim">{label}</span>
      </span>
    </div>
  );
}

function Featured(props: { game: Game; selected: boolean; width: number; onOpen: (id: string) => void }) {
  const { game } = props;
  const console = useRift((s) => s.consoles.find((c) => c.shortName === game.console)?.name);
  const played = [
    game.playTime > 0 && `${playTime(game.playTime)} played`,
    game.playCount > 0 && plural(game.playCount, "session", "sessions"),
    lastPlayed(game.lastPlayed),
  ];
  return (
    <section>
      <SectionTitle title="Currently playing" note="" />
      <button
        onClick={() => play(game.id)}
        onContextMenu={(event) => (event.preventDefault(), props.onOpen(game.id))}
        className={`mt-9 flex w-460 max-w-full items-center gap-16 rounded-panel border bg-surface p-12 text-left transition-colors hover:border-accent hover:bg-surface-up ${
          props.selected ? "border-accent" : "border-stroke"
        }`}
      >
        <span className="w-112 shrink-0">
          <Poster game={game} width={props.width} />
        </span>
        <span className="min-w-0">
          <span className="line-clamp-2 font-display text-large font-bold">{game.title}</span>
          <span className="mt-5 block text-small text-mid">{console}</span>
          <span className="tabular mt-10 block text-micro text-dim">{played.filter(Boolean).join("  ·  ")}</span>
        </span>
      </button>
    </section>
  );
}
