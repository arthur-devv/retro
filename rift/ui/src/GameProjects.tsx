// Every native version of one game: to search, narrow down, compare and install.
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Making, ProjectRow } from "./bindings";
import { nativeWays, ranked, status } from "./choices";
import { Dropdown, PillButton, Sheet } from "./controls";
import { Details, MAKINGS, MATURITIES, State, SystemColumn, systems, useDownloads, useJob, useSearch } from "./Discover";
import { ago, plural } from "./format";
import { setByKeys } from "./hands";
import { Icon } from "./icons";
import { useKeys } from "./keys";
import { ProgressLine, ProjectMark } from "./marks";
import { CommunityColumn, communityView, countText, DownloadCount, PreviewTag, signalsOf, SORTS, useKnown, valueOf, type Order } from "./Signals";
import { SplitPage, SplitRow } from "./Split";
import { ALL_PROJECTS, useDetails, useGame, useProjects, useRift } from "./store";

/** How many rows to add when the end of the list comes near. */
const STEP = 60;
/** How many fit beside each other. */
const MOST = 3;

const SYSTEMS = [{ key: "", label: "Any system" }, { key: "linux", label: "Linux" }, { key: "windows", label: "Windows" }] as const;
const KINDS = [{ key: "", label: "Any kind" }, ...Object.entries(MAKINGS).map(([key, label]) => ({ key: key as Making, label }))];
const STATES = [{ key: "", label: "Any status" }, { key: "installed", label: "Installed" }, { key: "available", label: "Can be installed" }] as const;
const REVIEWS = [{ key: "", label: "Any rating" }, { key: "great", label: "Plays great" }, { key: "reviewed", label: "Has reviews" }] as const;

type Key<T extends readonly { key: string }[]> = T[number]["key"];
interface Filter {
  text: string;
  order: Order;
  system: Key<typeof SYSTEMS>;
  kind: "" | Making;
  state: Key<typeof STATES>;
  review: Key<typeof REVIEWS>;
}
const NONE = { text: "", system: "", kind: "", state: "", review: "" } as const;

