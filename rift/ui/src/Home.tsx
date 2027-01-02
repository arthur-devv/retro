import { useMemo, useRef, useState, type ReactNode, type Ref } from "react";
import type { Game, ProjectRow } from "./bindings";
import { MAKINGS, ProjectCover, Systems, useJob } from "./Discover";
import { hueOf, lastPlayed, playTime, plural } from "./format";
import { arrange, picks, STACKED } from "./arrange";
import { Icon, type IconName } from "./icons";
import * as ipc from "./ipc";
import { isAccept, useKeys } from "./keys";
import { ProgressLine } from "./marks";
import { system, systemName } from "./platform";
import { Card } from "./Poster";
import { useGlide } from "./scroll";
import { PreviewTag, RatingChip, RecommendedBadge, signalsOf, useKnown, useRatings } from "./Signals";
import { ALL_PROJECTS, everything, useNoGames, useProjects, useQuery, useRift } from "./store";
import { useSize } from "./Tiles";

const RECENT = { ...everything, played: true, sort: "lastPlayed", descending: true } as const;
const PLAYING = { ...everything, status: "playing", sort: "lastPlayed", descending: true } as const;
const ADDED = { ...everything, sort: "added", descending: true } as const;
/** What runs here, with the projects of your games first. */
const NATIVE = { ...ALL_PROJECTS, system, sort: "mine", limit: 120 } as const;

const play = (id: string) => void ipc.launch(id);

/** What to suggest from the catalogue on this computer. Ratings are asked for
    at most every few minutes, and nothing is asked of GitHub. */
function useNatives(count: number): ProjectRow[] | null {
  const known = useKnown();
  const found = useProjects(NATIVE);
  useRatings();
  return useMemo(() => found && picks(found.items, known, count), [found, known, count]);
}

