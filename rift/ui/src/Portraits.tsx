import { useState } from "react";
import { PillButton, Sheet } from "./controls";
import * as ipc from "./ipc";
import { ProgressLine } from "./marks";
import { toast, useRift } from "./store";

/** Finding artwork and details: what it does, how far it is, and the key that finds more. */
export function PortraitPrompt({ onClose }: { onClose: () => void }) {
  const { hasKey, busy, progress, status } = useRift((s) => s.portraits);
  const [editing, setEditing] = useState(false);
  const [key, setKey] = useState("");
  const [problem, setProblem] = useState("");
  const asking = editing;
  const save = async () => {
    if (!key.trim()) return;
    try {
      await ipc.setPortraitKey(key);
      setEditing(false);
      setKey("");
      setProblem("");
      ipc.findPortraits();
    } catch (why) {
      setProblem(String(why));
    }
  };
  const close = <PillButton onClick={onClose}>Close</PillButton>;
  return (
    <Sheet
      title="Artwork and details"
      onClose={onClose}
      actions={
        asking ? (
          <>
            <PillButton primary onClick={save}>
              Save key and start
            </PillButton>
            <PillButton
              onClick={() => ipc.openWebsite("https://www.steamgriddb.com/profile/preferences/api").catch((why) => toast(String(why)))}
            >
              Get a key
            </PillButton>
            <PillButton onClick={() => setEditing(false)}>Back</PillButton>
          </>
        ) : busy ? (
          <>
            <PillButton primary onClick={onClose}>
              Continue in background
            </PillButton>
            <PillButton onClick={ipc.stopPortraits}>Stop</PillButton>
          </>
        ) : (
          <>
            <PillButton primary onClick={ipc.findPortraits}>
              Look now
            </PillButton>
            <PillButton onClick={() => setEditing(true)}>{hasKey ? "Change key" : "Add SteamGridDB key"}</PillButton>
            {close}
          </>
        )
      }
    >
      {asking ? (
        <>
          <p>
            SteamGridDB has backgrounds and portrait covers for many games that the free sources lack, above all Nintendo’s. It needs a free key from
            your account there.
          </p>
          <p className="mt-10">Rift then also gets covers for the projects in Discover. Only the names of games are sent.</p>
          <input
            autoFocus
            data-nav
            type="password"
            aria-label="SteamGridDB API key"
            placeholder="SteamGridDB API key"
            maxLength={200}
            value={key}
            onChange={(event) => setKey(event.target.value)}
            onKeyDown={(event) => event.key === "Enter" && save()}
            className="mt-14 h-36 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text placeholder:text-dim focus:border-accent"
          />
          {problem && <p className="mt-10 text-small text-bad">{problem}</p>}
        </>
      ) : (
        <>
          <p>
            Rift recognises your games and gets the covers, backgrounds, logos and details they lack from Wikidata, Wikipedia, libretro
            {hasKey ? ", Steam and SteamGridDB" : " and Steam"}. Your own artwork is never replaced. What is not found is tried again after a month.
          </p>
          {busy && <ProgressLine value={progress} className="mt-14" />}
          {status && <p className="tabular mt-10 truncate text-small">{status}</p>}
        </>
      )}
    </Sheet>
  );
}

/** It takes a while, so the library says how far it is. */
export function PortraitChip({ onOpen }: { onOpen: () => void }) {
  const { busy, progress } = useRift((s) => s.portraits);
  if (!busy) return null;
  return (
    <button onClick={onOpen} className="tabular absolute right-18 bottom-12 z-10 h-32 animate-fade rounded-full bg-surface-up px-14 text-small">
      Finding artwork {Math.round(progress * 100)}%
    </button>
  );
}
