import { useRef, useState, type ReactNode } from "react";
import type { GameDetails, PlayOption, PortView, ProjectRow } from "./bindings";
import { bestNative, nativeWays, ranked, status, type NativeWay } from "./choices";
import { Dropdown, Menu, PillButton } from "./controls";
import { State, SystemColumn, systems, useJob } from "./Discover";
import { useChange } from "./Emulators";
import { playTime, plural } from "./format";
import { Icon, type IconName } from "./icons";
import * as ipc from "./ipc";
import { EmulatorIcon, EmulatorState, ProgressLine, ProjectMark, RATINGS } from "./marks";
import { CommunityColumn, communityView, DownloadCount, PreviewTag, countText, signalsOf, SORTS, useKnown, useRatings, valueOf, type Known, type Order } from "./Signals";
import { LOOKS } from "./outcome";
import { toast, useRift } from "./store";

const complain = (why: unknown) => toast(String(why));
/** How many projects to show, of one or of a thousand. All of them are on a page of their own. */
const FEW = 3;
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

/** From here on all columns fit beside a name, and below it only the most needed ones. */
const WIDE = 780;
const NARROW = 480;
/** Each column is as wide as what is in it, the same in every row. The name takes the rest. */
const columns = (tab: Tab, room: number) => {
  const auto = tab === "emulation" ? 3 : room >= WIDE ? 5 : room >= NARROW ? 3 : 2;
  return `${tab === "native" && room >= WIDE ? "auto auto" : "auto"} minmax(0,1fr) repeat(${auto}, auto)`;
};

interface Does {
  game: string;
  /** How wide it is, in the steps of the layout. */
  room: number;
  onPlay: () => void;
  onPrefer: (option: string) => void;
  onEmulator: (emulator: string) => void;
  onPort: (port: string) => void;
  onProject: (project: ProjectRow) => void;
  /** To link a version you installed yourself, and to undo that. */
  onAdd: () => void;
  onUnlink: (version: number, name: string) => void;
}