export function GameProjectsPage(props: { game: string; order: Order; onPort: (port: string) => void; onClose: () => void; onStop: () => void }) {
  const all = useRift((s) => s.projects);
  const game = useGame(props.game);
  const found = useProjects(useMemo(() => ({ ...ALL_PROJECTS, game: props.game }), [props.game]));
  const [details] = useDetails(props.game);
  const known = useKnown();
  const [filter, setFilter] = useState<Filter>({ ...NONE, order: props.order });
  const [id, setId] = useState("");
  const [limit, setLimit] = useState(STEP);
  const [compared, setCompared] = useState<string[]>([]);
  const [comparing, setComparing] = useState(false);
  const [sheet, setSheet] = useState<ReactNode>(null);
  const [look, account] = useSearch(props.game, setSheet);
  const search = useRef<HTMLInputElement>(null);

  // Another list starts at its top.
  const change = (next: Partial<Filter>) => {
    setFilter({ ...filter, ...next });
    setId("");
    setLimit(STEP);
  };
  const projects = found?.items;
  // A project keeps the rank it has among all of them.
  const ranks = useMemo(() => ranked(nativeWays(projects ?? [], [], details?.options ?? []).filter((w) => w.project), valueOf(filter.order, known, props.game)), [projects, details, filter.order, known, props.game]);
  const items = useMemo(() => {
    const words = filter.text.toLowerCase().split(/\s+/).filter(Boolean);
    return ranks.filter(({ way }) => {
      const p = way.project!;
      const said = filter.review && communityView(signalsOf(p, known, props.game));
      const text = `${p.title} ${p.owner} ${p.about}`.toLowerCase();
      return (
        words.every((w) => text.includes(w)) &&
        (!filter.system || p[filter.system]) &&
        (!filter.kind || p.making === filter.kind) &&
        (!filter.state || (filter.state === "installed" ? p.installed : !p.installed && !p.refusal && p.standing !== "otherCopy")) &&
        (!filter.review || (!!said && (filter.review === "reviewed" || said.verdict === "great")))
      );
    });
  }, [ranks, filter, known, props.game]);
  const current = (items.find(({ way }) => way.key === id) ?? items[0])?.way.project;
  const narrowed = Object.entries(NONE).some(([key, none]) => filter[key as keyof typeof NONE] !== none);
  useDownloads(items.slice(0, 10).map(({ way }) => way.key));

  useKeys(({ key }) => {
    if (key !== "/" || sheet || comparing) return false;
    search.current?.focus();
    return true;
  });
  const both = compared.flatMap((key) => projects?.find((p) => p.id === key) ?? []);
  const picked = !!current && compared.includes(current.id);
  return (
    <>
      <SplitPage
        title={`Native projects for ${game?.title ?? ""}`}
        facts={[
          all.searching ? all.searchText : narrowed ? `${items.length} of ${plural(found?.total ?? 0, "project", "projects")}` : plural(found?.total ?? 0, "project", "projects"),
        ]}
        tools={
          <>
            <label className="flex h-32 w-240 items-center gap-8 rounded-button border border-stroke bg-surface-soft px-11 text-mid focus-within:border-accent">
              <Icon name="search" className="size-15" />
              <input
                ref={search}
                data-nav
                aria-label="Search projects"
                placeholder="Search name or author"
                maxLength={100}
                value={filter.text}
                onChange={(event) => change({ text: event.target.value })}
                onKeyDown={(event) => {
                  if (event.key !== "ArrowDown" && event.key !== "Enter") return;
                  // On to what was found.
                  event.preventDefault();
                  event.stopPropagation();
                  setByKeys(true);
                  document.querySelector<HTMLElement>("[role=listbox] [aria-selected=true]")?.focus();
                }}
                className="min-w-0 flex-1 bg-transparent text-small text-text placeholder:text-dim"
              />
            </label>
            <Dropdown name="Sort by" className="left-0 w-208" choices={SORTS} value={filter.order} onPick={(order) => change({ order })} />
            <span className="mx-2 h-22 w-1 self-center bg-stroke" />
            <Dropdown name="Runs on" className="left-0 w-208" choices={[...SYSTEMS]} value={filter.system} onPick={(system) => change({ system })} />
            <Dropdown name="Kind" className="left-0 w-208" choices={KINDS} value={filter.kind} onPick={(kind) => change({ kind: kind as Filter["kind"] })} />
            <Dropdown name="Status" className="left-0 w-208" choices={[...STATES]} value={filter.state} onPick={(state) => change({ state })} />
            <Dropdown name="Rating" className="left-0 w-208" choices={[...REVIEWS]} value={filter.review} onPick={(review) => change({ review })} />
            {narrowed && <PillButton onClick={() => change(NONE)}>Clear</PillButton>}
            {both.length > 0 && (
              <PillButton primary disabled={both.length < 2} onClick={() => setComparing(true)}>
                {both.length < 2 ? "Compare: add another" : `Compare ${both.length}`}
              </PillButton>
            )}
            <span className="flex flex-1 items-center justify-end gap-8">
              <PreviewTag />
              {all.searching && <ProgressLine value={all.searchProgress} className="w-120" />}
              <PillButton onClick={look}>{all.searching ? "Stop looking" : "Look on GitHub"}</PillButton>
              <PillButton onClick={account}>Account…</PillButton>
            </span>
          </>
        }
        rows={
          <div className="@container">
            {items.slice(0, limit).map(({ way, rank }, i) => (
              <Row
                key={way.key}
                project={way.project!}
                rank={rank}
                game={props.game}
                current={way.project === current}
                chosen={!!way.option && way.option.key === details?.preferred}
                compared={compared.includes(way.key)}
                onSelect={() => {
                  setId(way.key);
                  // Held down, a key can be faster than the scrolling.
                  if (i > limit - 10) setLimit(limit + STEP);
                }}
              />
            ))}
            {items.length > limit && <More key={limit} onMore={() => setLimit(limit + STEP)} />}
          </div>
        }
        selected={current?.id ?? ""}
        onClose={props.onClose}
      >
        {all.error && <p className="pt-6 pb-10 whitespace-pre-line text-bad">{all.error}</p>}
        {current ? (
          <Details
            key={current.id}
            project={current}
            startAt={props.game}
            ask={setSheet}
            onPort={props.onPort}
            onStop={props.onStop}
            extra={
              <PillButton on={picked} disabled={!picked && compared.length >= MOST} onClick={() => setCompared(picked ? compared.filter((key) => key !== current.id) : [...compared, current.id])}>
                {picked ? "In comparison" : compared.length >= MOST ? `Comparing ${MOST} already` : "Add to comparison"}
              </PillButton>
            }
          />
        ) : (
          found && (
            <p className="pt-6 leading-[1.5] text-mid">
              {found.total > 0 ? "No project matches the search and filters." : "Rift knows no project that plays this game. Looking on GitHub sends its title there."}
            </p>
          )
        )}
      </SplitPage>
      {comparing && (
        <Comparison
          projects={both}
          game={props.game}
          onClose={() => setComparing(false)}
          onOpen={(key) => {
            setComparing(false);
            // It may be left out of the list, or far down.
            setFilter({ ...NONE, order: filter.order });
            setLimit(Math.max(limit, ranks.findIndex(({ way }) => way.key === key) + STEP));
            setId(key);
          }}
        />
      )}
      {sheet}
    </>
  );
}

