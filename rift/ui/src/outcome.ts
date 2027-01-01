// The three things a review can say, and what goes with it.
import type { CommunityRating, Hardware, Outcome } from "./bindings";
import type { IconName } from "./icons";

export const OUTCOMES: Outcome[] = ["great", "problems", "broken"];
interface Look {
  label: string;
  /** Where there is little room. */
  short: string;
  about: string;
  icon: IconName;
  text: string;
  fill: string;
  card: string;
  chosen: string;
}
export const LOOKS: Record<Outcome, Look> = {
  great: {
    label: "Plays great",
    short: "Great",
    about: "Ran smoothly, start to finish",
    icon: "works",
    text: "text-good",
    fill: "bg-good",
    card: "border-good/40 from-good/14",
    chosen: "border-good from-good/30 ring-good/30",
  },
  problems: {
    label: "Has problems",
    short: "Problems",
    about: "Glitches, crashes or slowdowns",
    icon: "warning",
    text: "text-gold",
    fill: "bg-gold",
    card: "border-gold/40 from-gold/14",
    chosen: "border-gold from-gold/30 ring-gold/30",
  },
  broken: {
    label: "Won’t run",
    short: "Won’t run",
    about: "Doesn’t start, or can’t be played",
    icon: "fails",
    text: "text-bad",
    fill: "bg-bad",
    card: "border-bad/40 from-bad/14",
    chosen: "border-bad from-bad/30 ring-bad/30",
  },
};

export const countOf = (r: CommunityRating) => r.great + r.problems + r.broken;
/** What most people say. Between two, the worse one. */
export function mostSay(r: CommunityRating): Outcome {
  const most = Math.max(r.great, r.problems, r.broken);
  return OUTCOMES.findLast((o) => r[o] === most)!;
}
const WORTH: Record<Outcome, number> = { great: 100, problems: 50, broken: 0 };
/** Only to put projects in order. */
export const worthOf = (said: Outcome | CommunityRating) =>
  typeof said === "string" ? WORTH[said] : OUTCOMES.reduce((sum, o) => sum + WORTH[o] * said[o], 0) / (countOf(said) || 1);

/** This computer in one line, as its parts are called in a shop. */
export function specsOf(h: Hardware): string {
  const processor = h.processor
    .replace(/\((R|TM|C)\)/gi, "")
    .replace(/\s+(CPU\s*)?@.*$|\s+\d+-Core Processor|\s+with Radeon.*$|\s+(CPU|Processor)$/gi, "")
    .replace(/\s+/g, " ")
    .trim();
  // The system keeps some of it, so 32 GB look like 31.
  const gigabytes = h.memory / 2 ** 30;
  const memory = gigabytes > 8 ? Math.ceil(gigabytes / 4) * 4 : Math.ceil(gigabytes);
  const graphics = [...new Set(h.graphics.map((g) => g.name))].join(" + ");
  return [processor, graphics, memory > 0 && `${memory} GB RAM`, h.system].filter(Boolean).join(" · ").slice(0, 200);
}
