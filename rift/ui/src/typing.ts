// The on-screen keyboard: what it types into, and what its keys do. It opens
// only from a controller, and hears everything while it is open.
import { useEffect, useRef, useSyncExternalStore } from "react";

/** A text field that can be filled in with a controller. */
export interface Target {
  label: string;
  text: string;
  onText: (text: string) => void;
  onOpen?: () => void;
  onClose?: () => void;
  /** Capitals and signs matter, unlike in a search. */
  exact?: boolean;
  /** Not to be shown while you type. */
  secret?: boolean;
  limit?: number;
}
/** Null while a dialog is open that has no field. */
type Slot = { current: Target | null };
const targets: Slot[] = [];
/** What the open keyboard types into. */
let into: Slot = { current: null };

export function register(target: Slot) {
  targets.push(target);
  return () => {
    // Nothing is left to type into.
    if (targets.at(-1) === target || into === target) closeTyping();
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
/** With Shift: the signs that paths, options and keys have. */
const SHIFTED = ["!@#$%^*()+", "QWERTYUIOP", "ASDFGHJKL\"", "ZXCVBNM_./"];
const SIGNS = ["~|<>\\=[]{}", "QWERTYUIOP", "ASDFGHJKL;", "ZXCVBNM,?`"];
const LAYERS = [ROWS, SHIFTED, SIGNS];
export type KeyName = "Space" | "Delete" | "Clear" | "Done" | "Shift" | (string & {});
const SEARCHING: KeyName[] = ["Space", "Delete", "Clear", "Done"];
const WRITING: KeyName[] = ["Shift", ...SEARCHING];
export const actionsOf = (typing: Typing) => (typing.exact ? WRITING : SEARCHING);
export const rowsOf = (typing: Typing) => LAYERS[typing.layer]!;
const COLUMNS = 10;
const LAST = ROWS.length;

/** Below the letters, `column` still says which letter is above. */
export interface Spot {
  row: number;
  column: number;
}
const actionAt = (column: number, actions: number) => Math.floor((column * actions) / COLUMNS);
export const keyAt = (typing: Typing): KeyName => {
  const { row, column } = typing.at;
  const actions = actionsOf(typing);
  return row === LAST ? actions[actionAt(column, actions.length)]! : rowsOf(typing)[row]![column]!;
};

/** Left and right go around, up and down stop at the edge. */
export function step({ row, column }: Spot, key: string, actions = SEARCHING.length): Spot {
  if (key === "ArrowUp") return { row: Math.max(0, row - 1), column };
  if (key === "ArrowDown") return { row: Math.min(LAST, row + 1), column };
  const by = key === "ArrowRight" ? 1 : key === "ArrowLeft" ? -1 : 0;
  if (row < LAST) return { row, column: (column + by + COLUMNS) % COLUMNS };
  if (!by) return { row, column };
  const next = (actionAt(column, actions) + by + actions) % actions;
  return { row, column: Math.ceil((next * COLUMNS) / actions) };
}

export interface Typing {
  label: string;
  text: string;
  at: Spot;
  exact: boolean;
  secret: boolean;
  /** Which of the sets of keys Shift went to. */
  layer: number;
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
  const slot = targets.at(-1);
  return !!slot && openOn(slot);
}
function openOn(slot: Slot): boolean {
  const target = slot.current;
  if (!target || typing) return false;
  target.onOpen?.();
  into = slot;
  set({ label: target.label, text: target.text, at: START, exact: !!target.exact, secret: !!target.secret, layer: 0 });
  return true;
}
export function closeTyping() {
  if (!typing) return;
  set(null);
  const closed = into.current;
  into = { current: null };
  closed?.onClose?.();
}

const TEXT = ["text", "password", "search", "url", "textarea", ""];
/** The keyboard for the field that has the focus. False when that takes no text. */
export function openField(field: HTMLInputElement | HTMLTextAreaElement): boolean {
  if (!TEXT.includes(field.type)) return false;
  // React only hears of a value that was set past it.
  const write = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), "value")!.set!;
  return openOn({
    current: {
      label: field.getAttribute("aria-label") || field.placeholder || field.closest("label")?.textContent || "",
      text: field.value,
      exact: true,
      secret: field.type === "password",
      limit: field.maxLength > 0 ? field.maxLength : 1000,
      onText: (text) => {
        write.call(field, text);
        field.dispatchEvent(new Event("input", { bubbles: true }));
      },
      onClose: () => {
        // Many fields save when they are left.
        field.blur();
        if (field.isConnected && "nav" in field.dataset) field.focus({ preventScroll: true });
      },
    },
  });
}

function write(text: string) {
  const target = into.current;
  if (!typing || !target || text === typing.text || text.length > (target.limit ?? 100)) return;
  set({ ...typing, text });
  target.onText(text);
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
  else if (name === "Shift") set({ ...typing, layer: (typing.layer + 1) % LAYERS.length });
  else {
    write(typing.text + name);
    // A capital is most often the only one. Signs come together.
    if (typing.layer === 1 && /[A-Z]/.test(name)) set({ ...typing, layer: 0 });
  }
}

/** A button of the controller, as the key it stands for. */
export function typeFromPad(key: string) {
  if (!typing) return;
  if (key.startsWith("Arrow")) set({ ...typing, at: step(typing.at, key, actionsOf(typing).length) });
  else if (key === "Enter") pressKey(keyAt(typing));
  else if (key === "q" || key === "e") typing.exact && pressKey("Shift");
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
  else if (key.startsWith("Arrow")) set({ ...typing, at: step(typing.at, key, actionsOf(typing).length) });
  else if ([...key].length === 1) write(typing.text + key);
}
