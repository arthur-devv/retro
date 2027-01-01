import { useEffect, useMemo, useRef, useState } from "react";
import type { Decision, Release, ReleaseChoice, ReleaseQuery, ReleaseSort } from "./bindings";
import { Menu, PageHeader, Picker, PillButton, Sheet } from "./controls";
import { fitTiles, plural } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { useHints } from "./Hints";
import { isAccept, isCancel, moveFocus, useKeys } from "./keys";
import { Cover, Selection } from "./Poster";
import { useCollections, useReleases } from "./store";
import { useTyping } from "./typing";
import { Tiles, useSelected, type Edge, type Layout } from "./Tiles";

const page = "absolute inset-0 z-20 flex flex-col bg-ground pb-10";

function Progress({ owned, total, className = "" }: { owned: number; total: number; className?: string }) {
  const part = total ? owned / total : 0;
  return (
    <div className={`overflow-hidden rounded-full bg-surface-press ${className}`}>
      <div
        className={`h-full rounded-full transition-[width] duration-300 ease-out ${part === 1 ? "bg-good" : "bg-accent"}`}
        style={{ width: `${100 * part}%` }}
      />
    </div>
  );
}

/** Every series the catalogue knows, and how far through each you are. */
export function CollectionsPage(props: {
  active: boolean;
  selected: string | null;
  onSelect: (series: string) => void;
  onOpen: (series: string) => void;
  onClose: () => void;
}) {
  const { onOpen, onClose } = props;
  const all = useCollections();
  const names = useMemo(() => all?.series.map((s) => s.name) ?? [], [all]);
  const releases = useMemo(() => new Map(all?.releases.map((r) => [r.id, r])), [all]);
  useKeys(({ key, repeat }) => isCancel(key) && (repeat || onClose(), true), props.active);

  const layout = (width: number, _: number, unit: number): Layout => {
    const gap = Math.round(12 * unit);
    const pad = 20 * unit;
    const columns = Math.max(1, Math.floor((width - 2 * pad + gap) / (330 * unit)));
    const tile = Math.floor((width - 2 * pad + gap) / columns) - gap;
    return { columns, tile, gap, rowHeight: Math.round(162 * unit), pad, top: Math.round(14 * unit) };
  };
  return (
    <div className={page}>
      <div className="px-20">
        <PageHeader
          title="Collections"
          facts={
            all?.loaded
              ? [plural(all.series.length, "series", "series"), `${all.owned} of ${all.total} collected`, all.built && `catalogue built ${all.built}`]
              : [all ? "No catalogue yet" : ""]
          }
          onClose={onClose}
        />
      </div>
      {all && !all.loaded && (
        <p className="m-auto max-w-560 px-20 pb-60 text-center text-dim">
          Place a catalogue.json beside your library configuration or export, then refresh.
        </p>
      )}
      {all?.loaded && (
        <Tiles ids={names} layout={layout} selected={props.selected} onSelect={props.onSelect} onOpen={onOpen} active={props.active}>
          {(name, { width, selected }) => {
            const series = all.series.find((s) => s.name === name)!;
            const cover = releases.get(series.cover);
            const percent = series.total ? Math.round((100 * series.owned) / series.total) : 0;
            return (
              <button
                onClick={() => onOpen(name)}
                className={`relative flex h-150 items-center gap-16 rounded-panel border bg-surface p-12 text-left transition-colors hover:bg-surface-up ${selected ? "border-accent" : "border-stroke"}`}
                style={{ width }}
              >
                <span className="w-84 shrink-0">
                  <Cover kind="release" id={series.cover} version={cover?.cover ?? ""} title={name} note="" width={90} />
                </span>
                <span className="flex min-w-0 flex-1 flex-col gap-6">
                  <span className="truncate pr-34 font-display text-medium font-bold">{name}</span>
                  <span className="tabular flex gap-7 text-small text-dim">
                    <span className={`font-semibold ${series.owned > 0 ? "text-good" : "text-mid"}`}>
                      {series.owned} / {series.total}
                    </span>
                    {series.total - series.owned} missing
                  </span>
                  <Progress owned={series.owned} total={series.total} className="h-5" />
                </span>
                <span className={`tabular absolute top-11 right-12 text-micro font-bold ${percent === 100 ? "text-good" : "text-dim"}`}>
                  {percent}%
                </span>
              </button>
            );
          }}
        </Tiles>
      )}
    </div>
  );
}

