import { system, systemName, windows } from "./platform";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Evidence, InputView, Making, Maturity, ProjectDetails, ProjectJob, ProjectRow, SettingView, System } from "./bindings";
import { status as standingOf } from "./choices";
import { PillButton, Sheet } from "./controls";
import { ago, bytes, day, plural, short, when } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { Community, SCORES } from "./Community";
import { useFocusKeys } from "./keys";
import { ProgressLine } from "./marks";
import { Cover } from "./Poster";
import { useGlide } from "./scroll";
import { ordered, PreviewTag, RecommendedBadge, SignalBar, SignalColumns, SignalPanel, signalsOf, useKnown, usePreview, useRatings, type Order } from "./Signals";
import { Facts, Line, Section, SplitPage, SplitRow } from "./Split";
import { ALL_PROJECTS, toast, useGame, useProjects, useRift } from "./store";
import { useSize } from "./Tiles";

const complain = (why: unknown) => toast(String(why));
const SYSTEMS: Record<System, string> = { linux: "Linux", windows: windows ? "Windows" : "Windows, through Proton" };
const EVIDENCE: Record<Evidence, string> = {
  id: "It names the copy you have",
  otherCopy: "It asks for another version than yours",
  title: "It has the same title",
};
const FEW = 5;

type Ask = (sheet: ReactNode) => void;

/** Look for more in the background, or stop that. Without an account GitHub answers little, so that is asked first. */
export function useSearch(game: string, ask: Ask): [look: () => void, account: () => void] {
  const { searching, account } = useRift((s) => s.projects);
  const choose = () => ask(<AccountSheet onClose={() => ask(null)} />);
  const look = () => {
    if (searching) ipc.stopProjectSearch();
    else if (account === "none" && !game) choose();
    else ipc.searchProjects(game).catch(complain);
  };
  return [look, choose];
}

/** The projects that play one of your games, and all about the selected one. */
export function GameProjectsPage(props: { game: string; onPort: (port: string) => void; onClose: () => void; onStop: () => void }) {
  const all = useRift((s) => s.projects);
  const game = useGame(props.game);
  const found = useProjects(useMemo(() => ({ ...ALL_PROJECTS, game: props.game }), [props.game]));
  const [id, setId] = useState("");
  const [sheet, setSheet] = useState<ReactNode>(null);
  const [look, account] = useSearch(props.game, setSheet);
  const known = useKnown();
  const [order, setOrder] = useState<Order>("");
  const [nativeOnly, setNativeOnly] = useState(false);
  const items = ordered((found?.items ?? []).filter((p) => !nativeOnly || p[system]), order, known, props.game);
  const current = items.find((p) => p.id === id) ?? items[0];
  useDownloads(items.slice(0, 10).map((p) => p.id));
  return (
    <>
      <SplitPage
        title={`Native versions of ${game?.title ?? ""}`}
        facts={[all.searching ? all.searchText : plural(found?.total ?? 0, "project", "projects")]}
        tools={
          <>
            <PillButton onClick={look}>{all.searching ? "Stop looking" : "Look on GitHub"}</PillButton>
            <PillButton onClick={account}>Account…</PillButton>
            {all.searching && <ProgressLine value={all.searchProgress} className="mt-15 w-120" />}
            <span className="mx-2 h-22 w-1 self-center bg-stroke" />
            <SignalBar order={order} onOrder={setOrder} recommended={!order} onRecommended={() => setOrder("")} nativeOnly={nativeOnly} onNative={() => setNativeOnly(!nativeOnly)} />
            <span className="flex flex-1 items-center justify-end">
              <PreviewTag />
            </span>
          </>
        }
        rows={items.map((p) => (
          <Row key={p.id} project={p} game={props.game} current={p === current} onSelect={() => setId(p.id)} />
        ))}
        selected={current?.id ?? ""}
        onClose={props.onClose}
      >
        {all.error && <p className="pt-6 pb-10 whitespace-pre-line text-bad">{all.error}</p>}
        {current ? (
          <Details key={current.id} project={current} startAt={props.game} ask={setSheet} onPort={props.onPort} onStop={props.onStop} />
        ) : (
          found && (
            <p className="pt-6 leading-[1.5] text-mid">
              {nativeOnly && found.total > 0 ? `None of them runs on ${systemName}.` : "Rift knows no project that plays this game. Looking on GitHub sends its title there."}
            </p>
          )
        )}
      </SplitPage>
      {sheet}
    </>
  );
}

