import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { ControllerFamily } from "./bindings";
import { buttonName, hintsFor, shortName, type Hint } from "./buttons";
import { usePad } from "./hands";
import * as ipc from "./ipc";
import { meaning } from "./keys";
import { useRift } from "./store";

/** What can be done on each page or dialog that is open. The last one counts. */
const stack: { hints: Hint[] }[] = [];
let shown: Hint[] = [];
const listeners = new Set<() => void>();
function tell() {
  shown = stack.at(-1)?.hints ?? [];
  listeners.forEach((listener) => listener());
}

/** While active, what the buttons do here. */
export function useHints(hints: Hint[], active = true) {
  const mine = useRef({ hints });
  const key = JSON.stringify(hints);
  useEffect(() => {
    if (!active) return;
    const entry = mine.current;
    stack.push(entry);
    tell();
    return () => {
      stack.splice(stack.indexOf(entry), 1);
      tell();
    };
  }, [active]);
  useEffect(() => {
    mine.current.hints = JSON.parse(key);
    tell();
  }, [key]);
}

/** What each button stands for. It is read once, when Rift starts. */
export function useButtonMap() {
  const [map, setMap] = useState<Record<string, string>>({});
  useEffect(() => void ipc.buttonMap().then(setMap), []);
  return map;
}

const SHAPES: Record<string, ReactNode> = {
  Cross: <path d="m4 4 8 8m0-8-8 8" />,
  Circle: <circle cx="8" cy="8" r="4.6" />,
  Square: <path d="M3.8 3.8h8.4v8.4H3.8z" />,
  Triangle: <path d="M8 3.2 13 12H3z" />,
};

/** A button as it looks on the controller. */
export function PadButton({ button, family, long }: { button: string; family: ControllerFamily; long?: boolean }) {
  const name = (long ? buttonName : shortName)(button, family);
  const shape = SHAPES[name];
  return (
    <kbd
      aria-label={name}
      className={`inline-grid h-20 min-w-20 shrink-0 place-items-center border border-stroke bg-surface-up font-sans text-micro leading-none font-semibold text-text ${
        name.length === 1 || shape ? "rounded-full" : "rounded-[calc(var(--spacing)*6)] px-6"
      }`}
    >
      {shape ? (
        <svg viewBox="0 0 16 16" className="size-13 fill-none stroke-current stroke-2" strokeLinejoin="round" strokeLinecap="round">
          {shape}
        </svg>
      ) : (
        name
      )}
    </kbd>
  );
}

/** Below everything while you hold a controller. */
export function HintBar() {
  const pad = usePad();
  const family = useRift((s) => s.controllerFamily);
  const map = useButtonMap();
  const hints = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => shown,
  );
  if (!pad) return null;
  return (
    <footer aria-label="Buttons" className="relative z-80 flex h-34 shrink-0 items-center gap-20 overflow-hidden border-t border-stroke bg-surface px-18 text-small whitespace-nowrap text-mid">
      {hintsFor(hints, map, meaning).map(({ buttons, what }) => (
        <span key={what} className="flex items-center gap-6">
          {buttons.map((button) => (
            <PadButton key={button} button={button} family={family} />
          ))}
          {what}
        </span>
      ))}
    </footer>
  );
}