/** One series, in the order it came out. */
export function SeriesPage(props: { name: string; active: boolean; rows: number; onOpen: (game: string) => void; onClose: () => void }) {
  const all = useCollections();
  const ids = useMemo(() => all?.releases.filter((r) => r.series === props.name).map((r) => r.id) ?? [], [all, props.name]);
  const series = all?.series.find((s) => s.name === props.name);
  const [asking, setAsking] = useState(false);
  const { onClose } = props;
  useKeys(({ key, repeat }) => isCancel(key) && (repeat || onClose(), true), props.active && !asking);
  useHints([["Enter", "Open"], ["f", "Wishlist"], ["Escape", "Back"]], props.active);
  // A refresh can take the series away.
  useEffect(() => {
    if (all && !series) onClose();
  }, [all, series, onClose]);
  if (!series) return null;
  return (
    <div className={page}>
      <div className="px-20">
        <PageHeader
          back="Collections"
          title={props.name}
          facts={[
            `${series.owned} of ${series.total} collected`,
            `${series.total - series.owned} missing`,
            series.firstYear > 0 && `since ${series.firstYear}`,
          ]}
          onClose={onClose}
        />
        <Progress owned={series.owned} total={series.total} className="mt-12 h-6" />
      </div>
      <ReleaseGrid ids={ids} rows={props.rows} active={props.active} onOpen={props.onOpen} onAsking={setAsking} />
    </div>
  );
}

const SORTS: { key: ReleaseSort; label: string }[] = [
  { key: "year", label: "Release year" },
  { key: "title", label: "Title" },
  { key: "console", label: "Console" },
];
const MISSING: ReleaseQuery = {
  search: "",
  series: "",
  console: "",
  decade: "",
  have: "missing",
  extras: false,
  sort: "year",
  descending: false,
};