/** One project from the catalogue. */
export function ProjectPage(props: {
  project: ProjectRow;
  game: string;
  onPort: (port: string) => void;
  onGame: (game: string) => void;
  onClose: () => void;
  onStop: () => void;
}) {
  const { project: p } = props;
  const page = useRef<HTMLDivElement>(null);
  const [sheet, setSheet] = useState<ReactNode>(null);
  const { width, unit } = useSize(page);
  useGlide(page, () => (page.current?.clientHeight ?? 0) * 0.2);
  useFocusKeys(page, props.onClose, true);
  const game = useGame(p.games[0]?.id ?? null);
  useDownloads([p.id]);
  const art = Math.min(270 * unit, width * 0.3);
  return (
    <>
      <div ref={page} className="absolute inset-0 z-20 overflow-x-hidden overflow-y-auto bg-ground">
        {game?.cover && (
          <div className="pointer-events-none absolute inset-x-0 top-0 h-[min(62vh,calc(var(--spacing)*620))] animate-fade">
            <img src={ipc.picture("backdrop", game.id, game.cover)} alt="" className="size-full opacity-42" />
            <div className="absolute inset-0 bg-linear-to-b from-ground/0 via-ground/45 to-ground" />
          </div>
        )}
        <header className="relative flex h-64 items-center px-20">
          <button onClick={props.onClose} className="flex h-34 items-center gap-8 rounded-button px-8 font-medium text-mid hover:text-text">
            <Icon name="back" />
            Back
          </button>
        </header>
        {width > 0 && (
          <div className="relative flex animate-rise items-start gap-32 px-24 pb-56">
            <div className="shrink-0 rounded-[4.5%/3%] shadow-[0_0_36px_#0009]" style={{ width: art }}>
              <ProjectCover project={p} width={art} />
            </div>
            <div className="max-w-820 min-w-0 flex-1">
              <Details project={p} startAt={props.game} ask={setSheet} onPort={props.onPort} onStop={props.onStop} onGame={props.onGame} wide />
            </div>
          </div>
        )}
      </div>
      {sheet}
    </>
  );
}

export const MAKINGS: Record<Making, string> = { recompilation: "Recompilation", decompilation: "Decompilation", port: "Native port" };
export const MATURITIES: Record<Maturity, string> = { released: "Released", beta: "Beta", early: "Early test", archived: "Archived" };
/** Where there is little room. */
export const SHORT_MAKINGS: Record<Making, string> = { recompilation: "Recomp", decompilation: "Decomp", port: "Port" };
export { standingOf };
const onlyTitled = (p: ProjectRow) => p.games[0]?.evidence === "title";
export const METHODS: Record<Making, string> = {
  recompilation: "Translates the original game code to run directly on your PC.",
  decompilation: "Builds a PC version from reconstructed game source code.",
  port: "Adapts the game or its engine to run directly on your PC.",
};
export const systems = (p: ProjectRow) => [p.linux && "Linux", p.windows && "Windows"].filter(Boolean).join(", ");
/** Learn how often these were downloaded, once they are shown. */
export function useDownloads(ids: string[]) {
  const key = ids.join(" ");
  const preview = usePreview();
  useRatings();
  // Samples stand in for the ones not known, so GitHub is left alone.
  useEffect(() => {
    if (key && !preview) ipc.countDownloads(key.split(" "));
  }, [key, preview]);
}

export function Systems({ project: p }: { project: ProjectRow }) {
  return (
    <span className="flex shrink-0 gap-9 text-mid" title={systems(p)}>
      {p.windows && <Icon name="windows" className="size-17" />}
      {p.linux && <Icon name="linux" className="size-18" />}
    </span>
  );
}

/** What you thought of it. It stays on this computer. */
function YourScore({ project: p, then }: { project: ProjectRow; then: (work: Promise<void>) => void }) {
  const [note, setNote] = useState(p.review?.note ?? "");
  const score = p.review?.score ?? null;
  const save = (next: number | null) => then(ipc.reviewProject(p.id, next, note));
  return (
    <>
      <div data-row className="mt-6 flex flex-wrap gap-6">
        {SCORES.map((s) => (
          <PillButton key={s} on={s === score} onClick={() => save(s)}>
            {s}
          </PillButton>
        ))}
        {score !== null && (
          <PillButton
            onClick={() => {
              setNote("");
              then(ipc.reviewProject(p.id, null, ""));
            }}
          >
            Remove
          </PillButton>
        )}
      </div>
      {score !== null && (
        <input
          data-nav
          aria-label="Your notes"
          placeholder="Notes for yourself"
          maxLength={2000}
          value={note}
          onChange={(event) => setNote(event.target.value)}
          onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
          onBlur={() => note !== (p.review?.note ?? "") && save(score)}
          className={`${INPUT} mt-10`}
        />
      )}
      <p className="mt-8 text-small text-dim">Only you see this, unless you publish a review. A score below 50 keeps Rift from recommending it.</p>
    </>
  );
}

