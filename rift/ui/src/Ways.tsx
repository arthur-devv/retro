import { useRef, useState, type ReactNode } from "react";
import type { GameDetails, PlayOption, PortView, ProjectRow } from "./bindings";
import { bestNative, nativeWays, ranked, status, type NativeWay } from "./choices";
import { Menu, PillButton } from "./controls";
import { State, systems, useJob } from "./Discover";
import { useChange } from "./Emulators";
import { hueOf, playTime, plural } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { EmulatorIcon, EmulatorState, ProgressLine, RATINGS } from "./marks";
import { CommunityColumn, communityView, DownloadCount, PreviewTag, RATED, countText, signalsOf, useKnown, useRatings, type Known, type Order } from "./Signals";
import { LOOKS } from "./outcome";
import { toast, useRift } from "./store";

const complain = (why: unknown) => toast(String(why));
/** How many projects to show. The others are on a page of their own. */
const FEW = 5;
const ORDERS: { key: Order; label: string }[] = [
  { key: "", label: "Recommended" },
  { key: "rated", label: RATED },
  { key: "downloaded", label: "Most downloaded" },
  { key: "updated", label: "Recently updated" },
];

type Tab = "emulation" | "native";
interface Shown {
  game: string;
  /** The launch method it was chosen for. With another one, its own tab shows. */
  preferred: string;
  tab: Tab;
  order: Order;
}
/** To come back to from a project's page. */
let kept: Shown | null = null;

/** What an order goes by, or nothing for the usual one. */
const valueOf = (order: Order, known: Known, game: string) =>
  order
    ? (p: ProjectRow) => {
        if (order === "updated") return Date.parse(p.published) || null;
        const signals = signalsOf(p, known, game);
        if (order === "downloaded") return signals.downloads;
        const said = communityView(signals);
        // A few undecided voices join in, so that one review does not beat forty.
        const voices = said && Math.max(1, said.reviews);
        return said && voices && (said.worth * voices + 50 * 3) / (voices + 3);
      }
    : undefined;

/** From here on all columns fit beside a name, and below it only the most needed ones. */
const WIDE = 780;
const NARROW = 480;

interface Does {
  game: string;
  /** How wide it is, in the steps of the layout. */
  room: number;
  onPlay: () => void;
  onPrefer: (option: string) => void;
  onEmulator: (emulator: string) => void;
  onPort: (port: string) => void;
  onProject: (project: ProjectRow) => void;
}

