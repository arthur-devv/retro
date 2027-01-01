// What the controller's buttons are called, and what they do in Rift.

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

const ACTIONS: [key: string, action: string][] = [
  ["Enter", "Open, then play"],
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
  ["t", "Filters"],
  ["f", "Favourite"],
  ["s", "Sort games, or change a game’s status"],
  ["c", "Change the cover"],
  ["i", "Details"],
  ["h", "Search with the on-screen keyboard"],
  ["/", "Search with the on-screen keyboard"],
  [",", "Settings"],
];

/** The first button that stands for a key. */
export const buttonOf = (map: Record<string, string>, key: string) => BUTTONS[ORDER.find((button) => map[button] === key) ?? ""] ?? "";

/** Each action that has a button, with its buttons. */
export function buttonActions(map: Record<string, string>, meaning = (key: string) => key): [action: string, buttons: string[]][] {
  const known = ORDER.filter((button) => map[button]);
  const found = new Map<string, string[]>();
  for (const [key, action] of ACTIONS) {
    const buttons = known.filter((b) => (meaning(map[b]!) || map[b]) === key).map((b) => BUTTONS[b]!);
    if (buttons.length) found.set(action, [...(found.get(action) ?? []), ...buttons]);
  }
  return [...found];
}