export const stars = (p: ProjectRow) => (p.stars ? `★ ${short(p.stars)}` : "");

/** Your cover of the game it plays, else one found for it, else its name. */
export function ProjectCover({ project: p, width, playing }: { project: ProjectRow; width: number; playing?: string }) {
  const game = useGame(playing || (p.games[0]?.id ?? null));
  // Passing by asks for nothing.
  const [stayed, setStayed] = useState(false);
  const wanted = !game?.cover && p.art === "wanted";
  useEffect(() => {
    if (!wanted) return;
    const timer = setTimeout(() => setStayed(true), 350);
    return () => clearTimeout(timer);
  }, [wanted]);
  const note = [p.plays !== p.title && p.plays, p.consoles.length === 1 && p.consoles[0]].filter(Boolean).join("  ·  ");
  if (game?.cover) return <Cover kind="poster" id={game.id} version={game.cover} title={p.title} note={note} width={width} />;
  return <Cover kind="project" id={p.id} version={wanted && !stayed ? "" : p.art} title={p.title} note={note} width={width} slow={wanted} />;
}

/** Start it the way its game knows it. False when its page has to say what is missing. */
export async function playProject(p: ProjectRow): Promise<boolean> {
  const game = p.games[0]?.id ?? "";
  if (p.port) {
    const details = game ? await ipc.details(game) : null;
    const option = details?.options.find((o) => o.version?.port === p.port);
    if (option) await ipc.launch(game, option.key);
    return !!option;
  }
  // On the shelf it counts how long you play.
  if (!game) await ipc.launch((await ipc.projectDetails(p.id, ""))?.shelf || `project:${p.id}`);
  else {
    const option = (await ipc.projectDetails(p.id, game))?.option;
    if (!option) return false;
    await ipc.launch(game, option);
  }
  return true;
}

/** How far it is from being played, each step on its own. */
function Steps({ project: p }: { project: ProjectRow }) {
  const steps: [string, boolean][] = [
    ["Discovered", true],
    [p.standing === "otherCopy" ? "You have another version" : p.games.length ? (onlyTitled(p) ? "Likely plays a game of yours" : "Plays a game of yours") : "Not in your library", p.games.some((g) => g.evidence !== "otherCopy")],
    ["Installed", p.installed],
    ["Ready to play", p.standing === "playable"],
  ];
  return (
    <ol className="flex flex-wrap gap-x-18 gap-y-6 text-small">
      {steps.map(([name, done]) => (
        <li key={name} className={`flex items-center gap-6 ${done ? "text-text" : "text-dim"}`}>
          {done ? <Icon name="check" className="size-14 text-good" /> : <span className="size-9 rounded-full border border-dim" />}
          {name}
        </li>
      ))}
    </ol>
  );
}

export const useJob = (id: string): ProjectJob | undefined => useRift((s) => s.projects.jobs.find((j) => j.id === id));

function Row({ project: p, game, current, onSelect }: { project: ProjectRow; game: string; current: boolean; onSelect: () => void }) {
  const job = useJob(p.id);
  const signals = signalsOf(p, useKnown(), game);
  return (
    <SplitRow current={current} onSelect={onSelect}>
      <div className="w-28 shrink-0">
        <ProjectCover project={p} width={60} />
      </div>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-8">
          <span className="truncate text-medium leading-tight font-semibold">{p.title}</span>
          <RecommendedBadge why={signals.recommended} />
        </span>
        <span className="mt-2 block truncate text-small text-dim">{[p.owner, p.about].filter(Boolean).join("  ·  ")}</span>
      </span>
      <SignalColumns signals={signals} />
      <span className="ml-6 w-112 shrink-0">
        <State project={p} job={job} />
        {job && job.stage !== "idle" && <ProgressLine value={job.progress} className="mt-5" />}
      </span>
    </SplitRow>
  );
}