/** Emulation or a native version: what starts the game, and what else could. */
export function Ways(props: Does & { details: GameDetails; ports: PortView[]; /** Null until they are known. */ projects: ProjectRow[] | null; onAll: () => void }) {
  const { game, details, projects } = props;
  const known = useKnown();
  useRatings();
  const [chosen, setChosen] = useState(kept?.game === game ? kept : null);
  const [sorting, setSorting] = useState(false);
  const sorter = useRef<HTMLButtonElement>(null);
  /** The keyboard goes on from the button the menu belongs to. */
  const close = () => {
    setSorting(false);
    sorter.current?.focus({ preventScroll: true });
  };
  const emulation = details.options.filter((o) => !o.version);
  // One you added yourself has nothing to choose between.
  if (!emulation.length) return null;

  const usual: Tab = emulation.some((o) => o.key === details.preferred) ? "emulation" : "native";
  const tab = chosen?.preferred === details.preferred ? chosen.tab : usual;
  const order = chosen?.order ?? "";
  const choose = (next: Partial<Shown>) => setChosen((kept = { game, preferred: details.preferred, tab, order, ...next }));

  const natives = nativeWays(projects ?? [], props.ports, details.options);
  const best = bestNative(game, projects ?? [], details.options);
  const all = ranked(natives, valueOf(order, known, game));
  // What you have is never left out.
  const shown = all.filter(({ way }, i) => i < FEW || way.option || way.project?.installed || !way.project);
  const tabs: { key: Tab; label: string; count: number | null }[] = [
    { key: "emulation", label: "Emulation", count: emulation.filter((o) => o.name).length },
    { key: "native", label: "Native", count: projects && natives.length },
  ];
  return (
    <section aria-label="Ways to play" className="mt-24 rounded-panel border border-stroke-soft bg-surface-soft p-8">
      <div className="flex flex-wrap items-center gap-10">
        <div role="tablist" aria-label="Ways to play" className="flex h-36 shrink-0 gap-2 rounded-button bg-ground-deep p-3">
          {tabs.map(({ key, label, count }) => (
            <button
              key={key}
              data-nav
              role="tab"
              aria-selected={key === tab}
              title={key === usual ? "Play starts the game this way" : undefined}
              onClick={() => choose({ tab: key })}
              className={`flex h-full items-center gap-7 rounded-[calc(var(--spacing)*9)] px-16 font-semibold transition-colors ${key === tab ? "bg-linear-to-r from-[#3a4f9c] to-[#6a49b0] text-text" : "text-mid hover:bg-surface-up hover:text-text"}`}
            >
              {key === usual && <Icon name="check" className="size-14" />}
              {label}
              {count !== null && <span className="tabular text-small font-medium opacity-75">{count}</span>}
            </button>
          ))}
        </div>
        <span className="flex-1" />
        {tab === "native" && natives.length > 0 && (
          <>
            <PreviewTag />
            {(projects?.length ?? 0) > FEW && <PillButton onClick={props.onAll}>Compare all {projects!.length}</PillButton>}
            <div className="relative">
              <button
                ref={sorter}
                data-nav
                aria-label={`Sort by: ${ORDERS.find((o) => o.key === order)!.label}`}
                aria-expanded={sorting}
                onClick={() => setSorting(!sorting)}
                className={`flex h-32 items-center gap-7 rounded-button border pr-9 pl-12 text-small transition-colors hover:bg-surface-up ${sorting ? "border-accent" : "border-stroke"}`}
              >
                {ORDERS.find((o) => o.key === order)!.label}
                <Icon name="open" className={`size-14 text-mid transition-transform duration-200 ${sorting ? "rotate-180" : ""}`} />
              </button>
              {sorting && (
                <Menu
                  title="Sort by"
                  choices={ORDERS}
                  value={order}
                  onClose={close}
                  onPick={(key) => {
                    choose({ order: key as Order });
                    close();
                  }}
                />
              )}
            </div>
          </>
        )}
      </div>
      <div role="tabpanel" aria-label={tab === "native" ? "Native" : "Emulation"} className="mt-8 grid grid-cols-[minmax(0,1fr)] gap-2">
        {tab === "emulation" ? (
          emulation.map((o) => <EmulationRow key={o.key} option={o} details={details} does={props} />)
        ) : natives.length ? (
          shown.map(({ way, rank }) => <NativeRow key={way.key} way={way} rank={rank} known={known} best={!!way.project && way.project === best} preferred={details.preferred} does={props} />)
        ) : (
          projects && (
            <div className="flex h-52 items-center justify-between gap-14 pr-10 pl-14">
              <span className="text-mid">Rift knows no native version of this game yet.</span>
              <PillButton onClick={props.onAll}>Find native versions</PillButton>
            </div>
          )
        )}
      </div>
    </section>
  );
}
/** One line of either list. All of it opens more about it, apart from the button. */
function Row(props: { name: string; room: number; selected: boolean; best?: string; note: string; warn?: boolean; lead: ReactNode; onOpen?: () => void; children: ReactNode; action: ReactNode }) {
  const { selected } = props;
  const text = (
    <>
      {props.lead}
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-10">
          <span className="truncate text-medium leading-tight font-semibold">{props.name}</span>
          {selected && (
            <span className="flex shrink-0 items-center gap-4 text-micro font-semibold text-accent">
              <Icon name="check" className="size-13" />
              {props.room >= NARROW && "Selected"}
            </span>
          )}
          {props.best && (
            <span title={`Recommended. ${props.best}`} className="flex shrink-0 items-center gap-4 text-micro font-semibold text-purple">
              <Icon name="starred" className="size-12" />
              {props.room >= WIDE && "Recommended"}
            </span>
          )}
        </span>
        <span title={props.note} className={`mt-2 block truncate text-small ${props.warn ? "text-gold" : "text-dim"}`}>
          {props.note}
        </span>
      </span>
      {props.children}
    </>
  );
  const look = "flex h-full min-w-0 flex-1 items-center gap-14 rounded-button pl-14 text-left";
  return (
    <div
      className={`relative flex h-52 items-center gap-14 rounded-button pr-10 transition-colors ${
        selected ? "bg-linear-to-r from-accent/22 to-purple/10" : props.best ? "bg-linear-to-r from-purple/12 to-transparent hover:bg-surface-up" : "hover:bg-surface-up"
      }`}
    >
      {selected && <span className="absolute top-10 bottom-10 left-0 w-3 rounded-full bg-linear-to-b from-accent to-purple" />}
      {props.onOpen ? (
        <button data-nav onClick={props.onOpen} className={look}>
          {text}
        </button>
      ) : (
        <div className={look}>{text}</div>
      )}
      <span className="flex min-w-84 shrink-0 justify-end gap-8">{props.action}</span>
    </div>
  );
}

