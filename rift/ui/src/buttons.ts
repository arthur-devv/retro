// What the controller's buttons are called, and what they do in Rift.
import type { ControllerFamily } from "./bindings";

const BUTTONS: Record<string, string> = {
  a: "A",
  b: "B",
  x: "X",
  y: "Y",
  back: "Back",
  guide: "Guide",
  start: "Start",
  leftstick: "Left stick click",
  rightstick: "Right stick click",
  leftshoulder: "LB",
  rightshoulder: "RB",
  lefttrigger: "LT",
  righttrigger: "RT",
  dpup: "D-pad up",
  dpdown: "D-pad down",
  dpleft: "D-pad left",
  dpright: "D-pad right",
  "lefty-": "Left stick up",
  "lefty+": "Left stick down",
  "leftx-": "Left stick left",
  "leftx+": "Left stick right",
  "righty-": "Right stick up",
  "righty+": "Right stick down",
  "rightx-": "Right stick left",
  "rightx+": "Right stick right",
};
const ORDER = Object.keys(BUTTONS);

/** SDL names the buttons as on an Xbox controller, but A and B as they are labelled. */
const OWN: Record<ControllerFamily, Record<string, string>> = {
  xbox: {},
  playStation: {
    a: "Cross",
    b: "Circle",
    x: "Square",
    y: "Triangle",
    back: "Share",
    guide: "PS",
    start: "Options",
    leftstick: "L3",
    rightstick: "R3",
    leftshoulder: "L1",
    rightshoulder: "R1",
    lefttrigger: "L2",
    righttrigger: "R2",
  },
  nintendo: { back: "−", guide: "Home", start: "+", leftshoulder: "L", rightshoulder: "R", lefttrigger: "ZL", righttrigger: "ZR" },
};
export const buttonName = (button: string, family: ControllerFamily = "xbox") => OWN[family][button] ?? BUTTONS[button] ?? "";
/** Where there is little room. */
export const shortName = (button: string, family: ControllerFamily = "xbox") =>
  OWN[family][button] ?? { leftstick: "LS", rightstick: "RS", dpup: "↑", dpdown: "↓", dpleft: "←", dpright: "→" }[button] ?? buttonName(button, family);

const ACTIONS: [key: string, action: string][] = [
  ["Enter", "Open, play or select"],
  ["Escape", "Go back"],
  ["Backspace", "Go back"],
  ["ArrowUp", "Move up"],
  ["ArrowDown", "Move down"],
  ["ArrowLeft", "Move left"],
  ["ArrowRight", "Move right"],
  ["PageUp", "Page up"],
  ["PageDown", "Page down"],
  ["q", "Previous tab"],
  ["e", "Next tab"],
  ["t", "Filters, or what a game is played with"],
  ["f", "Favourite"],
  ["s", "Sort games, or change a game’s status"],
  ["c", "Change the cover"],
  ["i", "Details"],
  ["h", "Search with the on-screen keyboard"],
  ["/", "Search with the on-screen keyboard"],
  [",", "Settings"],
];

const same = (key: string) => key;
const heard = (map: Record<string, string>, button: string, meaning: typeof same) => map[button] && (meaning(map[button]) || map[button]);

/** The first button that does what a key does, or empty. */
export const buttonOf = (map: Record<string, string>, key: string, meaning = same) => ORDER.find((button) => heard(map, button, meaning) === key) ?? "";

/** Each action that has a button, with its buttons. */
export function buttonActions(map: Record<string, string>, meaning = same): [action: string, buttons: string[]][] {
  const known = ORDER.filter((button) => map[button]);
  const found = new Map<string, string[]>();
  for (const [key, action] of ACTIONS) {
    const buttons = known.filter((b) => heard(map, b, meaning) === key);
    if (buttons.length) found.set(action, [...(found.get(action) ?? []), ...buttons]);
  }
  return [...found];
}

/** What can be done here, as [what the keys are, what they do]. One without a button is left out. */
export type Hint = [keys: string | string[], what: string];
export function hintsFor(hints: Hint[], map: Record<string, string>, meaning = same): { buttons: string[]; what: string }[] {
  return hints.flatMap(([keys, what]) => {
    const buttons = [keys].flat().map((key) => buttonOf(map, key, meaning)).filter(Boolean);
    return buttons.length ? [{ buttons, what }] : [];
  });
}
