import { system } from "./platform";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Making, Maturity, Offer, ProjectQuery, ProjectRow, ProjectSort, Scope, System } from "./bindings";
import { Menu, Picker, PillButton, RoundButton, type Choice } from "./controls";
import { MAKINGS, MATURITIES, METHODS, playProject, ProjectCover, SHORT_MAKINGS, standingOf, stars, useDownloads, useJob, useSearch } from "./Discover";
import { fitTiles, lastPlayed, plural } from "./format";
import { Icon } from "./icons";
import { isAccept, isCancel, moveFocus, useKeys } from "./keys";
import { ProgressLine } from "./marks";
import { CoverSignals, ordered, PreviewSwitch, RATED, SignalBar, signalsOf, usePreview, type Order } from "./Signals";
import { Selection } from "./Poster";
import { ALL_PROJECTS, toast, useProjects, useRift } from "./store";
import { Tiles, useSelected, type Layout } from "./Tiles";

const STEP = 120;
/** What Rust is asked for, and what is chosen from its answer here. */
export type Browse = ProjectQuery & { order: Order; recommended: boolean };
export const CATALOGUE: Browse = { ...ALL_PROJECTS, limit: STEP, order: "", recommended: false };

export const PROJECT_SORTS: { key: ProjectSort; label: string }[] = [
  { key: "popular", label: "Most GitHub stars" },
  { key: "updated", label: "Newest release" },
  { key: "title", label: "Title" },
  { key: "mine", label: "My games first" },
];
const ALL_SORTS: Choice[] = [{ key: "rated", label: RATED }, { key: "downloaded", label: "Most downloaded" }, ...PROJECT_SORTS];
const SCOPES: { key: Scope; label: string; tint: string }[] = [
  { key: "all", label: "All native games", tint: "text-dim" },
  { key: "library", label: "For my games", tint: "text-accent" },
  { key: "installed", label: "Installed", tint: "text-gold" },
  { key: "playable", label: "Ready to play", tint: "text-good" },
];
const labelled = <K extends string>(labels: Record<K, string>): Choice[] =>
  Object.entries<string>(labels).map(([key, label]) => ({ key, label }));
const OFFERS: Record<Offer, string> = {
  installable: "Rift can install it",
  guided: "Rift also sets it up",
  manual: "Only from its own page",
};
/** In the order the shoulder buttons walk them. */
export const CATALOGUE_MENUS = ["making", "system", "console", "maturity", "offer", "sort"] as const;
export type CatalogueMenu = (typeof CATALOGUE_MENUS)[number];