function PlayAction({ game, onPlay }: { game: string; onPlay: () => void }) {
  const running = useRift((s) => s.running);
  return (
    <PillButton primary disabled={!!running} onClick={onPlay}>
      {running?.game === game ? "Playing" : "Play"}
    </PillButton>
  );
}

function EmulationRow({ option: o, details, does }: { option: PlayOption; details: GameDetails; does: Does }) {
  const e = useRift((s) => s.emulators.items.find((e) => e.name === details.emulator));
  const [change, question] = useChange();
  const selected = o.key === details.preferred;
  const runs = details.compatibility;
  const rating = runs ? RATINGS[runs.rating] : undefined;
  const lacks = e?.installed ? e.firmware.find((f) => f.required && !f.present) : undefined;
  const problem = o.problem || (lacks ? `Needs ${lacks.name}` : "");
  const facts = [e?.installedVersion && `Version ${e.installedVersion}`, e?.source, o.playTime > 0 && `${playTime(o.playTime)} played`];
  const action = !e ? null : e.busy ? (
    e.canCancel && <PillButton onClick={() => ipc.cancelEmulator(e.id)}>Cancel</PillButton>
  ) : e.status === "failed" ? (
    <PillButton onClick={() => ipc.retryEmulator(e.id)}>Retry</PillButton>
  ) : e.status === "missing" ? (
    <PillButton primary onClick={() => void change("install", e.id).catch(complain)}>
      Install
    </PillButton>
  ) : null;
  return (
    <>
      <Row
        name={o.name || "No emulator"}
        room={does.room}
        selected={selected}
        note={problem || facts.filter(Boolean).join("  ·  ") || o.detail}
        warn={!!problem}
        lead={<EmulatorIcon emulator={e ?? { id: "", name: o.name || "?" }} className="size-34" />}
        onOpen={e && (() => does.onEmulator(e.id))}
        action={
          <>
            {e && <PillButton onClick={() => does.onEmulator(e.id)}>Configure</PillButton>}
            {action ?? (!selected ? <PillButton onClick={() => does.onPrefer(o.key)}>Select</PillButton> : !o.problem && <PlayAction {...does} />)}
          </>
        }
      >
        <span title={runs?.source} className="w-150 shrink-0 leading-tight">
          <span className={`block text-small font-semibold ${rating?.tint ?? "text-dim"}`}>{rating?.label ?? "Not rated"}</span>
          {runs && <span className="mt-2 block truncate text-micro text-dim">{runs.estimate ? "Estimate for this console" : runs.source}</span>}
        </span>
        <span className={`w-124 shrink-0 ${does.room < NARROW && !e?.busy ? "hidden" : ""}`}>
          {e && <EmulatorState emulator={e} />}
          {e?.busy && <ProgressLine value={e.progress} className="mt-5" />}
        </span>
      </Row>
      {question}
    </>
  );
}

/** Tells projects of one game apart, which all have the same cover. */
function ProjectMark({ name }: { name: string }) {
  const letters = (name.match(/\p{Lu}|(?<=^|\s)\p{L}/gu) ?? [...name]).slice(0, 2).join("").toUpperCase();
  const hue = hueOf(name);
  return (
    <span
      aria-hidden
      style={{ background: `linear-gradient(135deg, oklch(0.55 0.11 ${hue}), oklch(0.38 0.09 ${hue + 25}))` }}
      className="grid size-34 shrink-0 place-items-center rounded-[26%] font-display text-body font-bold text-white"
    >
      {letters}
    </span>
  );
}

