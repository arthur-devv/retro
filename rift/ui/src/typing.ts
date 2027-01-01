// The on-screen keyboard: what it types into, and what its keys do. It opens
// only from a controller, and hears everything while it is open.
import { useEffect, useRef, useSyncExternalStore } from "react";

/** A text field that can be filled in with a controller. */
export interface Target {
  label: string;
  text: string;
  onText: (text: string) => void;
  onOpen?: () => void;
}
/** Null while a dialog is open that has no field. */
type Slot = { current: Target | null };
const targets: Slot[] = [];

export function register(target: Slot) {
  targets.push(target);
  return () => {
    // Nothing is left to type into.
    if (targets.at(-1) === target) closeTyping();
    targets.splice(targets.indexOf(target), 1);
  };
}

/** The keyboard opens for the field that became active last. */
export function useTyping(target: Target, active = true) {
  const latest = useRef(target);
  latest.current = target;
  useEffect(() => (active ? register(latest) : undefined), [active]);
}

/** What is behind a dialog cannot be typed into. */
export const useNoTyping = () => useEffect(() => register({ current: null }), []);

export const ROWS = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-:&"];
export const ACTIONS = ["Space", "Delete", "Clear", "Done"] as const;
export type KeyName = (typeof ACTIONS)[number] | (string & {});
const COLUMNS = 10;
const LAST = ROWS.length;

/** Below the letters, `column` still says which letter is above. */
export interface Spot {
  row: number;
  column: number;
}
const actionAt = (column: number) => Math.floor((column * ACTIONS.length) / COLUMNS);
export const keyAt = ({ row, column }: Spot): KeyName => (row === LAST ? ACTIONS[actionAt(column)]! : ROWS[row]![column]!);

/** Left and right go around, up and down stop at the edge. */
export function step({ row, column }: Spot, key: string): Spot {
  if (key === "ArrowUp") return { row: Math.max(0, row - 1), column };
  if (key === "ArrowDown") return { row: Math.min(LAST, row + 1), column };
  const by = key === "ArrowRight" ? 1 : key === "ArrowLeft" ? -1 : 0;
  if (row < LAST) return { row, column: (column + by + COLUMNS) % COLUMNS };
  if (!by) return { row, column };
  const next = (actionAt(column) + by + ACTIONS.length) % ACTIONS.length;
  return { row, column: Math.ceil((next * COLUMNS) / ACTIONS.length) };
}

interface Typing {
  label: string;
  text: string;
  at: Spot;
}
const START: Spot = { row: 1, column: 0 };
let typing: Typing | null = null;
const listeners = new Set<() => void>();

function set(next: Typing | null) {
  typing = next;
  listeners.forEach((listener) => listener());
}
export const current = () => typing;
export const useTypingState = () =>
  useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, current);

/** False when there is nothing to type into. */
export function openTyping(): boolean {
  const target = targets.at(-1)?.current;
  if (!target || typing) return false;
  target.onOpen?.();
  set({ label: target.label, text: target.text, at: START });
  return true;
}
export const closeTyping = () => void (typing && set(null));

function write(text: string) {
  if (!typing || text === typing.text || text.length > 100) return;
  set({ ...typing, text });
  targets.at(-1)?.current?.onText(text);
}

/** Whole characters, also those a keyboard composes of two halves. */
const shortened = (text: string) => [...text].slice(0, -1).join("");

export function pressKey(name: KeyName) {
  if (!typing) return;
  if (name === "Done") closeTyping();
  else if (name === "Clear") write("");
  else if (name === "Delete") write(shortened(typing.text));
  // A space at the start would only look like an empty field.
  else if (name === "Space") typing.text && write(`${typing.text} `);
  else write(typing.text + name);
}

/** A button of the controller, as the key it stands for. */
export function typeFromPad(key: string) {
  if (!typing) return;
  if (key.startsWith("Arrow")) set({ ...typing, at: step(typing.at, key) });
  else if (key === "Enter") pressKey(keyAt(typing.at));
  else if (key === "f") pressKey("Delete");
  else if (key === "t") pressKey("Space");
  else if (key === "s") pressKey("Clear");
  else if (["Escape", "Backspace", "h", "/"].includes(key)) closeTyping();
}

/** The real keyboard types into the same field. */
export function typeFromKeyboard(key: string) {
  if (!typing) return;
  if (key === "Enter" || key === "Escape") closeTyping();
  else if (key === "Backspace") pressKey("Delete");
  else if (key === " ") pressKey("Space");
  else if (key.startsWith("Arrow")) set({ ...typing, at: step(typing.at, key) });
  else if ([...key].length === 1) write(typing.text + key);
}