/** What you have not collected, from the series you are collecting. */
export function MissingPage(props: { active: boolean; rows: number; onOpen: (game: string) => void; onClose: () => void }) {
  const { active, onClose } = props;
  const all = useCollections();
  const [query, setQuery] = useState(MISSING);
  const found = useReleases(query);
  const [menu, setMenu] = useState("");
  const [asking, setAsking] = useState(false);
  const [onBar, setOnBar] = useState(false);
  const bar = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const change = (next: Partial<ReleaseQuery>) => setQuery((old) => ({ ...old, ...next }));
  const toBar = () => {
    moveFocus(bar.current, 1);
    return true;
  };
  const toGrid = () => (document.activeElement as HTMLElement | null)?.blur();
  const closeMenu = () => {
    setMenu("");
    bar.current?.querySelector<HTMLElement>(`[data-picker=${menu}] button`)?.focus();
  };
  // What had the focus can be gone without it having said so.
  useEffect(() => {
    if (onBar && !menu && document.activeElement === document.body) setOnBar(false);
  });

  useKeys(({ key, repeat }) => {
    const focused = document.activeElement;
    if (onBar && focused instanceof HTMLElement) {
      if (key === "ArrowLeft" || key === "ArrowRight") moveFocus(bar.current, key === "ArrowRight" ? 1 : -1);
      else if (key === "ArrowDown" || (isCancel(key) && !repeat)) toGrid();
      else if (isAccept(key) && !repeat) focused.click();
      return true;
    }
    if (repeat) return false;
    if (isCancel(key)) onClose();
    else if (key === "/") field.current?.focus();
    else if (key === "t") toBar();
    else if (key === "s") {
      const next = SORTS[(SORTS.findIndex((s) => s.key === query.sort) + 1) % SORTS.length]!;
      change({ sort: next.key, descending: false });
    } else return false;
    return true;
  }, active && !menu && !asking);
  useHints([["Enter", "Open"], ["f", "Wishlist"], ["s", "Sort"], ["t", "Filters"], [["h", "/"], "Search"], ["Escape", "Back"]], active);

  useTyping({ label: "Search missing games", text: query.search, onText: (search) => change({ search }), onOpen: () => setMenu("") }, active && !asking);

  const pick = (name: "console" | "series" | "decade", title: string, any: string, choices: ReleaseChoice[]) => {
    const value = query[name];
    return (
      <div data-picker={name}>
      <Picker
        name={title}
        label={choices.find((c) => c.value === value)?.label ?? (value || title)}
        highlighted={!!value}
        open={menu === name}
        onToggle={() => setMenu(menu === name ? "" : name)}
      >
        <Menu
          title={title}
          className="left-0 w-280"
          value={value}
          onClose={closeMenu}
          choices={[{ key: "", label: any }, ...choices.map((c) => ({ key: c.value, label: c.label, count: c.count }))]}
          onPick={(key) => {
            change({ [name]: key });
            closeMenu();
          }}
        />
      </Picker>
      </div>
    );
  };
  const wishing = query.have === "wishlist";
  const sort = SORTS.find((s) => s.key === query.sort)!;
  const changed = JSON.stringify({ ...query, sort: "", descending: "" }) !== JSON.stringify({ ...MISSING, sort: "", descending: "" });
  return (
    <div className={page}>
      <div className="px-20">
        <PageHeader
          title="Missing Games"
          facts={all?.loaded ? [wishing ? `${found?.ids.length ?? 0} shown` : `${found?.ids.length ?? 0} of ${all.total - all.owned} missing shown`, `${all.wishlisted} on your wishlist`] : []}
          onClose={onClose}
        />
        <div
          ref={bar}
          onFocus={(event) => setOnBar(event.target !== field.current)}
          onBlur={() => setOnBar(false)}
          className="relative z-10 mt-12 flex flex-wrap items-center gap-8"
        >
          <label className="flex h-38 w-230 items-center gap-8 rounded-full border border-stroke bg-surface-soft px-13 text-dim focus-within:border-accent">
            <Icon name="search" className="size-16" />
            <input
              ref={field}
              value={query.search}
              placeholder="Search missing games"
              aria-label="Search missing games"
              spellCheck={false}
              onChange={(event) => change({ search: event.target.value })}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.currentTarget.blur();
                if (event.key === "Escape" && query.search) {
                  event.preventDefault();
                  change({ search: "" });
                }
              }}
              className="min-w-0 flex-1 bg-transparent text-text placeholder:text-dim"
            />
          </label>
          {pick("console", "Console", "All consoles", found?.consoles ?? [])}
          {pick("series", "Franchise", "All franchises", found?.series ?? [])}
          {pick("decade", "Decade", "Any decade", found?.decades ?? [])}
          <PillButton on={wishing} onClick={() => change({ have: wishing ? "missing" : "wishlist" })}>
            Wishlist
          </PillButton>
          <PillButton on={query.extras} onClick={() => change({ extras: !query.extras })}>
            Ports & extras
          </PillButton>
          <div data-picker="sort">
          <Picker name="Order" label={`${sort.label} ${query.descending ? "↓" : "↑"}`} highlighted={false} open={menu === "sort"} onToggle={() => setMenu(menu === "sort" ? "" : "sort")}>
            <Menu
              title="Order"
              className="left-0 w-242"
              value={query.sort}
              onClose={closeMenu}
              choices={[...SORTS.map((s) => ({ key: s.key, label: s.label })), { key: "reverse", label: "Reverse the order" }]}
              onPick={(key) => {
                change(key === "reverse" ? { descending: !query.descending } : { sort: key as ReleaseSort, descending: false });
                closeMenu();
              }}
            />
          </Picker>
          </div>
          {changed && <PillButton onClick={() => (setQuery({ ...MISSING, sort: query.sort, descending: query.descending }), toGrid())}>Clear</PillButton>}
        </div>
      </div>
      {found && found.ids.length > 0 && (
        <ReleaseGrid
          key={JSON.stringify(query)}
          ids={found.ids}
          rows={props.rows}
          active={active && !menu && !onBar}
          onOpen={props.onOpen}
          onAsking={setAsking}
          onEdge={(edge) => edge === "up" && toBar()}
          showSeries
        />
      )}
      {found?.ids.length === 0 && all && (
        <p className="m-auto pb-60 text-dim">
          {!all.loaded ? "No catalogue yet." : wishing && !all.wishlisted ? "Nothing on your wishlist. Press F on a game, or its star, to add it." : "Nothing here."}
        </p>
      )}
    </div>
  );
}

/** Releases as covers. One you own opens its game; about another you decide. */
function ReleaseGrid(props: {
  ids: string[];
  rows: number;
  active: boolean;
  onOpen: (game: string) => void;
  onAsking: (asking: boolean) => void;
  onEdge?: (edge: Edge) => boolean;
  showSeries?: boolean;
}) {
  const { ids, rows, onOpen, onAsking } = props;
  const all = useCollections();
  const releases = useMemo(() => new Map(all?.releases.map((r) => [r.id, r])), [all]);
  const [selected, setSelected] = useSelected(ids);
  const [asked, setAsked] = useState<string | null>(null);
  const release = asked === null ? undefined : releases.get(asked);
  const ask = (id: string | null) => {
    setAsked(id);
    onAsking(id !== null);
  };
  const open = (id: string) => {
    const game = releases.get(id)?.game;
    if (game) onOpen(game);
    else ask(id);
  };
  const wish = (id: string) => ipc.decide(id, { wishlist: !releases.get(id)?.wishlisted });

  const layout = (width: number, height: number, unit: number): Layout => {
    const pad = 20 * unit;
    const gap = Math.round(18 * unit);
    const caption = 24 * unit;
    const wanted = (height / rows - gap - caption) / 1.5;
    const { columns, tile } = fitTiles(width - 2 * pad, Math.max(60 * unit, wanted), gap);
    return { columns, tile, gap, rowHeight: Math.round(tile * 1.5 + caption) + gap, pad, top: Math.round(14 * unit) };
  };
  return (
    <>
      <Tiles
        ids={ids}
        layout={layout}
        selected={selected}
        onSelect={setSelected}
        onOpen={open}
        active={props.active && !release}
        onEdge={props.onEdge}
        onKey={(key, id) => {
          if (key === "f") wish(id);
          else if (key === "i") ask(id);
          else return false;
          return true;
        }}
      >
        {(id, { width, selected, hoverable }) => {
          const release = releases.get(id);
          return (
            release && (
              <ReleaseTile
                release={release}
                width={width}
                selected={selected}
                hoverable={hoverable}
                showSeries={props.showSeries ?? false}
                onOpen={() => open(id)}
                onAsk={() => ask(id)}
                onWish={() => wish(id)}
              />
            )
          );
        }}
      </Tiles>
      {release && <Decisions release={release} onClose={() => ask(null)} />}
    </>
  );
}