function State({ project: p, job }: { project: ProjectRow; job?: ProjectJob }) {
  const busy = job && job.stage !== "idle";
  const [text, tint, filled] = busy
    ? [job.text, "text-accent", true]
    : job?.error
      ? ["Failed", "text-bad", true]
      : p.update
        ? ["Update available", "text-gold", true]
        : p.installed
          ? p.standing === "installed"
            ? ["Needs setup", "text-gold", true]
            : ["Ready to play", "text-good", true]
          : [standingOf(p).label, standingOf(p).tint, false];
  return (
    <span className="flex items-center gap-7 text-small">
      <span className={`size-8 shrink-0 rounded-full border border-current ${filled ? "bg-current" : ""} ${tint}`} />
      <span className={`truncate ${filled ? "text-mid" : "text-dim"}`}>{text}</span>
    </span>
  );
}

function useProjectDetails(id: string, game: string, busy: boolean): [ProjectDetails | null, () => void] {
  const [details, setDetails] = useState<ProjectDetails | null>(null);
  const [asked, setAsked] = useState(0);
  const revision = useRift((s) => `${s.revision} ${s.projects.revision} ${s.running?.game ?? ""}`);
  useEffect(() => {
    let current = true;
    ipc.projectDetails(id, game).then((next) => current && setDetails(next));
    return () => {
      current = false;
    };
  }, [id, game, revision, asked, busy]);
  return [details?.row.id === id && (!game || details.game === game) ? details : null, () => setAsked((n) => n + 1)];
}

