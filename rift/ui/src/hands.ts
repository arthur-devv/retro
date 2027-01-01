// Whether you hold a controller right now, or use the mouse and the keyboard.
import { useSyncExternalStore } from "react";

let pad = false;
const listeners = new Set<() => void>();

export function setPad(on: boolean) {
  if (pad === on) return;
  pad = on;
  listeners.forEach((listener) => listener());
}
export const byPad = () => pad;
export const usePad = () =>
  useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, byPad);

/** Arrow keys chose what has the focus, so it is shown and Accept is for it. A click leaves no such mark. */
export function setByKeys(on: boolean) {
  if (on) document.documentElement.dataset.keys = "";
  else delete document.documentElement.dataset.keys;
}
export const byKeys = () => "keys" in document.documentElement.dataset;
