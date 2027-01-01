import { windows } from "./platform";
import { useEffect, useRef, useState, type ReactNode } from "react";
import type { Game, PortView, WindowsRunner } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { toast } from "./store";

const LINUX: WindowsRunner = { runner: "linux", name: "Directly, it is a Linux program", path: "" };

/** "My Game" for /games/My Game/game.exe, as programs seldom have the name. */
export function titleOf(program: string): string {
  const parts = program.split(/[\\/]/).filter(Boolean);
  const file = (parts.at(-1) ?? "").replace(/\.(exe|bat|msi|sh|appimage|x86_64|x86)$/i, "");
  const folder = parts.at(-2) ?? "";
  const plain = /^(bin|bin64|x64|win64|linux|build|release|games?|apps?|applications|downloads|desktop|opt|home|documents)$/i;
  const name = !folder || plain.test(folder) || parts.length < 4 ? file : folder;
  return name.replace(/_/g, " ").trim();
}

/** Link a port or a recompilation you installed to a game you have, or add it as a game of its own. */
export function AddNative(props: { game?: Game; ports?: PortView[]; onClose: () => void; onAdded: (id: string) => void }) {
  const { game, ports = [], onClose, onAdded } = props;
  const [runners, setRunners] = useState<WindowsRunner[]>([]);
  const [program, setProgram] = useState("");
  const [name, setName] = useState(game ? (ports[0]?.name ?? `${game.title} (native)`) : "");
  const [args, setArgs] = useState("");
  const [runner, setRunner] = useState(0);
  const [error, setError] = useState("");
  const choosing = useRef(false);
  const choices = windows ? runners : [LINUX, ...runners];
  useEffect(() => void ipc.windowsRunners().then(setRunners), []);

  const choose = async () => {
    // One file dialog at a time: the window behind it still takes keys.
    if (choosing.current) return;
    choosing.current = true;
    const picked = await ipc.pickProgram().finally(() => (choosing.current = false));
    if (!picked) return;
    setProgram(picked);
    if (!game && !name.trim()) setName(titleOf(picked));
    setError("");
    if (windows) return;
    const windowsFile = /\.(exe|bat|msi)$/i.test(picked);
    if (windowsFile !== (runner > 0)) setRunner(windowsFile && runners.length ? 1 : 0);
  };
  const add = () => {
    const { runner: how, path } = choices[runner] ?? LINUX;
    const added = game
      ? ipc.addNative({ game: game.id, name, program, arguments: args, runner: how, proton: path }).then(() => game.id)
      : ipc.addOwn({ title: name, program, arguments: args, runner: how, proton: path });
    added.then(onAdded, (why) => setError(String(why)));
  };
  const input = "h-34 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text placeholder:text-dim focus:border-accent";
  return (
    <Sheet
      title={game ? `Add a native version of ${game.title}` : "Add a PC game"}
      onClose={onClose}
      actions={
        <>
          <PillButton primary disabled={!choices[runner] || !program || !name.trim()} onClick={add}>
            Add
          </PillButton>
          <PillButton onClick={onClose}>Cancel</PillButton>
        </>
      }
    >
      <p>
        {game
          ? "Link a port, decompilation or recompilation you have installed. Its saves stay its own: Rift never mixes them with the emulator's."
          : "Choose the program that starts it. It gets a place in your library, with its play time, status and a cover. It stays where it is installed."}
      </p>
      {ports.length > 0 && (
        <div className="mt-14 rounded-button border border-stroke-soft bg-surface-soft px-14 py-10">
          <div className="text-small text-dim">Projects that play this game</div>
          {ports.map((port) => (
            <button
              key={port.website}
              data-nav
              onClick={() => ipc.openWebsite(port.website).catch((why) => toast(String(why)))}
              className="group -mx-6 mt-3 block w-[calc(100%+var(--spacing)*12)] rounded-[calc(var(--spacing)*6)] px-6 py-3 text-left focus:bg-surface-up"
            >
              <span className="flex items-center gap-4 font-semibold text-text group-hover:text-accent">
                {port.name}
                <Icon name="next" className="size-13" />
              </span>
              <span className="block text-small">{port.needs}</span>
            </button>
          ))}
        </div>
      )}
      <div className="mt-14 grid gap-12">
        <Field name="Program">
          <button data-nav onClick={choose} className={`${input} truncate text-left hover:border-accent ${program ? "" : "text-dim"}`}>
            {program || "Choose…"}
          </button>
        </Field>
        <Field name="Name">
          <input data-nav value={name} onChange={(e) => setName(e.target.value)} className={input} spellCheck={false} />
        </Field>
        <Field name="Run it">
          <div className="flex flex-wrap gap-6">
            {choices.map((choice, i) => (
              <button
                key={choice.runner + choice.path}
                data-nav
                aria-pressed={i === runner}
                onClick={() => (setRunner(i), setError(""))}
                className={`h-28 rounded-full border px-11 text-small focus:border-text ${
                  i === runner ? "border-accent bg-accent font-semibold text-ground-deep" : "border-stroke bg-surface-soft hover:bg-surface-up"
                }`}
              >
                {i === 0 ? choice.name : `With ${choice.name}`}
              </button>
            ))}
          </div>
          {!windows && runners.length === 0 && <div className="mt-6 text-small text-dim">Install Proton or Wine to run Windows versions.</div>}
        </Field>
        <Field name="Options">
          <input data-nav value={args} onChange={(e) => setArgs(e.target.value)} placeholder="Optional, such as --fullscreen" className={input} spellCheck={false} />
        </Field>
      </div>
      {error && <p className="mt-12 text-bad">{error}</p>}
    </Sheet>
  );
}

function Field({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[calc(var(--spacing)*76)_1fr] items-baseline gap-10">
      <span className="text-small text-dim">{name}</span>
      <div className="min-w-0">{children}</div>
    </div>
  );
}
