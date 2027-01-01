import { useCallback, useEffect, useState } from "react";
import type { Backup, Game, GameSaves } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { bytes, plural, when } from "./format";
import * as ipc from "./ipc";
import { Line, Section } from "./Split";
import { toast, useRift } from "./store";

/** How many backups to list before you ask for all. */
const FEW = 5;

/** What an emulator has saved for a game, and the copies Rift made of it. */
export function SavesSheet({ game, onClose }: { game: Game; onClose: () => void }) {
  const automatic = useRift((s) => s.emulators.backUpSaves);
  const [saves, setSaves] = useState<GameSaves | null>();
  const [every, setEvery] = useState(false);
  const [restoring, setRestoring] = useState<Backup | null>(null);
  const load = useCallback(() => void ipc.gameSaves(game.id).then(setSaves), [game.id]);
  useEffect(load, [load]);
  const then = (work: Promise<void>) => work.catch((why) => toast(String(why))).finally(load);
  if (saves === undefined) return null;

  const close = <PillButton onClick={onClose}>Close</PillButton>;
  const reason = saves ? saves.unavailable : "Rift knows only the saves of the emulators it manages. This game starts with a command of its own.";
  if (!saves || reason) {
    return (
      <Sheet title={`Saves of ${game.title}`} onClose={onClose} actions={close}>
        {reason}
      </Sheet>
    );
  }
  const whose = saves.shared ? `all your ${saves.emulator} games` : game.title;
  if (restoring) {
    return (
      <Sheet
        key="restore"
        title="Restore this backup?"
        onClose={() => setRestoring(null)}
        actions={
          <>
            <PillButton
              primary
              onClick={() => {
                setRestoring(null);
                then(ipc.restoreGame(game.id, restoring.id));
              }}
            >
              Restore
            </PillButton>
            <PillButton onClick={() => setRestoring(null)}>Cancel</PillButton>
          </>
        }
      >
        The saves of {whose} go back to how they were on {when(restoring.created)}. The ones you have now are backed up first.
        {saves.shared && " What you did in another of these games since then goes back as well."}
      </Sheet>
    );
  }
  return (
    <Sheet
      key="list"
      title={saves.shared ? `Saves of ${saves.emulator}` : `Saves of ${game.title}`}
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={() => then(ipc.backUpGame(game.id))}>
            Back up now
          </PillButton>
          {close}
        </>
      }
    >
      <p>
        {saves.files ? `${plural(saves.files, "file", "files")} found.` : "There are no saves yet."}
        {saves.shared && ` ${saves.emulator} keeps the saves of its games together, so a backup has all of them.`} Save states are not backed up.
      </p>
      <div className="mt-10">
        <Line
          text="Back up before and after playing"
          note="For every game you play in an emulator Rift manages"
          state={automatic ? "On" : "Off"}
          onClick={() => void ipc.setBackUpSaves(!automatic)}
        />
      </div>
      <div className="mt-16">
        <Section title="Backups">
          {saves.backups.slice(0, every ? undefined : FEW).map((b) => (
            <Line
              key={b.id}
              text={when(b.created)}
              note={`${b.reason}  ·  ${plural(b.files, "file", "files")}  ·  ${bytes(b.bytes)}`}
              state="Restore…"
              onClick={() => setRestoring(b)}
            />
          ))}
          {!every && saves.backups.length > FEW && <Line text={`Show all ${saves.backups.length}`} note="" state="" onClick={() => setEvery(true)} />}
        </Section>
      </div>
    </Sheet>
  );
}
