import { useState, type ReactNode } from "react";
import type { GameDetails, PlayOption, PortView, ProjectRow } from "./bindings";
import { bestNative, nativeWays, ranked, status, type NativeWay } from "./choices";
import { Dropdown, PillButton } from "./controls";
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
    <section aria-label="Ways to play" className="mt-24 rounded-panel border border-stroke-soft bg-surface-soft p-8">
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
                <Icon name={icon} className="size-19" />
                {label}
                {count !== null && <span className={`tabular rounded-full px-8 py-2 text-small leading-tight font-semibold ${on ? "bg-black/25" : "bg-surface-up"}`}>{count.toLocaleString("en-GB")}</span>}
                {key === usual && <Icon name="check" className={`ml-auto size-16 ${on ? "" : "text-accent"}`} />}
              </button>
            );
          })}
        </div>
        <span className="flex-1" />
        {tab === "native" && natives.length > 0 && (
          <>
            <PreviewTag />
            {natives.length > 1 && <Dropdown name="Sort by" choices={SORTS} value={order} onPick={(order) => choose({ order })} />}
          </>
        )}
      </div>
      <div role="tabpanel" aria-label={tab === "native" ? "Native" : "Emulation"} className="mt-8 grid grid-cols-[minmax(0,1fr)] gap-2">
        {tab === "emulation" ? (
          emulation.map((o) => <EmulationRow key={o.key} option={o} details={details} does={props} />)
        ) : natives.length ? (
          <>
            {first.map(row)}
            {apart.length > 0 && <div className="mt-4 border-t border-stroke-soft pt-8 pb-2 pl-14 text-small text-dim">{apart.some(({ way }) => way.option?.key === details.preferred) ? "Your version" : "Also yours"}</div>}
            {apart.map(row)}
            {total > FEW && (
              <button
                data-nav
                onClick={() => props.onAll(order)}
                className="mt-6 flex h-40 items-center justify-center gap-8 rounded-button border border-stroke bg-surface-up/45 font-semibold text-text transition-colors hover:border-accent hover:bg-surface-up"
              >
                View all {total.toLocaleString("en-GB")} native projects
                <Icon name="next" className="size-16 text-accent" />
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
          <span className={`block text-body font-bold ${rating?.tint ?? "text-dim"}`}>{rating?.label ?? "Not rated"}</span>
          {runs && <span className="mt-1 block truncate text-small text-mid">{runs.estimate ? "Estimate for this console" : runs.source}</span>}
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
          <span className={`tabular w-34 shrink-0 text-medium font-bold ${rank === 1 ? "text-text" : "text-dim"}`}>{rank ? `#${rank}` : "–"}</span>
          {wide && <ProjectMark name={name} />}
        </>
      }
      action={action}
    >
      {!narrow && <span className={does.room >= 1100 ? "w-140 shrink-0" : "w-112 shrink-0"}>{signals && <CommunityColumn signals={signals} />}</span>}
      {wide && (
        <>
          <span className="w-72 shrink-0">{downloads && <DownloadCount signals={signals} />}</span>
          <SystemColumn project={p} />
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
            <span className={`mt-1 ml-15 block text-small ${status(p).tint}`}>{status(p).label}</span>
          </>
        )}
        {(working || guide?.busy) && <ProgressLine value={working ? job.progress : guide!.progress} className="mt-5" />}
      </span>
    </Row>
  );
}

const Installed = ({ problem }: { problem: boolean }) => <EmulatorState emulator={{ status: problem ? "updateAvailable" : "installed", statusText: problem ? "Needs setup" : "Ready to play" }} />;