function Details(props: {
  project: ProjectRow;
  startAt: string;
  ask: Ask;
  onPort: (port: string) => void;
  onStop: () => void;
  onGame?: (game: string) => void;
  /** On a page of its own, with the cover beside it. */
  wide?: boolean;
}) {
  const { ask } = props;
  const close = () => ask(null);
  const first = props.project;
  const [chosen, setChosen] = useState(first.games.some((g) => g.id === props.startAt) ? props.startAt : (first.games[0]?.id ?? ""));
  const [edition, setEdition] = useState("");
  const [every, setEvery] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  const job = useJob(first.id);
  const busy = !!job && job.stage !== "idle";
  const running = useRift((s) => s.running);
  const [details, reload] = useProjectDetails(first.id, chosen, busy);
  // The newest there is: the list it came from may be older.
  const p = details?.row ?? first;
  const signals = signalsOf(p, useKnown(), chosen);
  const port = `project:${p.id}`;
  const then = (work: Promise<void>) => work.catch(complain).finally(reload);

  const question = (title: string, body: string, button: string, run: () => void) =>
    ask(
      <Sheet
        title={title}
        onClose={close}
        actions={
          <>
            <PillButton primary onClick={() => (close(), run())}>
              {button}
            </PillButton>
            <PillButton onClick={close}>Cancel</PillButton>
          </>
        }
      >
        <p className="whitespace-pre-line">{body}</p>
      </Sheet>,
    );
  const install = (system: System) =>
    question(
      `Install ${p.title}?`,
      `${details?.inputs.some((i) => i.check?.verdict === "refused") ? "Your selected copy does not meet the listed requirements. You will need another copy to finish setup.\n\n" : ""}This is a program by ${p.owner} on GitHub. Nobody at Rift has looked at it. Rift checks that the download is the file GitHub has, and runs its setup away from your own files. The game itself runs like any other program you install.${
        p.test ? "\n\nThis is a test version." : ""
      }${
        (details?.stars ?? 0) < 5 && !p.described
          ? "\n\nHardly anyone has marked this project as a favourite yet. Have a look at its page first."
          : ""
      }${details?.archived ? "\n\nThe project is no longer worked on." : ""}`,
      "Install",
      () => ipc.installProject(p.id, system, chosen).catch(complain),
    );
  const backups = details?.backups ?? [];
  const playing = running && (running.option === details?.option || running.game === port || running.game === details?.shelf);
  const can = details && p.installed && !p.port && !busy;
  const settings = details?.settings.filter((s) => advanced || !s.advanced) ?? [];
  const groups = [...new Set(settings.map((s) => s.group))];
  return (
    <div className="flex flex-col gap-16 pt-6 pb-24">
      {props.wide ? (
        <div>
          <div className="text-small font-semibold tracking-[0.02em] text-accent">{MAKINGS[p.making]}</div>
          <h1 className="mt-4 font-sans text-display leading-[1.08] font-bold tracking-[-0.022em]">{p.title}</h1>
          <div className="tabular mt-10 text-medium text-mid">
            {[p.games[0]?.title ?? p.plays, p.consoles.join(", ")].filter((t) => t && t !== p.title).join("  ·  ")}
          </div>
          <div className="mt-18">
            <Steps project={p} />
          </div>
        </div>
      ) : (
        <div className="flex items-center gap-14">
          <div className="w-52 shrink-0">
            <ProjectCover project={p} width={90} playing={chosen} />
          </div>
          <div className="min-w-0">
            <h2 className="truncate font-display text-title leading-tight font-bold">{p.title}</h2>
            <div className="mt-5">
              <State project={p} job={job} />
            </div>
          </div>
        </div>
      )}
      <div className="flex flex-wrap items-end gap-10">
        <SignalPanel signals={signals} />
        {props.wide && <PreviewTag />}
      </div>
      {p.about && <p className="leading-[1.45] text-mid">{p.about}</p>}
      {job?.error && <p className="whitespace-pre-line text-bad">{job.error}</p>}
      {busy && (
        <div role="status" className="tabular text-small text-mid">
          {job.text}{job.progress !== null && ` · ${Math.floor(job.progress * 100)}%`}
          <ProgressLine value={job.progress} className="mt-5" />
        </div>
      )}

      <div data-row className="flex flex-wrap gap-8">
        {busy && job.canCancel && <PillButton onClick={() => ipc.cancelProject(p.id).catch(complain)}>Cancel</PillButton>}
        {playing && <PillButton onClick={props.onStop}>{running.stopping ? "Closing…" : "Close game"}</PillButton>}
        {p.port && p.installed && !running && (
          <PillButton primary onClick={() => playProject(p).then((plays) => plays || props.onPort(p.port), complain)}>
            Play
          </PillButton>
        )}
        {p.port && (
          <PillButton primary={!p.installed} onClick={() => props.onPort(p.port)}>
            {p.installed ? "Manage" : "Install with Rift’s guide"}
          </PillButton>
        )}
        {!p.port &&
          !p.installed &&
          !busy &&
          details?.builds
            .filter((b) => !b.refusal)
            .map((b, i) => (
              <PillButton key={b.system} primary={i === 0} onClick={() => install(b.system)}>
                {job?.error ? `Retry · ${SYSTEMS[b.system]}` : windows || b.system === "linux" ? "Install" : i === 0 ? "Install with Proton" : "Windows version"}
              </PillButton>
            ))}
        {can && details.needsSetup && (
          <PillButton primary disabled={!!details.missing} onClick={() => ipc.setUpProject(p.id, chosen, edition).catch(complain)}>
            {job?.error ? "Retry setup" : "Set up"}
          </PillButton>
        )}
        {can && !details.needsSetup && !running && (
          <PillButton
            primary
            onClick={() => {
              if (!chosen) return ipc.launch(details.shelf || port);
              if (details.option) return ipc.launch(chosen, details.option);
              return then(ipc.linkProject(p.id, chosen));
            }}
          >
            {chosen && !details.option ? "Use for this game" : "Play"}
          </PillButton>
        )}
        {can && !details.needsSetup && !chosen && !details.shelf && (
          <PillButton
            onClick={() =>
              then(ipc.addProject(p.id, p.plays || p.title).then(() => toast(`${p.plays || p.title} is in your library`)))
            }
          >
            Add to library
          </PillButton>
        )}
        {p.update && !p.port && !busy && <PillButton onClick={() => ipc.updateProject(p.id).catch(complain)}>Update</PillButton>}
        <PillButton onClick={() => ipc.openProjectPage(p.id).catch(complain)}>GitHub</PillButton>
        {props.onGame && (chosen || details?.shelf) && <PillButton onClick={() => props.onGame!(chosen || details!.shelf)}>Open game page</PillButton>}
        {can && (
          <PillButton
            onClick={() =>
              question(
                `Remove ${p.title}?`,
                "Its saves and settings stay where they are, and Rift backs the saves up first. Your files are not touched.",
                "Remove",
                () => ipc.removeProject(p.id).catch(complain),
              )
            }
          >
            Remove
          </PillButton>
        )}
      </div>

      {can && details.missing && <p className="text-gold">{details.missing}</p>}
      {!p.installed && p.refusal && <p className="text-mid">Rift cannot install it. {p.refusal}</p>}

      {details && (
        <>
          <Facts
            facts={[
              ["By", p.owner],
              [MAKINGS[p.making], METHODS[p.making]],
              ["Maintenance", details.archived ? "Archived by the author" : p.published ? `Last release ${ago(p.published)}` : "Unknown"],
              ["Maturity", `${MATURITIES[p.maturity]}, going by its version and description`],
              ["Version", [p.version, p.published && `${day(p.published)}, ${ago(p.published)}`, p.test && "Test version"].filter(Boolean).join("  ·  ")],
              ["Runs on", systems(p)],
              ["Downloads", p.downloads === null ? "" : `${p.downloads.toLocaleString("en-GB")}${p.moreDownloads ? " in its last 100 releases" : " in all releases"}`],
              ["Installed", details.installedVersion && `${details.installedVersion}${details.system ? `  ·  ${SYSTEMS[details.system]}` : ""}`],
              ...details.builds.map((b): [string, string] => [
                b.system === "linux" ? "Linux" : "Windows",
                b.refusal || `${b.file}  ·  ${bytes(b.size)}`,
              ]),
              ["Setup", p.port ? "Rift has its own guide for it" : p.described ? "Has a setup file, so Rift can set it up for you" : "Has no setup file, so it asks for what it needs itself"],
              ["Licence", details.licence || (p.stars || p.published ? "It names none" : "")],
              ["GitHub stars", details.stars ? details.stars.toLocaleString("en-GB") : ""],
              ["Source", details.website.replace("https://", "")],
            ]}
          />
          <Section title="Plays">
            {p.games.map((g) => (
              <Line
                key={g.id}
                text={g.title}
                note={EVIDENCE[g.evidence]}
                state={g.id === chosen && p.games.length > 1 && <Icon name="check" className="size-15 text-accent" />}
                onClick={() => setChosen(g.id)}
              />
            ))}
          </Section>
          <Section title="Your score">
            <YourScore project={p} then={then} />
          </Section>
          <Community project={p} played={p.installed ? { system: details.system ?? "", version: details.installedVersion } : null} ask={ask} then={then} />
          <Section title="Which game">
            {p.installed &&
              details.editions.length > 1 &&
              details.editions.map((e) => (
                <Line
                  key={e.id}
                  text={e.name}
                  note={e.console}
                  state={e.id === (edition || details.edition) && <Icon name="check" className="size-15 text-accent" />}
                  onClick={() => setEdition(e.id)}
                />
              ))}
          </Section>
          <Section title={p.installed ? "Your files" : "What it asks for"}>
            {details.inputs.map((input) => (
              <Input key={input.id} input={input} id={p.id} installed={!!can} then={then} />
            ))}
          </Section>
          <Section title="Extras">
            {can &&
              details.options.map((o) => {
                const turn = (on: boolean) => then(ipc.changeProject(p.id, { type: "option", id: o.id, on }));
                return (
                  <Line
                    key={o.id}
                    text={o.label}
                    note={[o.note, o.licence && `Licence: ${o.licence}`].filter(Boolean).join("  ·  ")}
                    state={o.required ? "Needed" : o.on ? "On" : "Off"}
                    onClick={() => {
                      if (o.required && o.on) return;
                      if (o.on || !o.licence) return void turn(!o.on);
                      ask(
                        <Sheet
                          title={o.label}
                          onClose={close}
                          actions={
                            <>
                              <PillButton primary onClick={() => (close(), turn(true))}>
                                I accept
                              </PillButton>
                              {o.licenceUrl && <PillButton onClick={() => ipc.openProjectPage(p.id, o.id).catch(complain)}>Read it</PillButton>}
                              <PillButton onClick={close}>Cancel</PillButton>
                            </>
                          }
                        >
                          <p>This part comes under its own licence: {o.licence}.</p>
                        </Sheet>,
                      );
                    }}
                  />
                );
              })}
          </Section>
          {can &&
            groups.map((group) => (
              <Section key={group} title={group || "Settings"}>
                {settings
                  .filter((s) => s.group === group)
                  .map((s) => (
                    <Setting key={s.id} setting={s} id={p.id} ask={ask} then={then} />
                  ))}
              </Section>
            ))}
          {can && !advanced && details.settings.some((s) => s.advanced) && (
            <Line text="Show advanced settings" note="" state="" onClick={() => setAdvanced(true)} />
          )}
          <Section title="Folders">
            {can && (
              <>
                {details.folder && (
                  <Line text="Folder" note={details.folder} state="Open" onClick={() => ipc.openProjectFolder(p.id).catch(complain)} />
                )}
                {details.actions.map((a) => {
                  const act = () => then(ipc.actOnProject(p.id, a.id));
                  return (
                    <Line
                      key={a.id}
                      text={a.label}
                      note={a.help}
                      state={a.clears ? "Empty…" : "Open"}
                      onClick={() => (a.clears ? question(`${a.label}?`, a.help || "This empties the folder.", "Empty", act) : act())}
                    />
                  );
                })}
              </>
            )}
          </Section>
          <Section title="Saves">
            {p.installed && details.saves > 0 && (
              <Line
                text="Back up now"
                note="Rift also does this before and after you play, and before an update"
                state={plural(details.saves, "file", "files")}
                onClick={() => then(ipc.backUpSaves(port))}
              />
            )}
            {p.installed &&
              backups.slice(0, every ? undefined : FEW).map((b) => (
                <Line
                  key={b.id}
                  text={when(b.created)}
                  note={`${b.reason}  ·  ${plural(b.files, "file", "files")}  ·  ${bytes(b.bytes)}`}
                  state="Restore…"
                  onClick={() =>
                    question(
                      "Restore this backup?",
                      `${p.title} gets its saves back as they were on ${when(b.created)}. The ones it has now are backed up first.`,
                      "Restore",
                      () => then(ipc.restoreSaves(port, b.id)),
                    )
                  }
                />
              ))}
            {p.installed && !every && backups.length > FEW && (
              <Line text={`Show all ${backups.length}`} note="" state="" onClick={() => setEvery(true)} />
            )}
          </Section>
          {details.notes && <p className="text-small leading-[1.5] whitespace-pre-line text-dim">{details.notes}</p>}
        </>
      )}
    </div>
  );
}

