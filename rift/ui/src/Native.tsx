import { useCallback, useEffect, useState } from "react";
import type { Action, PortDetails, PortView } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { bytes, plural, when } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { EmulatorState, ProgressLine } from "./marks";
import { Facts, Line, Section, SplitPage, SplitRow } from "./Split";
import { toast, useGame, useRift } from "./store";

const complain = (why: unknown) => toast(String(why));
/** How many backups to list before you ask for all. */
const FEW = 5;

/** Something to agree to first. */
interface Question {
  title: string;
  body: string;
  button: string;
  run: () => void;
}

/** Projects that play a game in your library natively, and all about the selected one. */
export function NativePage({ port, game, onClose }: { port: string; game: string; onClose: () => void }) {
  const all = useRift((s) => s.ports);
  const items = all.items.filter((p) => p.games.length > 0 || p.installed);
  const [id, setId] = useState(port || items[0]?.id);
  const current = items.find((p) => p.id === id) ?? items[0];
  const [question, setQuestion] = useState<Question | null>(null);
  const installed = items.filter((p) => p.installed).length;
  return (
    <>
      <SplitPage
        title="Native Versions"
        facts={[
          `${plural(items.length, "project plays", "projects play")} games in your library`,
          `${installed} installed`,
          all.updates > 0 && plural(all.updates, "update", "updates"),
        ]}
        tools={<PillButton onClick={ipc.checkPorts}>{all.checking ? "Checking…" : "Check for updates"}</PillButton>}
        rows={items.map((p) => (
          <Row key={p.id} port={p} current={p === current} onSelect={() => setId(p.id)} />
        ))}
        selected={current?.id ?? ""}
        onClose={onClose}
      >
        {current ? (
          <Details key={current.id} port={current} startAt={current.id === port ? game : ""} ask={setQuestion} />
        ) : (
          <p className="pt-6 text-mid">Rift knows no native version of a game in your library.</p>
        )}
      </SplitPage>
      {question && (
        <Sheet
          title={question.title}
          onClose={() => setQuestion(null)}
          actions={
            <>
              <PillButton
                primary
                onClick={() => {
                  setQuestion(null);
                  question.run();
                }}
              >
                {question.button}
              </PillButton>
              <PillButton onClick={() => setQuestion(null)}>Cancel</PillButton>
            </>
          }
        >
          <p className="whitespace-pre-line">{question.body}</p>
        </Sheet>
      )}
    </>
  );
}

export function Cover({ id, className }: { id: string; className: string }) {
  const game = useGame(id);
  if (!game?.cover) return <span className={`shrink-0 rounded-[8%] bg-surface-press ${className}`} />;
  return <img src={ipc.picture("poster", id, game.cover, 60)} alt="" className={`shrink-0 rounded-[8%] object-cover ${className}`} />;
}

function Row({ port, current, onSelect }: { port: PortView; current: boolean; onSelect: () => void }) {
  const game = useGame(port.games[0] ?? null);
  return (
    <SplitRow current={current} onSelect={onSelect}>
      <Cover id={port.games[0] ?? ""} className="h-42 w-28" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-medium leading-tight font-semibold">{port.name}</span>
        <span className="mt-2 block truncate text-small text-dim">{game?.title ?? "Its game is not in your library"}</span>
      </span>
      <span className="tabular w-90 truncate text-right text-small text-dim">{port.installedVersion}</span>
      <span className="w-128">
        <EmulatorState emulator={port} />
        {port.progress !== null && <ProgressLine value={port.progress} className="mt-5" />}
      </span>
    </SplitRow>
  );
}

function usePortDetails(port: PortView, game: string): [PortDetails | null, () => void] {
  const [details, setDetails] = useState<PortDetails | null>(null);
  const [asked, setAsked] = useState(0);
  const revision = useRift((s) => s.revision);
  const { id, guided, status } = port;
  useEffect(() => {
    if (!guided || !game) return;
    let current = true;
    ipc.portDetails(id, game).then((next) => current && setDetails(next));
    return () => {
      current = false;
    };
  }, [id, guided, status, game, revision, asked]);
  return [details?.game === game ? details : null, useCallback(() => setAsked((n) => n + 1), [])];
}