/** At the end of what is drawn. Draws more before you get there. */
function More({ onMore }: { onMore: () => void }) {
  const mark = useRef<HTMLDivElement>(null);
  const latest = useRef(onMore);
  latest.current = onMore;
  useEffect(() => {
    const seen = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && latest.current(), {
      root: mark.current!.closest("[role=listbox]"),
      rootMargin: "800px",
    });
    seen.observe(mark.current!);
    return () => seen.disconnect();
  }, []);
  return <div ref={mark} className="h-1" />;
}

function Row(props: { project: ProjectRow; rank: number | null; game: string; current: boolean; chosen: boolean; compared: boolean; onSelect: () => void }) {
  const { project: p, rank } = props;
  const job = useJob(p.id);
  const signals = signalsOf(p, useKnown(), props.game);
  const working = !!job && job.stage !== "idle";
  return (
    <SplitRow current={props.current} onSelect={props.onSelect}>
      <span className={`tabular w-40 shrink-0 font-bold ${rank && rank <= 3 ? "text-text" : "text-dim"}`}>{rank ? `#${rank}` : "–"}</span>
      <ProjectMark name={p.title} />
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-8">
          <span className="truncate text-medium leading-tight font-semibold">{p.title}</span>
          {props.chosen && <Icon name="check" className="size-15 text-accent" />}
          {signals.recommended && (
            <span title={`Recommended. ${signals.recommended}`}>
              <Icon name="starred" className="size-13 text-purple" />
            </span>
          )}
          {props.compared && <span className="shrink-0 rounded-full bg-accent/18 px-7 text-micro font-semibold text-accent">Comparing</span>}
        </span>
        <span className="mt-2 block truncate text-small text-dim">
          {props.chosen && "Your version  ·  "}
          {/* What has no column of its own in a small window. */}
          <span className="hidden @max-[480px]:inline">{working ? job.text : p.installed ? status(p).label : "Not installed"}  ·  </span>
          <span className="hidden @max-[640px]:inline">{[systems(p), signals.downloads !== null && `${countText(signals)} downloads`].filter(Boolean).map((t) => `${t}  ·  `).join("")}</span>
          {[p.owner, p.version].filter(Boolean).join("  ·  ")}
        </span>
      </span>
      <span className="w-112 shrink-0">
        <CommunityColumn signals={signals} />
      </span>
      <span className="w-72 shrink-0 @max-[640px]:hidden">
        <DownloadCount signals={signals} />
      </span>
      <span className="shrink-0 @max-[640px]:hidden">
        <SystemColumn project={p} />
      </span>
      <span className="w-124 shrink-0 @max-[480px]:hidden">
        <State project={p} job={job} />
        {working && <ProgressLine value={job.progress} className="mt-5" />}
      </span>
    </SplitRow>
  );
}

/** A few of them beside each other. */
function Comparison({ projects, game, onOpen, onClose }: { projects: ProjectRow[]; game: string; onOpen: (project: string) => void; onClose: () => void }) {
  const known = useKnown();
  const lines: [string, (p: ProjectRow) => ReactNode][] = [
    ["Rating", (p) => <CommunityColumn signals={signalsOf(p, known, game)} />],
    ["Downloads", (p) => (signalsOf(p, known, game).downloads === null ? "Not counted yet" : countText(signalsOf(p, known, game)))],
    ["Status", (p) => (p.installed ? status(p).label : `Not installed, ${status(p).label.toLowerCase()}`)],
    ["Runs on", (p) => systems(p) || "No build"],
    ["Version", (p) => p.version || "Unknown"],
    ["Last release", (p) => ago(p.published) || "Unknown"],
    ["Kind", (p) => MAKINGS[p.making]],
    ["Maturity", (p) => MATURITIES[p.maturity]],
    ["By", (p) => p.owner],
    ["Recommended", (p) => signalsOf(p, known, game).recommended || "–"],
  ];
  return (
    <Sheet title="Compare projects" wide onClose={onClose} actions={<PillButton onClick={onClose}>Close</PillButton>}>
      <table className="w-full table-fixed border-collapse text-left text-small">
        <thead>
          <tr>
            <td className="w-96" />
            {projects.map((p) => (
              <th key={p.id} scope="col" className="px-8 pb-10 align-top">
                <span className="line-clamp-2 text-medium leading-tight font-semibold text-text">{p.title}</span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {lines.map(([name, of]) => (
            <tr key={name} className="border-t border-stroke-soft">
              <th scope="row" className="py-8 pr-8 align-top font-normal text-dim">
                {name}
              </th>
              {projects.map((p) => (
                <td key={p.id} className="px-8 py-8 align-top text-text">
                  {of(p)}
                </td>
              ))}
            </tr>
          ))}
          <tr>
            <td />
            {projects.map((p) => (
              <td key={p.id} className="px-8 pt-8">
                <PillButton onClick={() => onOpen(p.id)}>{p.installed ? "Open" : "View and install"}</PillButton>
              </td>
            ))}
          </tr>
        </tbody>
      </table>
    </Sheet>
  );
}
