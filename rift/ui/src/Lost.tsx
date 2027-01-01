import { useCallback, useEffect, useState } from "react";
import type { LostGame } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { lastPlayed, playTime, plural, STATUS_LABELS } from "./format";
import * as ipc from "./ipc";
import { Cover } from "./Native";
import { Facts, Line, Section, SplitPage, SplitRow } from "./Split";
import { everything, toast, useGame, useQuery, useRift } from "./store";
import { useTyping } from "./typing";

/** How many games to list when you look for one yourself. */
const MANY = 40;

/** Games you played whose file is gone, and what they could be called now. */
export function LostPage({ onClose }: { onClose: () => void }) {
  const revision = useRift((s) => s.revision);
  const consoles = useRift((s) => s.consoles);
  const [lost, setLost] = useState<LostGame[] | null>(null);
  const [id, setId] = useState("");
  const [choosing, setChoosing] = useState(false);
  /** The game to give it all to, until you agree. */
  const [target, setTarget] = useState("");
  useEffect(() => {
    let now = true;
    ipc.lostGames().then((next) => now && setLost(next));
    return () => {
      now = false;
    };
  }, [revision]);
  const current = lost?.find((l) => l.id === id) ?? lost?.[0];
  const run = (work: Promise<void>) => void work.catch((why) => toast(String(why)));
  const nameOf = (console: string) => consoles.find((c) => c.shortName === console)?.name ?? console;
  const same = current?.matches.filter((m) => m.sameFile).length ?? 0;
  const back = useCallback(() => setChoosing(false), []);
  return (
    <>
      <SplitPage
        title="Moved or Renamed"
        facts={[lost ? (lost.length ? `${plural(lost.length, "game", "games")} with progress, but without a file` : "Every game you played is where it was") : "Comparing files…"]}
        tools={<PillButton onClick={() => void ipc.refresh()}>Refresh library</PillButton>}
        rows={lost?.map((l) => (
          <SplitRow key={l.id} current={l === current} onSelect={() => setId(l.id)}>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-medium leading-tight font-semibold">{l.title}</span>
              <span className="mt-2 block truncate text-small text-dim">{nameOf(l.console)}</span>
            </span>
            <span className="text-small text-mid">{l.matches.some((m) => m.sameFile) ? "Found" : l.matches.length ? "Maybe found" : ""}</span>
          </SplitRow>
        ))}
        selected={current?.id ?? ""}
        onClose={onClose}
      >
        {current ? (
          <div className="flex flex-col gap-16 pt-6 pb-24">
            <h2 className="font-display text-title leading-tight font-bold">{current.title}</h2>
            <Facts
              facts={[
                ["It was", current.file],
                ["Console", nameOf(current.console)],
                ["Play time", playTime(current.playTime)],
                ["Last played", lastPlayed(current.lastPlayed)],
                ["Status", STATUS_LABELS[current.status]],
                ["Favourite", current.favorite ? "Yes" : ""],
              ]}
            />
            <Section title="Which game is it now?">
              {same > 1 && <p className="mb-6 text-small text-mid">Several files have the same contents. Choose the one you play.</p>}
              {current.matches.map((m) => (
                <Found key={m.game} id={m.game} note={`${m.file}  ·  ${m.sameFile ? "Same contents" : "Same title, other contents"}`} onPick={setTarget} />
              ))}
              <Line text="Choose another game…" note={`From your ${nameOf(current.console)} games`} state="" onClick={() => setChoosing(true)} />
            </Section>
            <div data-row>
              <PillButton onClick={() => run(ipc.forgetLost(current.id))}>Do not list it</PillButton>
            </div>
            <p className="text-small leading-[1.5] text-dim">If you deleted it, you need not do anything. Its progress is kept and comes back with the file.</p>
          </div>
        ) : (
          <p className="pt-6 leading-[1.5] text-mid">
            Rift knows a game by its file. After you rename or move one, it is listed here, and you can give its progress to the new file.
          </p>
        )}
      </SplitPage>
      {current && choosing && (
        <Chooser
          lost={current}
          onClose={back}
          onPick={(game) => {
            setChoosing(false);
            setTarget(game);
          }}
        />
      )}
      {current && target && (
        <Agree
          lost={current}
          target={target}
          onClose={() => setTarget("")}
          onAgree={() => {
            setTarget("");
            run(ipc.reconnectGame(current.id, target));
          }}
        />
      )}
    </>
  );
}

function Found({ id, note, onPick }: { id: string; note: string; onPick: (id: string) => void }) {
  const game = useGame(id);
  if (!game) return null;
  return <Line text={[game.title, game.version].filter(Boolean).join("  ·  ")} note={note} state="Use…" onClick={() => onPick(id)} />;
}

function Agree({ lost, target, onClose, onAgree }: { lost: LostGame; target: string; onClose: () => void; onAgree: () => void }) {
  const game = useGame(target);
  if (!game) return null;
  const played = game.playCount > 0 || game.favorite || game.status !== "unplayed";
  return (
    <Sheet
      title={`Is this ${lost.title}?`}
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={onAgree}>
            Yes, give it the progress
          </PillButton>
          <PillButton onClick={onClose}>Cancel</PillButton>
        </>
      }
    >
      <div className="flex gap-14">
        <Cover id={target} className="h-78 w-52" />
        <p>
          {game.title} gets the favourite, status, play time, cover and native versions of {lost.title}. No file is changed.
          {played && ` It has progress of its own, so both are added together. This cannot be undone.`}
        </p>
      </div>
    </Sheet>
  );
}

function Chooser({ lost, onPick, onClose }: { lost: LostGame; onPick: (id: string) => void; onClose: () => void }) {
  const [search, setSearch] = useState("");
  const games = useRift((s) => s.games);
  const ids = useQuery({ ...everything, console: lost.console, search, sort: "title" });
  useTyping({ label: "Search", text: search, onText: setSearch });
  return (
    <Sheet title={`Which game is ${lost.title}?`} onClose={onClose} actions={<PillButton onClick={onClose}>Cancel</PillButton>}>
      <input
        data-nav
        aria-label="Search"
        placeholder="Search"
        spellCheck={false}
        value={search}
        onChange={(event) => setSearch(event.target.value)}
        onKeyDown={(event) => event.key === "Enter" && event.currentTarget.blur()}
        className="h-36 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text placeholder:text-dim focus:border-accent"
      />
      <div className="mt-8 min-h-200">
        {ids?.slice(0, MANY).map((id) => (
          <Line key={id} text={games.get(id)?.title ?? ""} note={games.get(id)?.version ?? ""} state="" onClick={() => onPick(id)} />
        ))}
        {ids && ids.length > MANY && <p className="mt-8 px-10 text-small text-dim">And {ids.length - MANY} more. Search to find them.</p>}
        {ids?.length === 0 && <p className="mt-8 px-10 text-small text-dim">No game matches.</p>}
      </div>
    </Sheet>
  );
}