function Details({ port: p, startAt, ask }: { port: PortView; startAt: string; ask: (question: Question) => void }) {
  const [chosen, setChosen] = useState(startAt);
  const id = p.games.includes(chosen) ? chosen : (p.games[0] ?? "");
  const game = useGame(id);
  const games = useRift((s) => s.games);
  const running = useRift((s) => s.running);
  const [details, reload] = usePortDetails(p, id);
  const [every, setEvery] = useState(false);

  const change = (action: Action) => ipc.changePort(p.id, action, id);
  const then = (work: Promise<void>) => work.catch(complain).finally(reload);
  const refused = details?.copy.verdict === "refused";
  const install = () => {
    if (!refused) return void change("install");
    ask({
      title: `Install ${p.name} anyway?`,
      body: `${details!.copy.text}\n\nRift will not hand your copy over. ${p.name} will ask you for one it accepts.`,
      button: "Install anyway",
      run: () => change("install"),
    });
  };
  const backups = details?.backups ?? [];
  return (
    <div className="flex flex-col gap-16 pt-6 pb-24">
      <div className="flex items-center gap-14">
        <Cover id={id} className="h-78 w-52" />
        <div className="min-w-0">
          <h2 className="truncate font-display text-title leading-tight font-bold">{p.name}</h2>
          <div className="mt-5">
            <EmulatorState emulator={p} />
          </div>
        </div>
      </div>

      {p.detail && <p className={`tabular whitespace-pre-line ${p.status === "failed" ? "text-bad" : "text-mid"}`}>{p.detail}</p>}
      {p.progress !== null && <ProgressLine value={p.progress} />}

      <div data-row className="flex flex-wrap gap-8">
        {p.canCancel && <PillButton onClick={() => ipc.cancelPort(p.id)}>Cancel</PillButton>}
        {(p.status === "missing" || (p.status === "failed" && !p.installed)) && game && (
          <PillButton primary={!refused} disabled={!details} onClick={install}>
            {p.status === "failed" ? "Retry" : "Install"}
          </PillButton>
        )}
        {p.installed && !p.busy && details?.option === "" && (
          <PillButton primary onClick={() => then(ipc.linkPort(p.id, id))}>
            Use for this game
          </PillButton>
        )}
        {p.installed && !p.busy && details?.option && !running && (
          <PillButton primary onClick={() => ipc.launch(id, details.option)}>
            Play
          </PillButton>
        )}
        {p.status === "updateAvailable" && <PillButton onClick={() => change("update")}>Update</PillButton>}
        <PillButton onClick={() => ipc.openWebsite(p.website).catch(complain)}>Website</PillButton>
        {p.installed && !p.busy && (
          <PillButton
            onClick={() =>
              ask({
                title: `Remove ${p.name}?`,
                body: "Its saves and settings stay where they are, and Rift backs the saves up first. Your game starts in the emulator again.",
                button: "Remove",
                run: () => change("uninstall"),
              })
            }
          >
            Remove
          </PillButton>
        )}
      </div>

      {!p.guided && <p className="text-mid">Rift cannot install this one. Install it yourself, then link it on the game’s page with the + on the Native tab.</p>}

      <Facts
        facts={[
          ["Plays", game ? [game.title, game.version].filter(Boolean).join("  ·  ") : ""],
          ["Needs", p.needs],
          ["Installed", p.guided ? p.installedVersion || "No" : ""],
          ["Latest", p.guided ? p.latestVersion || "Not checked" : ""],
          ["From", p.website.replace("https://", "")],
        ]}
      />

      <Section title="Game">
        {p.games.length > 1 &&
          p.games.map((g) => (
            <Line
              key={g}
              text={games.get(g)?.title ?? ""}
              note={games.get(g)?.version ?? ""}
              state={g === id && <Icon name="check" className="size-15 text-accent" />}
              onClick={() => setChosen(g)}
            />
          ))}
      </Section>

      {details && (
        <>
          <Section title="Will it work">
            <Check met={{ accepted: true, refused: false, unknown: null }[details.copy.verdict]} text="Your copy" note={details.copy.text} />
            {details.needs.map((need) => (
              <Check key={need.name} met={need.met} text={need.name} note={need.detail} />
            ))}
          </Section>
          <Section title="First start">
            <p className="text-small leading-[1.5] text-mid">{details.firstStart}</p>
          </Section>
          <Section title="Saves">
            <Line
              text="Folder"
              note={details.folder}
              state="Open"
              onClick={() => ipc.openPortFolder(p.id).catch(complain)}
            />
            {details.saves > 0 && (
              <Line
                text="Back up now"
                note="Rift also does this before and after you play, and before an update"
                state={plural(details.saves, "file", "files")}
                onClick={() => then(ipc.backUpSaves(p.id))}
              />
            )}
            {details.importable && (
              <Line
                text={`Bring over your ${details.importable.emulator} save`}
                note={`Last changed ${when(details.importable.modified)}`}
                state="Copy…"
                onClick={() =>
                  ask({
                    title: `Copy your ${details.importable!.emulator} save to ${p.name}?`,
                    body: `${details.saves > 0 ? `This replaces the save ${p.name} has now. Rift backs it up first.\n\n` : ""}The emulator’s save is only read. From then on the two go their own ways. Save states cannot be brought over.`,
                    button: "Copy",
                    run: () => then(ipc.importSave(p.id, id)),
                  })
                }
              />
            )}
          </Section>
          <Section title="Backups">
            {backups.slice(0, every ? undefined : FEW).map((b) => (
              <Line
                key={b.id}
                text={when(b.created)}
                note={`${b.reason}  ·  ${plural(b.files, "file", "files")}  ·  ${bytes(b.bytes)}`}
                state="Restore…"
                onClick={() =>
                  ask({
                    title: "Restore this backup?",
                    body: `${p.name} gets its saves back as they were on ${when(b.created)}. The ones it has now are backed up first.`,
                    button: "Restore",
                    run: () => then(ipc.restoreSaves(p.id, b.id)),
                  })
                }
              />
            ))}
            {!every && backups.length > FEW && <Line text={`Show all ${backups.length}`} note="" state="" onClick={() => setEvery(true)} />}
          </Section>
        </>
      )}

      {p.limitations && <p className="text-small leading-[1.5] text-dim">{p.limitations}</p>}
    </div>
  );
}

function Check({ met, text, note }: { met: boolean | null; text: string; note: string }) {
  return (
    <div className="mt-6 flex gap-9">
      <Icon
        name={met === null ? "search" : met ? "check" : "close"}
        className={`mt-2 size-15 ${met === null ? "text-dim" : met ? "text-good" : "text-bad"}`}
      />
      <div className="min-w-0">
        <div>{text}</div>
        <div className="mt-2 text-small leading-[1.4] text-dim">{note}</div>
      </div>
    </div>
  );
}