/** Every project Rift knows, whether you have its game or not. */
export function Catalogue(props: {
  query: Browse;
  onQuery: (change: Partial<Browse>) => void;
  menu: string;
  onMenu: (menu: CatalogueMenu | "") => void;
  rows: number;
  active: boolean;
  onOpen: (project: ProjectRow) => void;
}) {
  const { query, onQuery, menu, onMenu, onOpen } = props;
  const all = useRift((s) => s.projects);
  const preview = usePreview();
  const { order: by, recommended, ...asked } = query;
  // Rust knows neither samples nor these orders, so it is asked for everything.
  const here = by === "rated" || by === "downloaded" || recommended;
  const answer = useProjects(here ? { ...asked, limit: 0 } : asked);
  const found = useMemo(() => {
    if (!answer || !here) return answer;
    const all = ordered(recommended ? answer.items.filter((p) => signalsOf(p, preview).recommended) : answer.items, by, preview);
    return { ...answer, total: all.length, items: all.slice(0, query.limit) };
  }, [answer, here, by, recommended, preview, query.limit]);
  const [sheet, setSheet] = useState<ReactNode>(null);
  const [look, account] = useSearch("", setSheet);
  const items = useMemo(() => new Map(found?.items.map((p) => [p.id, p])), [found]);
  const order = found?.items.map((p) => p.id).join(" ");
  const ids = useMemo(() => (order ? order.split(" ") : []), [order]);
  const [selected, setSelected] = useSelected(ids);
  useDownloads(ids);
  const bar = useRef<HTMLDivElement>(null);
  const [onBar, setOnBar] = useState(false);
  const active = props.active && !sheet;

  // What had the focus can be gone without it having said so.
  useEffect(() => {
    if (onBar && !menu && document.activeElement === document.body) setOnBar(false);
  });
  useKeys(({ key, repeat }) => {
    const focused = document.activeElement;
    if (!(focused instanceof HTMLElement)) return false;
    if (key === "ArrowLeft" || key === "ArrowRight") moveFocus(bar.current, key === "ArrowRight" ? 1 : -1);
    else if (key === "ArrowDown" || (isCancel(key) && !repeat)) focused.blur();
    else if (isAccept(key) && !repeat) focused.click();
    else return key.startsWith("Arrow");
    return true;
  }, active && onBar);

  const open = useCallback((id: string) => items.get(id) && onOpen(items.get(id)!), [items, onOpen]);
  const act = (p: ProjectRow) => {
    if (p.standing !== "playable") return onOpen(p);
    playProject(p).then(
      (plays) => plays || onOpen(p),
      (why) => toast(String(why)),
    );
  };

  const pick = (name: CatalogueMenu, title: string, any: string, choices: Choice[]) => {
    const value = (name === "sort" && by) || (query[name] ?? "");
    return (
      <Picker
        name={title}
        label={choices.find((c) => c.key === value)?.label ?? any}
        highlighted={!!any && !!value}
        open={menu === name}
        onToggle={() => onMenu(menu === name ? "" : name)}
      >
        <Menu
          title={title}
          className="left-0 w-280"
          value={value}
          onClose={() => onMenu("")}
          choices={any ? [{ key: "", label: any }, ...choices] : choices}
          onPick={(key) => {
            if (name === "sort") onQuery(key === "rated" || key === "downloaded" ? { order: key } : { order: "", sort: key as ProjectSort });
            else onQuery({ [name]: key || (name === "console" ? "" : null) });
            onMenu("");
          }}
        />
      </Picker>
    );
  };
  const { sort, scope } = query;
  const updated = !by && sort === "updated";
  const plain = JSON.stringify({ ...query, limit: STEP }) === JSON.stringify({ ...CATALOGUE, sort, scope, order: by });
  const total = found?.total ?? 0;

  const layout = (width: number, height: number, unit: number): Layout => {
    const pad = 18 * unit;
    const gap = Math.round(18 * unit);
    const caption = 62 * unit;
    const wanted = (height / Math.max(1, props.rows - 1) - gap - caption) / 1.5;
    const { columns, tile } = fitTiles(width - 2 * pad, Math.max(104 * unit, wanted), gap);
    return { columns, tile, gap, rowHeight: Math.round(tile * 1.5 + caption) + gap, pad, top: Math.round(10 * unit) };
  };
  return (
    <>
      <div className="mt-4 flex h-58 shrink-0 items-center gap-14 px-18">
        <span className="grid size-46 shrink-0 place-items-center rounded-[30%] border border-text bg-linear-to-b from-[#262b33] to-[#1a1e25]">
          <Icon name="compass" className="size-28" />
        </span>
        <div className="min-w-0 flex-1">
          <h1 className="font-display text-title leading-tight font-bold tracking-[-0.017em]">Discover native games</h1>
          <div className="tabular mt-2 flex gap-10 truncate text-micro whitespace-pre text-dim">
            <span className="font-medium text-mid">Console games rebuilt to run on your PC, without an emulator</span>
            <span>·</span>
            <span className="font-medium text-accent">{plural(all.total, "native version", "native versions")}</span>
            <span>for {plural(all.games, "game", "games")} of yours</span>
            {all.searched > 0 && <span>refreshed {lastPlayed(all.searched).toLowerCase()}</span>}
          </div>
        </div>
        {all.searching && (
          <div className="w-240 shrink-0">
            <div className="tabular truncate text-right text-micro whitespace-pre text-mid">{all.searchText}</div>
            <ProgressLine value={all.searchProgress} className="mt-6" />
          </div>
        )}
        <PreviewSwitch />
        <PillButton onClick={look}>{all.searching ? "Stop refreshing" : "Refresh catalogue"}</PillButton>
        <RoundButton icon="settings" label="GitHub account" onClick={account} />
      </div>

      <div
        ref={bar}
        onFocus={() => setOnBar(true)}
        onBlur={() => setOnBar(false)}
        className="relative z-10 mt-10 flex shrink-0 flex-wrap items-center gap-8 px-18"
      >
        {SCOPES.map(({ key, label, tint }) => (
          <PillButton key={key} on={key === scope} onClick={() => onQuery({ scope: key })}>
            <span className="flex items-center gap-7">
              <span className={`size-8 rounded-full border border-current ${key === "all" ? "" : "bg-current"} ${tint}`} />
              {label}
              <span className="tabular text-micro text-dim">{recommended ? (key === scope ? total : "") : (found?.counts[key] ?? "")}</span>
            </span>
          </PillButton>
        ))}
        <span className="basis-full" />
        <SignalBar
          order={updated ? "updated" : by}
          onOrder={(next) => onQuery(next === "updated" ? { order: "", sort: "updated" } : { order: next, sort: updated ? "popular" : sort })}
          recommended={recommended}
          onRecommended={() => onQuery({ recommended: !recommended })}
          nativeOnly={query.system === system}
          onNative={() => onQuery({ system: query.system === system ? null : system })}
        />
        <span className="mx-2 h-22 w-1 bg-stroke" />
        {pick("making", "Kind", "Any kind", labelled<Making>(MAKINGS).map((c) => ({ ...c, detail: METHODS[c.key as Making] })))}
        {pick("system", "Runs on", "Any system", labelled<System>({ linux: "Linux", windows: "Windows" }))}
        {pick("console", "Console", "All consoles", (found?.consoles ?? []).map((c) => ({ key: c.id, label: c.name, count: c.count })))}
        {pick("maturity", "Maturity", "Any maturity", labelled<Maturity>(MATURITIES))}
        {pick("offer", "Installing", "Any setup", labelled<Offer>(OFFERS))}
        {pick("sort", "Sort by", "", ALL_SORTS)}
        {!plain && <PillButton onClick={() => onQuery({ ...CATALOGUE, sort, scope, order: by })}>Clear</PillButton>}
      </div>
      {all.error && <p className="mx-18 mt-10 whitespace-pre-line text-small text-bad">{all.error}</p>}

      {ids.length > 0 && (
        <Tiles
          key={JSON.stringify({ ...query, limit: 0 })}
          ids={ids}
          layout={layout}
          selected={selected}
          onSelect={setSelected}
          onOpen={open}
          active={active && !onBar}
          onEdge={(edge) => edge === "up" && (moveFocus(bar.current, 1), true)}
          onKey={(key, id) => key === "i" && (open(id), true)}
          onEnd={() => ids.length < total && ids.length >= query.limit && onQuery({ limit: query.limit + STEP })}
          className="mt-4 mb-12"
        >
          {(id, { width, selected, hoverable }) => {
            const p = items.get(id);
            return p && <ProjectTile order={by} project={p} width={width} selected={selected} hoverable={hoverable} onOpen={() => onOpen(p)} onAct={() => act(p)} />;
          }}
        </Tiles>
      )}
      {found && ids.length === 0 && (
        <div className="m-auto max-w-460 pb-60 text-center">
          <div className="text-large font-semibold">{all.total ? "Nothing here" : "No native games found yet"}</div>
          <p className="mt-8 leading-[1.35] text-mid">
            {!all.total
              ? "Native games run directly on your PC instead of in an emulator. Refresh the catalogue to look on GitHub for ports, decompilations and recompilations. Only general search words are sent, never the names of your games."
              : scope === "installed" || scope === "playable"
                ? "Native games you install from here show up in this list, and as a way to play on the game’s own page."
                : "No native game matches the search and filters."}
          </p>
        </div>
      )}
      {sheet}
    </>
  );
}