/** Emulation or a native version: what starts the game, and what else could. */
export function Ways(props: Does & { details: GameDetails; ports: PortView[]; /** Null until they are known. */ projects: ProjectRow[] | null; onAll: (order: Order) => void }) {
  const { game, details, projects } = props;
  const known = useKnown();
  useRatings();
  const [chosen, setChosen] = useState(kept?.game === game ? kept : null);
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
  // Below them the one you chose, and what only this page knows of.
  const first = all.slice(0, FEW);
  const apart = all.slice(FEW).filter(({ way }) => way.option?.key === details.preferred || !way.project);
  const total = projects?.length ?? 0;
  const tabs: { key: Tab; label: string; icon: IconName; look: string; count: number | null }[] = [
    { key: "emulation", label: "Emulation", icon: "games", look: "from-[#2f6fd0] to-[#3b55b8]", count: emulation.filter((o) => o.name).length },
    { key: "native", label: "Native", icon: "monitor", look: "from-[#5b4bc0] to-[#8a45b8]", count: projects && natives.length },
  ];
  const row = ({ way, rank }: (typeof all)[number]) => (
    <NativeRow key={way.key} way={way} rank={rank} known={known} best={!!way.project && way.project === best} preferred={details.preferred} does={props} />
  );
  return (
    <section aria-label="Ways to play" className="rounded-panel border border-stroke-soft bg-surface-soft p-8">
      <div className="flex flex-wrap items-center gap-10">
        <div role="tablist" aria-label="Ways to play" className="flex h-46 shrink-0 gap-4 rounded-button border border-stroke-soft bg-ground-deep p-4">
          {tabs.map(({ key, label, icon, look, count }) => {
            const on = key === tab;
            return (
              <button
                key={key}
                data-nav
                role="tab"
                aria-selected={on}
                title={key === usual ? "Play starts the game this way" : undefined}
                onClick={() => choose({ tab: key })}
                className={`flex h-full items-center gap-9 rounded-[calc(var(--spacing)*9)] text-medium font-bold transition-colors ${props.room >= NARROW ? "min-w-170 px-16" : "px-10"} ${on ? `bg-linear-to-r text-white shadow-[0_2px_10px_#0007] ${look}` : "text-mid hover:bg-surface-up hover:text-text"}`}
              >
                {props.room >= NARROW && <Icon name={icon} className="size-19" />}
                {label}
                {count !== null && <span className={`tabular rounded-full px-8 py-2 text-small leading-tight font-semibold ${on ? "bg-black/25" : "bg-surface-up"}`}>{count.toLocaleString("en-GB")}</span>}
                {key === usual && <Icon name="check" className={`ml-auto size-16 ${on ? "" : "text-accent"}`} />}
              </button>
            );
          })}
        </div>
        <span className="flex-1" />
        {tab === "native" && (
          <>
            {natives.length > 0 && <PreviewTag />}
            {natives.length > 1 && <Dropdown name="Sort by" choices={SORTS} value={order} onPick={(order) => choose({ order })} />}
            <More options={details.options} onFind={() => props.onAll("")} onAdd={props.onAdd} onUnlink={props.onUnlink} />
          </>
        )}
      </div>
      <div role="tabpanel" aria-label={tab === "native" ? "Native" : "Emulation"} className={`mt-8 grid gap-y-2 ${props.room < NARROW ? "gap-x-10" : "gap-x-16"}`} style={{ gridTemplateColumns: natives.length || tab === "emulation" ? columns(tab, props.room) : "minmax(0,1fr)" }}>
        {tab === "emulation" ? (
          emulation.map((o) => <EmulationRow key={o.key} option={o} details={details} does={props} />)
        ) : natives.length ? (
          <>
            {first.map(row)}
            {apart.length > 0 && <div className="col-span-full mt-4 border-t border-stroke-soft pt-8 pb-2 pl-14 text-small text-dim">{apart.some(({ way }) => way.option?.key === details.preferred) ? "Your version" : "Also yours"}</div>}
            {apart.map(row)}
            {total > FEW && (
              <button
                data-nav
                onClick={() => props.onAll(order)}
                className="col-span-full mt-6 flex h-44 items-center justify-center gap-10 rounded-button border border-purple/55 bg-linear-to-r from-[#5b4bc0] to-[#8a45b8] text-medium font-bold text-white transition-[filter] hover:brightness-115 focus:border-text"
              >
                View all {total.toLocaleString("en-GB")} native projects
                <Icon name="next" className="size-18" />
              </button>
            )}
          </>
        ) : (
          projects && (
            <div className="flex h-52 items-center justify-between gap-14 pr-10 pl-14">
              <span className="text-mid">Rift knows no native version of this game yet.</span>
              <PillButton onClick={() => props.onAll("")}>Find native versions</PillButton>
            </div>
          )
        )}
      </div>
    </section>
  );
}

/** What is needed now and then for native versions. */
function More(props: { options: PlayOption[]; onFind: () => void; onAdd: () => void; onUnlink: (version: number, name: string) => void }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  // What Rift installed is removed on its own page.
  const own = props.options.flatMap(({ version }) => (version && !version.port ? [version] : []));
  const close = () => {
    setOpen(false);
    button.current?.focus({ preventScroll: true });
  };
  return (
    <div className="relative">
      <button
        ref={button}
        data-nav
        aria-label="More for native versions"
        title="Find or link a native version"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={`grid size-32 place-items-center rounded-button border text-mid transition-colors hover:bg-surface-up hover:text-text focus:border-accent ${open ? "border-accent" : "border-stroke"}`}
      >
        <Icon name="add" className="size-16" />
      </button>
      {open && (
        <Menu
          title="Native versions"
          className="right-0 w-280"
          value=""
          onClose={close}
          choices={[
            { key: "add", label: "Link one you installed…", mark: <Icon name="add" className="size-15 text-mid" /> },
            { key: "find", label: "Find native versions…", mark: <Icon name="search" className="size-15 text-mid" /> },
            ...own.map(({ id, name }) => ({ key: `unlink:${id}`, label: `Unlink ${name}`, mark: <Icon name="close" className="size-15 text-mid" /> })),
          ]}
          onPick={(key) => {
            close();
            if (key === "add") props.onAdd();
            else if (key === "find") props.onFind();
            else {
              const version = own.find((v) => key === `unlink:${v.id}`);
              if (version) props.onUnlink(version.id, version.name);
            }
          }}
        />
      )}
    </div>
  );
}

/** One line of either list. All of it opens more about it, apart from the button. */
function Row(props: { name: string; room: number; selected: boolean; best?: string; note: string; warn?: boolean; lead: ReactNode; onOpen?: () => void; children: ReactNode; action: ReactNode }) {
  const { selected } = props;
  const text = (
    <>
      {props.lead}
      <span className="min-w-0">
        <span className="flex items-center gap-10">
          <span className="truncate text-medium leading-tight font-semibold">{props.name}</span>
          {selected && (
            <span className="flex shrink-0 items-center gap-4 text-micro font-semibold text-accent">
              <Icon name="check" className="size-13" />
            </span>
          )}
          {props.best && (
            <span title={`Recommended. ${props.best}`} className="flex shrink-0 items-center gap-4 text-micro font-semibold text-purple">
              <Icon name="starred" className="size-12" />
            </span>
          )}
        </span>
        <span title={props.note} className={`mt-2 block truncate text-small ${props.warn ? "text-gold" : "text-dim"}`}>
          {/* The name has its line to itself. */}
          {props.room >= WIDE && !props.warn && (selected || props.best) && <span className={`font-semibold ${selected ? "text-accent" : "text-purple"}`}>{selected ? "Selected" : "Recommended"}  ·  </span>}
          {props.note}
        </span>
      </span>
      {props.children}
    </>
  );
  const look = "col-start-1 -col-end-2 grid h-full grid-cols-subgrid items-center rounded-button pl-14 text-left";
  return (
    <div
      className={`relative col-span-full grid h-52 grid-cols-subgrid items-center rounded-button pr-10 transition-colors ${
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
      <span className="grid min-w-76 auto-cols-fr grid-flow-col gap-8">{props.action}</span>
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
  const narrow = does.room < NARROW;
  const facts = [narrow && rating?.label, e?.installedVersion && `Version ${e.installedVersion}`, e?.source, o.playTime > 0 && `${playTime(o.playTime)} played`];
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
            {/* The row itself opens the same page. */}
            {e && !narrow && <PillButton onClick={() => does.onEmulator(e.id)}>Configure</PillButton>}
            {action ?? (!selected ? <PillButton onClick={() => does.onPrefer(o.key)}>Select</PillButton> : !o.problem && <PlayAction {...does} />)}
          </>
        }
      >
        <span title={runs?.source} className="leading-tight">
          {!narrow && <span className={`block text-body font-bold ${rating?.tint ?? "text-dim"}`}>{rating?.label ?? "Not rated"}</span>}
          {runs && does.room >= WIDE && <span className="mt-1 block max-w-150 truncate text-small text-mid">{runs.estimate ? "Estimate for this console" : runs.source}</span>}
        </span>
        <span className={"max-w-130"}>
          {e && (!narrow || e.busy) && <EmulatorState emulator={e} />}
          {e?.busy && <ProgressLine value={e.progress} className="mt-5" />}
        </span>
      </Row>
      {question}
    </>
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
          <span className={`tabular text-medium font-bold ${rank === 1 ? "text-text" : "text-dim"}`}>{rank ? `#${rank}` : "–"}</span>
          {wide && <ProjectMark name={name} />}
        </>
      }
      action={action}
    >
      {!narrow && <span>{signals && <CommunityColumn signals={signals} />}</span>}
      {wide && (
        <>
          <span>{downloads && <DownloadCount signals={signals} />}</span>
          <SystemColumn project={p} />
        </>
      )}
      <span className="max-w-130">
        {narrow && !working && !guide?.busy ? null : guide?.busy || !p ? (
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
            <span className={`mt-1 ml-15 block text-small ${status(p).tint}`}>{status(p).label}</span>
          </>
        )}
        {(working || guide?.busy) && <ProgressLine value={working ? job.progress : guide!.progress} className="mt-5" />}
      </span>
    </Row>
  );
}

const Installed = ({ problem }: { problem: boolean }) => <EmulatorState emulator={{ status: problem ? "updateAvailable" : "installed", statusText: problem ? "Needs setup" : "Ready to play" }} />;