function Input(props: { input: InputView; id: string; installed: boolean; then: (work: Promise<void>) => void }) {
  const { input, id, installed, then } = props;
  const choose = (folder: boolean) => then(ipc.chooseProjectInput(id, input.id, folder));
  const note = [
    input.path || input.help,
    input.check?.text,
    !input.path && input.extensions.length > 0 && input.extensions.map((e) => `.${e.replace(/^\./, "")}`).join(" "),
  ];
  const bad = input.check?.verdict === "refused";
  const state = input.path && !bad ? <Icon name="check" className="size-15 text-good" /> : input.required ? "Needed" : "Optional";
  const text = `${input.label}${bad ? "  ·  not accepted" : ""}`;
  if (!installed) {
    return (
      <div className="mt-6">
        <div className="flex justify-between gap-10">
          <span>{input.label}</span>
          <span className="text-small text-dim">{input.check?.verdict === "accepted" ? "Found in library" : bad ? "Incompatible copy" : input.required ? "Needed" : "Optional"}</span>
        </div>
        <div className="mt-2 text-small leading-[1.4] text-dim">{note.filter(Boolean).join("  ·  ")}</div>
      </div>
    );
  }
  return (
    <>
      <Line text={text} note={note.filter(Boolean).join("  ·  ")} state={state} onClick={() => choose(!input.file)} />
      {(input.folder && input.file) || input.path ? (
        <div data-row className="mt-4 flex gap-8 pl-10">
          {input.folder && input.file && <PillButton onClick={() => choose(true)}>Choose a folder</PillButton>}
          {input.path && (
            <PillButton onClick={() => then(ipc.changeProject(id, { type: "input", id: input.id, path: null }))}>Do not use it</PillButton>
          )}
        </div>
      ) : null}
    </>
  );
}

