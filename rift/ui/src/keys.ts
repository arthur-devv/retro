// One path for the keyboard and the controller, which Rust turns into keys.
import { useEffect, useRef } from "react";
import { fillScreen } from "./ipc";
import { setByKeys, setPad } from "./hands";
import { current as typing, openField, openTyping, typeFromKeyboard, typeFromPad } from "./typing";

export interface Key {
  key: string;
  repeat: boolean;
}
/** Returns true when it used the key. */
type Handler = (key: Key) => boolean | void;

const handlers: { current: Handler }[] = [];

/** While active, handle keys before anything that became active earlier. */
export function useKeys(handler: Handler, active = true) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    if (!active) return;
    handlers.push(latest);
    return () => void handlers.splice(handlers.indexOf(latest), 1);
  }, [active]);
}

export function press(key: Key): boolean {
  return handlers.toReversed().some((handler) => handler.current(key));
}

const field = () => {
  const at = document.activeElement;
  return at instanceof HTMLInputElement || at instanceof HTMLTextAreaElement || at instanceof HTMLSelectElement ? at : null;
};

/** Which of its controls a dialog or a menu is on. Arrow keys move it. */
export function moveFocus(within: HTMLElement | null, step: number) {
  const controls = [...(within?.querySelectorAll<HTMLElement>("[data-nav]:not(:disabled)") ?? [])];
  if (!controls.length) return;
  const at = controls.indexOf(document.activeElement as HTMLElement);
  const next = at < 0 ? (step > 0 ? 0 : controls.length - 1) : Math.min(controls.length - 1, Math.max(0, at + step));
  controls[next]!.focus({ preventScroll: true });
  controls[next]!.scrollIntoView({ block: "nearest" });
}

/** Arrow keys, accept and cancel for a dialog, menu or panel. A modal one lets no other key through. */
export function useFocusKeys(ref: React.RefObject<HTMLElement | null>, close: () => void, modal = false) {
  useKeys(({ key, repeat }) => {
    if (key === "ArrowDown" || key === "ArrowRight") moveFocus(ref.current, 1);
    else if (key === "ArrowUp" || key === "ArrowLeft") moveFocus(ref.current, -1);
    else if (isAccept(key)) {
      const at = document.activeElement;
      if (!repeat && at instanceof HTMLElement && ref.current?.contains(at)) at.click();
    } else if (isCancel(key)) {
      if (!repeat) close();
    } else return modal;
    return true;
  });
}

export const isAccept = (key: string) => key === "Enter";
export const isCancel = (key: string) => key === "Escape" || key === "Backspace";

/** Your own shortcuts: what to hear for a key, or empty for one that lost its action. */
let meanings: Record<string, string> = {};
export const setMeanings = (map: Record<string, string>) => void (meanings = map);
export const meaning = (key: string) => meanings[key] ?? key;

export function pressFromPad(key: string) {
  setPad(true);
  // While the keyboard is open, no button is a shortcut.
  if (typing()) return typeFromPad(key);
  const filling = field();
  const search = key === "h" || key === "/";
  if (filling && !(filling instanceof HTMLSelectElement) && (key === "Enter" || search) && openField(filling)) return;
  if (search && openTyping()) {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  }
  // One the arrow keys lead to is left with them, so this closes what it is in.
  else if (filling && !("nav" in filling.dataset) && (key === "Enter" || key === "Escape")) filling.blur();
  else {
    if (key.startsWith("Arrow")) setByKeys(true);
    // The buttons keep working whatever the keyboard does.
    press({ key: meaning(key) || key, repeat: false });
  }
}

export function listenToKeyboard() {
  addEventListener("pointerdown", () => {
    setPad(false);
    setByKeys(false);
  }, true);
  addEventListener("keydown", (event) => {
    setPad(false);
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    // Wherever you are, also while you type.
    if (event.key === "F11") {
      event.preventDefault();
      if (!event.repeat) void fillScreen().catch(() => {});
      return;
    }
    if (typing()) {
      event.preventDefault();
      return typeFromKeyboard(event.key);
    }
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    if (field()) {
      // The field keeps its keys, apart from leaving it.
      if (key === "Escape" && !event.defaultPrevented) {
        event.preventDefault();
        field()!.blur();
      }
      return;
    }
    const means = meaning(key);
    if (means.startsWith("Arrow")) setByKeys(true);
    if (!means || press({ key: means, repeat: event.repeat }) || key === "Tab" || key === "Backspace") event.preventDefault();
  });
}