const KINDS: Record<string, string> = { rerelease: "port", compilation: "compilation", extra: "not a game" };
const about = (r: Release, series: boolean) =>
  [KINDS[r.kind], r.year > 0 && String(r.year), r.platform, series && r.series].filter(Boolean).join("  ·  ");

function ReleaseTile(props: {
  release: Release;
  width: number;
  selected: boolean;
  hoverable: boolean;
  showSeries: boolean;
  onOpen: () => void;
  onAsk: () => void;
  onWish: () => void;
}) {
  const { release: r, width, selected } = props;
  const lift = props.hoverable ? "hover:scale-103" : "";
  return (
    <div style={{ width }}>
      <div
        role="button"
        aria-label={r.name}
        onClick={props.onOpen}
        onContextMenu={(event) => {
          event.preventDefault();
          props.onAsk();
        }}
        className={`group relative cursor-pointer rounded-[4.5%/3%] transition-[scale] duration-200 ease-out ${selected ? "scale-103" : ""} ${lift}`}
      >
        <Cover kind="release" id={r.id} version={r.cover} title={r.name} note={r.platform} width={width} dimmed={!r.owned} />
        {r.owned && (
          <span title={r.ownedByHand ? "You marked it as owned" : undefined} className="absolute top-6 right-6 grid size-19 place-items-center rounded-full bg-good text-ground-deep">
            <Icon name="check" className="size-13" />
          </span>
        )}
        {(!r.owned || r.wishlisted) && (
          <button
            aria-label={r.wishlisted ? "Off the wishlist" : "Add to wishlist"}
            aria-pressed={r.wishlisted}
            onClick={(event) => {
              event.stopPropagation();
              props.onWish();
            }}
            className={`absolute top-6 left-6 grid size-24 place-items-center rounded-full transition-opacity ${
              r.wishlisted ? "bg-gold text-ground-deep" : `bg-ground-deep/72 hover:text-gold ${selected ? "" : "opacity-0 group-hover:opacity-100"}`
            }`}
          >
            <Icon name="starred" className="size-14" />
          </button>
        )}
        <Selection on={selected} />
      </div>
      <div title={`${r.name}  ·  ${about(r, true)}`} className={`tabular mt-9 truncate text-micro whitespace-pre ${selected ? "text-text" : "text-dim"}`}>{about(r, props.showSeries)}</div>
    </div>
  );
}

/** What only you can say about a release. */
function Decisions({ release: r, onClose }: { release: Release; onClose: () => void }) {
  const decide = (decision: Decision) => {
    ipc.decide(r.id, decision);
    onClose();
  };
  return (
    <Sheet
      title={r.name}
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={() => decide({ wishlist: !r.wishlisted })}>
            {r.wishlisted ? "Off the wishlist" : "Add to wishlist"}
          </PillButton>
          {r.ownedByHand ? (
            <PillButton onClick={() => decide({ owned: null })}>Not owned after all</PillButton>
          ) : r.owned ? (
            <PillButton onClick={() => decide({ owned: false })}>This match is wrong</PillButton>
          ) : (
            <PillButton onClick={() => decide({ owned: true })}>I own this</PillButton>
          )}
          <PillButton onClick={() => decide({ counts: !r.counts })}>{r.counts ? "Does not count" : "Counts again"}</PillButton>
          <PillButton onClick={onClose}>Close</PillButton>
        </>
      }
    >
      <p className="tabular whitespace-pre-wrap">{about(r, true)}</p>
      <p className="mt-10">
        {r.ownedByHand
          ? "You marked it as owned."
          : r.owned
            ? "It was found in your library."
            : "It was not found in your library."}
        {!r.counts && " It does not count towards completing the series."}
      </p>
    </Sheet>
  );
}
