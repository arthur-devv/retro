import { useState } from "react";
import type { Game } from "./bindings";
import { PillButton, Sheet } from "./controls";
import * as ipc from "./ipc";
import { toast } from "./store";
import { useTyping } from "./typing";

/** Rename a game you added, or take it off the shelf. */
export function OwnSheet({ game, onClose, onRemoved }: { game: Game; onClose: () => void; onRemoved: () => void }) {
  const [title, setTitle] = useState(game.title);
  const [removing, setRemoving] = useState(false);
  useTyping({ label: "Name", text: title, onText: setTitle });
  const run = (work: Promise<void>, then: () => void) => void work.then(then, (why) => toast(String(why)));
  if (removing) {
    return (
      <Sheet
        key="remove"
        title={`Remove ${game.title}?`}
        onClose={() => setRemoving(false)}
        actions={
          <>
            <PillButton primary onClick={() => run(ipc.removeOwn(game.id), onRemoved)}>
              Remove
            </PillButton>
            <PillButton onClick={() => setRemoving(false)}>Cancel</PillButton>
          </>
        }
      >
        <p>It leaves the library, with its play time and status. Its files and saves stay where they are.</p>
      </Sheet>
    );
  }
  return (
    <Sheet
      key="edit"
      title={`Edit ${game.title}`}
      onClose={onClose}
      actions={
        <>
          <PillButton primary disabled={!title.trim()} onClick={() => run(ipc.renameOwn(game.id, title), onClose)}>
            Save
          </PillButton>
          <PillButton onClick={() => setRemoving(true)}>Remove from library…</PillButton>
          <PillButton onClick={onClose}>Cancel</PillButton>
        </>
      }
    >
      <label className="block">
        <span className="mb-6 block text-small text-dim">Name</span>
        <input
          data-nav
          value={title}
          onChange={(event) => setTitle(event.target.value)}
          spellCheck={false}
          className="h-36 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text focus:border-accent"
        />
      </label>
      <p className="mt-10 text-small">To start it with another program, link that under Play with and unlink this one.</p>
    </Sheet>
  );
}