export function Home(props: {
  active: boolean;
  coverSize: number;
  onOpen: (id: string) => void;
  onProject: (project: ProjectRow) => void;
  /** All of a shelf. */
  onPlayed: () => void;
  onAdded: () => void;
  onDiscover: () => void;
}) {
  const { active, onOpen, onProject } = props;
  const view = useRef<HTMLDivElement>(null);
  const { width, height, unit } = useSize(view);
  const glide = useGlide(view, () => (view.current?.clientHeight ?? 0) * 0.2);
  const games = useRift((s) => s.games);
  const none = useNoGames();
  const { beside, recent: first, added, cards } = arrange(width, height, unit, props.coverSize);
  const find = (ids: string[] | null, count: number) => (ids ?? []).slice(0, count).flatMap((id) => games.get(id) ?? []);
  const played = find(useQuery(RECENT), first.columns);
  const current = find(useQuery(PLAYING), 1)[0];
  // The game you are in the middle of is there, however long ago you played it.
  const recent = current && !played.includes(current) ? [...played.slice(0, first.columns - 1), current] : played;
  const newest = find(useQuery(ADDED), added.columns);
  const natives = useNatives(cards.columns);

  const random = () => {
    const all = [...games.keys()];
    const pick = all[Math.floor(Math.random() * all.length)];
    if (pick !== undefined) onOpen(pick);
  };

  // Rows of things to pick, in the order they are on screen.
  const rows: (() => void)[][] = [
    recent.length ? [...recent.map((g) => () => onOpen(g.id)), props.onPlayed] : [],
    games.size ? [random] : [],
    newest.length ? [...newest.map((g) => () => onOpen(g.id)), props.onAdded] : [],
    natives ? [...natives.map((p) => () => onProject(p)), props.onDiscover] : [],
  ];
  const places = useRef<(HTMLElement | null)[]>([]);
  const place = (row: number) => (element: HTMLElement | null) => void (places.current[row] = element);
  const [at, setAt] = useState<[number, number] | null>(null);
  const picked = (row: number, column: number) => active && at?.[0] === row && at[1] === column;
  const moveRow = (step: number) => {
    let next = (at?.[0] ?? (step > 0 ? -1 : rows.length)) + step;
    while (rows[next]?.length === 0) next += step;
    if (!rows[next]) return;
    setAt([next, Math.min(at?.[1] ?? 0, rows[next]!.length - 1)]);
    reveal(next);
  };
  /** Scroll as little as shows the whole row, its heading first. */
  const reveal = (row: number) => {
    const page = view.current;
    const shelf = places.current[row];
    if (!page || !shelf) return;
    const from = glide.target();
    const edge = 12 * unit;
    const top = shelf.getBoundingClientRect().top - page.getBoundingClientRect().top + page.scrollTop - edge;
    const end = top + shelf.offsetHeight + 2 * edge - page.clientHeight;
    const next = Math.min(top, Math.max(from, end));
    if (next !== from) glide.to(next);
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

  return (
    <div ref={view} className="scroll-hidden min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-18 pt-12">
      {width > 0 && (
        // What is left over goes between the rows.
        <div className="flex min-h-full flex-col justify-between gap-20 pb-16">
          <div className={`flex ${beside ? "gap-24" : "flex-col gap-20"}`}>
            <Shelf
              ref={place(0)}
              title="Continue playing"
              note={recent.length ? "Click to resume" : ""}
              gap={first.gap}
              onAll={recent.length ? props.onPlayed : undefined}
              allPicked={picked(0, recent.length)}
              className={recent.length ? "" : "flex-1"}
            >
              {recent.map((game, i) => (
                <GameTile key={game.id} game={game} width={first.tile} selected={picked(0, i)} onOpen={onOpen} />
              ))}
              {recent.length === 0 && (
                <div className="grid flex-1 place-content-center rounded-panel border border-dashed border-stroke px-20 text-center" style={{ height: first.tile * 1.5 }}>
                  {games.size ? (
                    <>
                      <div className="text-large font-semibold text-mid">Nothing played yet</div>
                      <div className="mt-6 text-dim">Launch something and it will be waiting here.</div>
                    </>
                  ) : (
                    <p className="whitespace-pre-line text-mid">{none}</p>
                  )}
                </div>
              )}
            </Shelf>
            {games.size > 0 && (
              // As high as the covers beside it, below the heading.
              <div
                ref={place(1)}
                className={`flex gap-14 ${beside ? "mt-42 min-w-340 flex-1 flex-col self-start" : ""} ${recent.length || !beside ? "" : "max-w-380"}`}
                style={{ height: !beside ? STACKED * unit : first.tile * 1.5 >= 236 * unit ? first.tile * 1.5 : undefined }}
              >
                <Stats games={[...games.values()]} />
                <Surprise picked={picked(1, 0)} onClick={random} />
              </div>
            )}
          </div>

          {newest.length > 0 && (
            <Shelf ref={place(2)} title="Recently added" note="Newest first" gap={added.gap} onAll={props.onAdded} allPicked={picked(2, newest.length)}>
              {newest.map((game, i) => (
                <div key={game.id} title={game.title} style={{ width: added.tile }}>
                  <Card game={game} width={added.tile} selected={picked(2, i)} clickPlays tellsNative onPlay={play} onOpen={onOpen} />
                </div>
              ))}
            </Shelf>
          )}
          {natives && (
            <NativeShelf
              ref={place(3)}
              projects={natives}
              cards={cards}
              unit={unit}
              picked={at?.[0] === 3 && active ? at[1] : null}
              onOpen={onProject}
              onAll={props.onDiscover}
            />
          )}
        </div>
      )}
    </div>
  );
}

function Surprise({ picked, onClick }: { picked: boolean; onClick: () => void }) {
  return (
    <button
      onClick={onClick}
      className={`group relative flex min-h-56 flex-1 items-center overflow-hidden rounded-panel border bg-linear-to-r px-18 text-left transition duration-200 active:scale-[0.985] ${
        picked
          ? "border-accent from-[#3a4f9c] to-[#6a49b0] ring-1 ring-accent"
          : "border-white/12 from-[#2c3c74] to-[#4b3683] hover:from-[#3a4f9c] hover:to-[#6a49b0]"
      }`}
    >
      <span>
        <span className="block font-display text-large leading-tight font-bold text-white">Surprise me</span>
        <span className="mt-3 block text-small text-white/75">Open a random game</span>
      </span>
      <Icon
        name="dice"
        className="absolute right-16 size-[min(72%,calc(var(--spacing)*84))] w-auto -rotate-8 text-white opacity-20 transition duration-300 group-hover:rotate-14 group-hover:opacity-34"
      />
    </button>
  );
}

/** What can be played before there are any games. The arrow keys give its cards the focus. */
export function NativeGames(props: { onOpen: (project: ProjectRow) => void; onAll: () => void }) {
  const view = useRef<HTMLDivElement>(null);
  const { width, unit } = useSize(view);
  const { cards } = arrange(width, innerHeight, unit, 2);
  const projects = useNatives(cards.columns);
  return (
    <div ref={view} className="shrink-0 px-18">
      {width > 0 && !!projects?.length && (
        <div className="animate-fade pb-24">
          <NativeShelf projects={projects} cards={cards} unit={unit} picked={null} nav onOpen={props.onOpen} onAll={props.onAll} />
        </div>
      )}
    </div>
  );
}

type Cards = ReturnType<typeof arrange>["cards"];

function NativeShelf(props: {
  ref?: Ref<HTMLElement>;
  projects: ProjectRow[];
  cards: Cards;
  unit: number;
  picked: number | null;
  nav?: boolean;
  onOpen: (project: ProjectRow) => void;
  onAll: () => void;
}) {
  const { projects, cards, unit, onOpen, nav } = props;
  return (
    <Shelf
      ref={props.ref}
      title="Discover native games"
      note={`They run on ${systemName} without an emulator`}
      extra={<PreviewTag />}
      gap={cards.gap}
      onAll={props.onAll}
      allPicked={props.picked === projects.length}
      nav={nav}
    >
      {projects.map((p, i) => (
        <NativeCard key={p.id} project={p} cards={cards} unit={unit} selected={props.picked === i} nav={nav} onOpen={() => onOpen(p)} />
      ))}
      {projects.length === 0 && (
        <p className="grid flex-1 place-content-center rounded-panel border border-dashed border-stroke px-20 text-center text-mid" style={{ height: cards.height }}>
          Rift’s list of native games shows up here once it has been fetched.
        </p>
      )}
    </Shelf>
  );
}

/** A project with its cover, what it is and what speaks for it. */
function NativeCard(props: { project: ProjectRow; cards: Cards; unit: number; selected: boolean; nav?: boolean; onOpen: () => void }) {
  const { project: p, cards, unit, selected } = props;
  const signals = signalsOf(p, useKnown());
  const job = useJob(p.id);
  const busy = job && job.stage !== "idle";
  const cover = ((cards.height - 20 * unit) * 2) / 3;
  const hue = hueOf(p.title);
  const game = p.games[0]?.title ?? p.plays;
  return (
    <button
      data-nav={props.nav || undefined}
      onClick={props.onOpen}
      className={`group relative flex items-center gap-14 rounded-panel border p-10 text-left shadow-[0_4px_12px_#0006] transition duration-200 ease-out hover:z-2 hover:scale-[1.015] hover:border-white/24 hover:brightness-112 ${
        selected ? "z-2 scale-[1.015] border-accent ring-1 ring-accent brightness-112" : "border-white/9"
      }`}
      style={{ width: cards.tile, height: cards.height, background: `linear-gradient(120deg, oklch(0.36 0.075 ${hue}), oklch(0.25 0.045 ${hue + 20}))` }}
    >
      <span className="block shrink-0" style={{ width: cover }}>
        <ProjectCover project={p} width={cover} />
      </span>
      <span className="flex h-full min-w-0 flex-1 flex-col py-2 leading-[1.35]">
        <span className="truncate text-medium font-semibold">{p.title}</span>
        <span className="truncate text-small whitespace-pre text-white/72">{[MAKINGS[p.making], game !== p.title && game].filter(Boolean).join("  ·  ")}</span>
        {p.about && cards.height >= 128 * unit && <span className="mt-5 line-clamp-2 text-small text-white/58">{p.about}</span>}
        <span className="mt-auto flex h-21 items-center gap-7">
          {busy ? (
            <span className="min-w-0 flex-1 text-micro text-white/72">
              <span className="block truncate">{job.text}</span>
              <ProgressLine value={job.progress} className="mt-3" />
            </span>
          ) : (
            <>
              <RecommendedBadge why={signals.recommended} />
              <RatingChip signals={signals} />
            </>
          )}
          <span className="ml-auto">
            <Systems project={p} />
          </span>
        </span>
      </span>
    </button>
  );
}

function Shelf(props: {
  ref?: Ref<HTMLElement>;
  title: string;
  note: string;
  extra?: ReactNode;
  gap: number;
  /** Shows all of them. Without it there are none. */
  onAll?: () => void;
  allPicked: boolean;
  nav?: boolean;
  className?: string;
  children: ReactNode;
}) {
  return (
    <section ref={props.ref} aria-label={props.title} className={`min-w-0 ${props.className ?? ""}`}>
      <header className="flex h-32 items-center gap-10">
        <Heading title={props.title} note={props.note} />
        {props.extra}
        {props.onAll && (
          <button
            data-nav={props.nav || undefined}
            onClick={props.onAll}
            aria-label={`View all: ${props.title}`}
            className={`group/all -mr-6 ml-auto flex h-28 shrink-0 items-center gap-4 rounded-button border pr-8 pl-12 text-small font-semibold transition-colors duration-150 hover:bg-surface-up hover:text-text ${
              props.allPicked ? "border-accent bg-surface-up text-text" : "border-transparent text-accent"
            }`}
          >
            View all
            <Icon name="next" className="size-14 transition-[translate] duration-200 group-hover/all:translate-x-2" />
          </button>
        )}
      </header>
      <div className="mt-10 flex" style={{ gap: props.gap }}>
        {props.children}
      </div>
    </section>
  );
}

function Heading({ title, note }: { title: string; note?: string }) {
  return (
    <h2 className="flex min-w-0 items-baseline gap-10">
      <span className="shrink-0 font-display text-[calc(var(--spacing)*22)] leading-tight font-bold tracking-[-0.014em]">{title}</span>
      {note && <span className="truncate text-small text-dim">{note}</span>}
    </h2>
  );
}

/** A cover with what it is below it. */
function GameTile({ game, width, selected, onOpen }: { game: Game; width: number; selected: boolean; onOpen: (id: string) => void }) {
  const note = [lastPlayed(game.lastPlayed), playTime(game.playTime)].filter(Boolean).join("  ·  ");
  const kind = game.own ? "Runs on this computer" : game.native ? "Has a native version" : "Runs in an emulator";
  const native = game.own || game.native;
  return (
    <div style={{ width }}>
      <Card game={game} width={width} selected={selected} clickPlays onPlay={play} onOpen={onOpen} />
      <div className="mt-8 h-36 leading-[1.35]">
        <div title={game.title} className={`truncate text-body font-semibold transition-colors ${selected ? "text-text" : "text-mid"}`}>
          {game.title}
        </div>
        <div className="mt-2 flex items-center gap-8 text-small text-dim">
          <span className="tabular min-w-0 flex-1 truncate whitespace-pre">{note}</span>
          <span role="img" aria-label={kind} title={kind} className={`flex shrink-0 items-center gap-4 text-micro font-semibold ${native ? "text-accent" : "opacity-70"}`}>
            <Icon name={native ? "monitor" : "games"} className="size-14" />
            {native && width >= 150 && "Native"}
          </span>
        </div>
      </div>
    </div>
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

function Stats({ games }: { games: Game[] }) {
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
    <div className="flex min-w-0 flex-[1.8] flex-col justify-between gap-12 rounded-panel border border-stroke bg-surface p-16">
      <div className="grid flex-1 grid-cols-[auto_auto] content-evenly gap-x-10 gap-y-12">
        <Figure icon="games" tint="bg-accent/14 text-accent" value={String(games.length)} label={`Games · ${plural(consoles, "console", "consoles")}`} />
        <Figure icon="clock" tint="bg-gold/14 text-gold" value={total >= 360_000 ? `${Math.round(total / 3600)} h` : playTime(total) || "—"} label="Play time" />
        <Figure icon="flag" tint="bg-good/14 text-good" value={String(beaten)} label="Beaten" />
        <Figure icon="trophy" tint="bg-purple/14 text-purple" value={String(mastered)} label="Mastered" />
      </div>
      <div>
        <div className="flex items-baseline justify-between">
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
        {blocked > 0 && <div className="tabular mt-8 text-micro text-dim">{plural(blocked, "game", "games")} can’t launch</div>}
      </div>
    </div>
  );
}

function Figure({ icon, tint, value, label }: { icon: IconName; tint: string; value: string; label: string }) {
  return (
    <div className="flex min-w-0 items-center gap-10">
      <span className={`grid size-34 shrink-0 place-items-center rounded-[calc(var(--spacing)*11)] ${tint}`}>
        <Icon name={icon} className="size-18" />
      </span>
      <span className="min-w-0">
        <span className="tabular block truncate font-display text-large leading-tight font-bold">{value}</span>
        <span className="tabular block truncate text-micro whitespace-pre text-dim">{label}</span>
      </span>
    </div>
  );
}
