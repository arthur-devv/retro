// Moving between controls by where they are on screen.

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}
/** Borders can touch, or overlap a little. */
const SLACK = 4;

/** The box an arrow key leads to, or -1. The first of those that are as near. */
export function nearest(from: Box, boxes: Box[], key: string): number {
  let best = -1;
  let least = Infinity;
  boxes.forEach((to, i) => {
    const ahead = {
      ArrowDown: to.top - from.bottom,
      ArrowUp: from.top - to.bottom,
      ArrowRight: to.left - from.right,
      ArrowLeft: from.left - to.right,
    }[key];
    if (ahead === undefined || ahead < -SLACK) return;
    const level = key === "ArrowLeft" || key === "ArrowRight";
    const aside = level ? Math.max(to.top - from.bottom, from.top - to.bottom) : Math.max(0, to.left - from.right, from.left - to.right);
    // Left and right stay in the row.
    if (level && aside >= 0) return;
    const far = Math.max(0, ahead) + (level ? 0 : 2 * aside);
    if (far < least) [best, least] = [i, far];
  });
  return best;
}

/** What can be selected in there, without what a menu over it has. */
export const controlsIn = (view: HTMLElement) =>
  [...view.querySelectorAll<HTMLElement>("[data-nav]:not(:disabled)")].filter((c) => c.offsetParent !== null && !c.closest("[role=listbox]"));
/** A control can stand for the larger thing it is on. */
export const boxOf = (control: HTMLElement): Box => (control.closest("[data-area]") ?? control).getBoundingClientRect();