function ProjectTile(props: {
  order: Order;
  project: ProjectRow;
  width: number;
  selected: boolean;
  hoverable: boolean;
  onOpen: () => void;
  onAct: () => void;
}) {
  const { project: p, width, selected } = props;
  const signals = signalsOf(p, usePreview());
  const job = useJob(p.id);
  const busy = job && job.stage !== "idle";
  const { label, tint } = standingOf(p);
  const action = p.standing === "playable" ? "Play" : p.standing === "installed" ? "Set up" : p.refusal || p.standing === "otherCopy" ? "Details" : "Install";
  return (
    <div style={{ width }}>
      <div
        role="button"
        aria-label={p.title}
        onClick={props.onOpen}
        className={`group relative cursor-pointer rounded-[4.5%/3%] shadow-[0_4px_12px_#0006] transition-[scale] duration-200 ease-out ${selected ? "scale-103" : ""} ${props.hoverable ? "hover:scale-103" : ""}`}
      >
        <ProjectCover project={p} width={width} />
        {!busy && <CoverSignals signals={signals} order={props.order} />}
        {(busy || p.standing !== "discovered") && (
          <span className="absolute top-7 left-7 flex h-21 max-w-[calc(100%-var(--spacing)*14)] items-center gap-6 rounded-full bg-ground-deep/86 px-8 text-micro font-semibold">
            <span className={`size-7 shrink-0 rounded-full bg-current ${busy ? "text-accent" : job?.error ? "text-bad" : tint}`} />
            <span className="truncate">{busy ? job.text : job?.error ? "Failed" : p.update ? "Update available" : label}</span>
          </span>
        )}
        <button
          onClick={(event) => {
            event.stopPropagation();
            props.onAct();
          }}
          className={`absolute inset-x-8 bottom-8 h-30 rounded-button text-small font-semibold opacity-0 transition-opacity group-hover:opacity-100 ${
            action === "Details" ? "bg-ground-deep/86 text-text" : "bg-accent text-ground-deep"
          }`}
        >
          {action}
        </button>
        {busy && <ProgressLine value={job.progress} className="absolute inset-x-8 bottom-4" />}
        <Selection on={selected} />
      </div>
      <div className="mt-9 leading-[1.35]" title={p.about}>
        <div className={`truncate text-small font-semibold ${selected ? "text-text" : "text-mid"}`}>{p.title}</div>
        <div className="truncate text-micro whitespace-pre text-dim">{`${SHORT_MAKINGS[p.making]}  ·  ${MATURITIES[p.maturity]}`}</div>
        <div className="tabular truncate text-micro whitespace-pre text-dim">{[signals.rating !== null && stars(p), p.linux && p.windows ? "Lin + Win" : p.linux ? "Linux" : p.windows && "Windows"].filter(Boolean).join("  ·  ")}</div>
      </div>
    </div>
  );
}