function Setting(props: { setting: SettingView; id: string; ask: Ask; then: (work: Promise<void>) => void }) {
  const { setting: s, id, ask, then } = props;
  const close = () => ask(null);
  const set = (value: string) => then(ipc.changeProject(id, { type: "setting", id: s.id, value }));
  const open = () => {
    if (s.slider) return ask(<SliderSheet setting={s} onDone={(value) => (close(), set(value))} onClose={close} />);
    if (s.bindings.length)
      return ask(
        <BindingSheet
          setting={s}
          onDone={async (changed) => {
            close();
            // One after another: they are in the same file.
            for (const [key, value] of changed) await ipc.changeProject(id, { type: "binding", key, value }).catch(complain);
            then(Promise.resolve());
          }}
          onClose={close}
        />,
      );
    // Two choices need no list.
    if (s.choices.length === 2 && s.choices.includes(s.value)) return set(s.choices.find((c) => c !== s.value)!);
    ask(
      <Sheet title={s.label} onClose={close} actions={<PillButton onClick={close}>Cancel</PillButton>}>
        {s.help && <p className="mb-8">{s.help}</p>}
        {s.choices.map((c) => (
          <Line
            key={c}
            text={c}
            note=""
            state={c === s.value && <Icon name="check" className="size-15 text-accent" />}
            onClick={() => (close(), set(c))}
          />
        ))}
      </Sheet>,
    );
  };
  if (!s.enabled) return null;
  return <Line text={s.label} note={s.help} state={s.bindings.length ? "Change…" : s.value} onClick={open} />;
}

