import { useEffect, useState } from "react";
import { buttonOf } from "./buttons";
import * as ipc from "./ipc";
import { ACTIONS, keyAt, pressKey, ROWS, useTypingState } from "./typing";

const KEY = "grid h-34 place-items-center rounded-[calc(var(--spacing)*8)] border text-medium font-medium transition-colors duration-100";

/** Over the lower part, so that what is found stays in view. */
export function Keyboard() {
  const typing = useTypingState();
  const open = !!typing;
  const [map, setMap] = useState<Record<string, string>>({});
  useEffect(() => void (open && ipc.buttonMap().then(setMap)), [open]);
  if (!typing) return null;
  const on = keyAt(typing.at);
  const look = (key: string) => `${KEY} ${key === on ? "border-text bg-accent text-ground-deep" : "border-stroke bg-surface-soft hover:bg-surface-up"}`;
  const hints = (
    [
      ["Enter", "Type"],
      ["f", "Delete"],
      ["t", "Space"],
      ["s", "Clear"],
      ["Escape", "Done"],
    ] as const
  ).flatMap(([key, what]) => (buttonOf(map, key) ? [`${buttonOf(map, key)}  ${what}`] : []));
  return (
    <div className="fixed inset-x-0 bottom-0 z-70 flex justify-center px-20 pb-14">
      <div
        role="dialog"
        aria-label="On-screen keyboard"
        className="w-560 max-w-full animate-pop rounded-panel border border-stroke bg-surface p-12 shadow-[0_12px_40px_#000a]"
      >
        <div className="mb-10 flex h-30 items-center rounded-button border border-accent bg-surface-press px-12 text-medium whitespace-pre">
          <span className="min-w-0 truncate [direction:rtl]">
            <bdi>{typing.text}</bdi>
          </span>
          <span className="h-16 w-2 shrink-0 bg-accent" />
          {!typing.text && <span className="ml-6 text-dim">{typing.label}</span>}
        </div>
        <div className="grid grid-cols-10 gap-5">
          {ROWS.flatMap((row) => [...row]).map((key) => (
            <button key={key} tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={() => pressKey(key)} className={look(key)}>
              {key.toUpperCase()}
            </button>
          ))}
        </div>
        <div className="mt-5 grid grid-cols-4 gap-5">
          {ACTIONS.map((key) => (
            <button key={key} tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={() => pressKey(key)} className={look(key)}>
              {key}
            </button>
          ))}
        </div>
        <div className="mt-8 flex flex-wrap justify-center gap-x-16 text-micro whitespace-pre text-dim">
          {hints.map((hint) => (
            <span key={hint}>{hint}</span>
          ))}
        </div>
      </div>
    </div>
  );
}