function NativeRow({ way, rank, known, best, preferred, does }: { way: NativeWay; rank: number | null; known: Known; best: boolean; preferred: string; does: Does }) {
  const { project: p, guide, option } = way;
  const { game } = does;
  const job = useJob(p?.id ?? "");
  const working = !!job && job.stage !== "idle";
  const name = p?.title ?? guide?.name ?? option!.name;
  const signals = p && signalsOf(p, known, game);
  const selected = option?.key === preferred;
  const open = p ? () => does.onProject(p) : guide && (() => does.onPort(guide.id));
  const setUp = guide ? () => does.onPort(guide.id) : open;
  const installed = p?.installed || guide?.installed;
  // A linked one can still miss something, and then it says what.
  const problem = option?.problem ?? "";

  const button = (label: string, onClick?: () => void) => onClick && <PillButton onClick={onClick}>{label}</PillButton>;
  let action: ReactNode;
  if (guide?.busy) action = guide.canCancel ? button("Cancel", () => void ipc.cancelPort(guide.id)) : button("Details", setUp);
  else if (working) action = job.canCancel ? button("Cancel", () => void ipc.cancelProject(p!.id).catch(complain)) : button("Details", open);
  else if (problem) action = button("Set up", setUp);
  else if (selected) action = <PlayAction {...does} />;
  else if (option) action = button("Select", () => does.onPrefer(option.key));
  else if (guide?.installed) action = button("Select", () => void ipc.linkPort(guide.id, game).catch(complain));
  else if (p?.installed) action = p.standing === "playable" ? button("Select", () => void ipc.linkProject(p.id, game).catch(complain)) : button("Set up", setUp);
  else if (p && (p.refusal || p.standing === "otherCopy")) action = button("Details", open);
  // Its page says what you are about to install, and asks.
  else action = button("Install", setUp);

  const wide = does.room >= WIDE;
  const narrow = does.room < NARROW;
  const said = signals && communityView(signals);
  const rating = said && [LOOKS[said.verdict].short, said.reviews > 0 && plural(said.reviews, "review", "reviews")].filter(Boolean).join(", ");
  const downloads = signals && signals.downloads !== null;
  const facts = p ? (wide ? [p.owner, p.version] : [narrow && (rating || "No reviews yet"), p.version, systems(p), downloads && `${countText(signals)} downloads`, p.owner]) : [guide ? guide.installedVersion || guide.latestVersion : option!.detail];
  return (
    <Row
      name={name}
      room={does.room}
      selected={selected}
      best={best ? signals?.recommended : undefined}
      note={problem || facts.filter(Boolean).join("  ·  ")}
      warn={!!problem}
      onOpen={open}
      lead={
        <>
          <span className={`tabular w-26 shrink-0 text-medium font-bold ${rank === 1 ? "text-text" : "text-dim"}`}>{rank ? `#${rank}` : "–"}</span>
          {wide && <ProjectMark name={name} />}
        </>
      }
      action={action}
    >
      {!narrow && <span className={does.room >= 1100 ? "w-130 shrink-0" : "w-96 shrink-0"}>{signals && <CommunityColumn signals={signals} />}</span>}
      {wide && (
        <>
          <span className="w-72 shrink-0">{downloads && <DownloadCount signals={signals} />}</span>
          <span className="flex w-60 shrink-0 gap-9 text-mid" title={p && systems(p)}>
            <Icon name="linux" className={`size-18 ${p?.linux ? "" : "invisible"}`} />
            <Icon name="windows" className={`size-17 ${p?.windows ? "" : "invisible"}`} />
          </span>
        </>
      )}
      <span className={`w-124 shrink-0 ${narrow && !working && !guide?.busy ? "hidden" : ""}`}>
        {guide?.busy || !p ? (
          guide ? (
            <EmulatorState emulator={guide} />
          ) : (
            <Installed problem={!!problem} />
          )
        ) : problem && installed && !working ? (
          <Installed problem />
        ) : p.installed || working || job?.error ? (
          <State project={p} job={job} />
        ) : (
          <>
            <EmulatorState emulator={{ status: "missing", statusText: "Not installed" }} />
            <span className={`mt-2 block text-micro ${status(p).tint}`}>{status(p).label}</span>
          </>
        )}
        {(working || guide?.busy) && <ProgressLine value={working ? job.progress : guide!.progress} className="mt-5" />}
      </span>
    </Row>
  );
}

const Installed = ({ problem }: { problem: boolean }) => <EmulatorState emulator={{ status: problem ? "updateAvailable" : "installed", statusText: problem ? "Needs setup" : "Ready to play" }} />;