function SliderSheet({ setting: s, onDone, onClose }: { setting: SettingView; onDone: (value: string) => void; onClose: () => void }) {
  const { min, max, step } = s.slider!;
  const start = Number.parseFloat(s.value);
  const [value, setValue] = useState(Number.isFinite(start) ? start : min);
  // Steps of 0.1 do not add up exactly.
  const move = (by: number) => setValue((v) => Number(Math.min(max, Math.max(min, v + by * (step || 1))).toFixed(6)));
  return (
    <Sheet
      title={s.label}
      onClose={onClose}
      actions={
        <>
          <PillButton disabled={value <= min} onClick={() => move(-1)}>
            Less
          </PillButton>
          <PillButton disabled={value >= max} onClick={() => move(1)}>
            More
          </PillButton>
          <PillButton primary onClick={() => onDone(String(value))}>
            Save
          </PillButton>
          <PillButton onClick={onClose}>Cancel</PillButton>
        </>
      }
    >
      {s.help && <p className="mb-12">{s.help}</p>}
      <div className="tabular mb-8 text-large font-semibold text-text">{value}</div>
      <ProgressLine value={max > min ? (value - min) / (max - min) : 0} />
    </Sheet>
  );
}

const INPUT = "h-34 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text placeholder:text-dim focus:border-accent";

function BindingSheet(props: { setting: SettingView; onDone: (changed: [string, string][]) => void; onClose: () => void }) {
  const { bindings, label, help } = props.setting;
  const [values, setValues] = useState(() => Object.fromEntries(bindings.map((b) => [b.key, b.value])));
  const changed = bindings.filter((b) => values[b.key] !== b.value).map((b): [string, string] => [b.key, values[b.key]!]);
  return (
    <Sheet
      title={label}
      onClose={props.onClose}
      actions={
        <>
          <PillButton primary disabled={!changed.length} onClick={() => props.onDone(changed)}>
            Save
          </PillButton>
          <PillButton onClick={props.onClose}>Cancel</PillButton>
        </>
      }
    >
      {help && <p className="mb-8">{help}</p>}
      <div className="grid gap-8">
        {bindings.map((b) => (
          <label key={b.key} className="grid grid-cols-[calc(var(--spacing)*150)_1fr] items-center gap-10">
            <span className="text-small">{b.label}</span>
            <input
              data-nav
              className={INPUT}
              spellCheck={false}
              value={values[b.key]}
              onChange={(e) => setValues({ ...values, [b.key]: e.target.value })}
            />
          </label>
        ))}
      </div>
    </Sheet>
  );
}

/** What GitHub is asked with. */
export function AccountSheet({ onClose }: { onClose: () => void }) {
  const { account, tool } = useRift((s) => s.projects);
  const [token, setToken] = useState("");
  const [error, setError] = useState("");
  const use = (work: Promise<void>) => work.then(onClose, (why) => setError(String(why)));
  return (
    <Sheet
      title="Find native games"
      onClose={onClose}
      actions={
        <>
          {tool && (
            <PillButton primary={!token} onClick={() => use(ipc.signInProjects("tool"))}>
              Use the GitHub tool’s account
            </PillButton>
          )}
          <PillButton primary={!!token} disabled={!token} onClick={() => use(ipc.signInProjects("token", token))}>
            Use this token
          </PillButton>
          <PillButton onClick={() => use(account === "none" ? ipc.searchProjects() : ipc.signInProjects("none"))}>
            {account === "none" ? "Look without an account" : "Forget the account"}
          </PillButton>
          <PillButton onClick={onClose}>Cancel</PillButton>
        </>
      }
    >
      <p>
        GitHub answers only a few questions without an account, enough for the best known projects. With one, Rift can look at
        thousands. The first time takes an hour or two in the background, later ones only look at what is new.
      </p>
      <p className="mt-10">
        Rift only reads what is public. A token needs no permissions. It is kept in a file only you can read and sent to GitHub
        alone.{account !== "none" && ` Rift now uses ${account === "tool" ? "the GitHub tool’s account" : "your token"}.`}
      </p>
      <input
        data-nav
        type="password"
        aria-label="GitHub token"
        placeholder="GitHub token, if you want to use one"
        maxLength={255}
        value={token}
        onChange={(event) => setToken(event.target.value)}
        className={`${INPUT} mt-14`}
      />
      {error && <p className="mt-10 text-bad">{error}</p>}
    </Sheet>
  );
}
