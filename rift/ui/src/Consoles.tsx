import { useEffect, useState } from "react";
import type { ConsoleSetup } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { plural } from "./format";
import * as ipc from "./ipc";
import { Facts, Section, SplitPage, SplitRow } from "./Split";
import { toast, useRift } from "./store";

/** The consoles of a folder library: where their games are and what plays them. */
export function ConsolesPage({ onAdd, onEmulators, onClose }: { onAdd: () => void; onEmulators: () => void; onClose: () => void }) {
  const revision = useRift((s) => s.revision);
  const refreshing = useRift((s) => s.refreshing);
  const [consoles, setConsoles] = useState<ConsoleSetup[] | null>(null);
  const [id, setId] = useState("");
  const [asking, setAsking] = useState<"" | "program" | "remove">("");
  useEffect(() => {
    let now = true;
    ipc.consoleSetups().then((next) => now && setConsoles(next));
    return () => {
      now = false;
    };
  }, [revision]);
  const current = consoles?.find((c) => c.id === id) ?? consoles?.[0];
  const close = () => setAsking("");
  const run = (work: Promise<unknown>) => void work.catch((why) => toast(String(why)));
  return (
    <>
      <SplitPage
        title="Consoles"
        facts={[consoles ? plural(consoles.length, "console", "consoles") : ""]}
        tools={
          <>
            <PillButton onClick={onAdd}>Add games…</PillButton>
            <PillButton onClick={onEmulators}>Manage emulators</PillButton>
          </>
        }
        rows={consoles?.map((c) => (
          <SplitRow key={c.id} current={c === current} onSelect={() => setId(c.id)}>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-medium leading-tight font-semibold">{c.name}</span>
              <span className="mt-2 block truncate text-small text-dim">{playedBy(c)}</span>
            </span>
            <span className={`text-small ${c.problem ? "text-gold" : "text-mid"}`}>{c.problem ? "Unavailable" : plural(c.games, "game", "games")}</span>
          </SplitRow>
        ))}
        selected={current?.id ?? ""}
        onClose={onClose}
      >
        {current ? (
          <div className="flex flex-col gap-18 pt-6 pb-24">
            <h2 className="font-display text-title leading-tight font-bold">{current.name}</h2>
            {current.problem && <p className="text-gold">{current.problem}</p>}
            <Facts
              facts={[
                ["Folder", current.folder],
                ["Games", String(current.games)],
                ["Played by", playedBy(current)],
                ["Options", current.program ? current.arguments : ""],
              ]}
            />
            <Section title="Folder">
              <p className="mb-8 text-small leading-[1.5] text-mid">After you move the games, choose where they are now. They keep their progress.</p>
              <div data-row>
                <PillButton disabled={refreshing} onClick={() => run(ipc.moveConsole(current.id))}>
                  Choose the folder…
                </PillButton>
              </div>
            </Section>
            <Section title="Emulator">
              <p className="mb-8 text-small leading-[1.5] text-mid">
                {current.usual
                  ? `Rift installs, updates and starts ${current.usual} for this console. You can use a program of your own instead, such as RetroArch.`
                  : "Rift has no emulator for this console, so it starts a program of your own."}
              </p>
              <div data-row className="flex flex-wrap gap-8">
                <PillButton disabled={refreshing} onClick={() => setAsking("program")}>
                  {current.program ? "Change the program…" : "Use my own program…"}
                </PillButton>
                {current.usual && current.emulator !== current.usual && (
                  <PillButton disabled={refreshing} onClick={() => run(ipc.setConsoleProgram(current.id, "", ""))}>
                    Use {current.usual}
                  </PillButton>
                )}
              </div>
            </Section>
            <div data-row>
              <PillButton disabled={refreshing} onClick={() => setAsking("remove")}>
                Remove from library…
              </PillButton>
            </div>
          </div>
        ) : (
          <p className="pt-6 leading-[1.5] text-mid">{consoles ? "There are no consoles yet. Add a folder with games." : ""}</p>
        )}
      </SplitPage>
      {current && asking === "program" && <Program console={current} onClose={close} />}
      {current && asking === "remove" && (
        <Sheet
          title={`Remove ${current.name}?`}
          onClose={close}
          actions={
            <>
              <PillButton
                primary
                onClick={() => {
                  close();
                  run(ipc.removeConsole(current.id));
                }}
              >
                Remove
              </PillButton>
              <PillButton onClick={close}>Cancel</PillButton>
            </>
          }
        >
          <p>
            {plural(current.games, "game leaves", "games leave")} the library. The files, saves and emulator stay, and your progress comes back when you
            add the same folder again.
          </p>
        </Sheet>
      )}
    </>
  );
}

const playedBy = (c: ConsoleSetup) => (c.program ? c.program.split(/[\\/]/).at(-1)! : c.emulator || "No emulator");

function Program({ console: c, onClose }: { console: ConsoleSetup; onClose: () => void }) {
  const [program, setProgram] = useState(c.program);
  const [options, setOptions] = useState(c.program ? c.arguments : "{file.path}");
  const [error, setError] = useState("");
  const input = "h-34 w-full rounded-button border border-stroke bg-surface-soft px-12 text-left text-text placeholder:text-dim focus:border-accent";
  const save = () => ipc.setConsoleProgram(c.id, program, options).then(onClose, (why) => setError(String(why)));
  return (
    <Sheet
      title={`Play ${c.name} games with`}
      onClose={onClose}
      actions={
        <>
          <PillButton primary disabled={!program} onClick={save}>
            Save
          </PillButton>
          <PillButton onClick={onClose}>Cancel</PillButton>
        </>
      }
    >
      <div className="grid gap-12">
        <label className="block">
          <span className="mb-6 block text-small text-dim">Program</span>
          <button
            data-nav
            onClick={() => void ipc.pickProgram().then((picked) => picked && (setProgram(picked), setError("")))}
            className={`${input} truncate hover:border-accent ${program ? "" : "text-dim"}`}
          >
            {program || "Choose…"}
          </button>
        </label>
        <label className="block">
          <span className="mb-6 block text-small text-dim">Options</span>
          <input data-nav value={options} onChange={(e) => setOptions(e.target.value)} className={input} spellCheck={false} />
        </label>
        <p className="text-small">
          <code>{"{file.path}"}</code> stands for the game. For RetroArch: <code className="wrap-anywhere select-text">{"-L /path/to/core.so {file.path}"}</code>
        </p>
      </div>
      {error && <p className="mt-12 text-bad">{error}</p>}
    </Sheet>
  );
}
