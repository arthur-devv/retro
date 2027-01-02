import { system, systemName } from "./platform";
import { useEffect, useMemo, useSyncExternalStore, type ReactNode } from "react";
import type { CommunityRating, Outcome, ProjectRow } from "./bindings";
import { PillButton } from "./controls";
import { plural, short } from "./format";
import { Icon, type IconName } from "./icons";
import { countOf, LOOKS, mostSay, worthOf } from "./outcome";
import { freshenRatings, useRift } from "./store";
import { VerdictTag } from "./Verdict";

/* The three things to choose a native version by: rating, downloads and
   whether Rift recommends it.

   A rating is what you said, or else what most people published with a Rift
   account. Without either, GitHub's stars stand in its place, never as a
   verdict: they say how many people follow a project, not how good it is.

   To work on the design, a build with VITE_SAMPLES=1 makes up ratings, and
   downloads that were not counted. Known values always win. Never publish such
   a build. */

const SAMPLES = import.meta.env.VITE_SAMPLES === "1";
const KEPT = "rift.preview";
const listeners = new Set<() => void>();
let previewing = SAMPLES && localStorage.getItem(KEPT) !== "off";
export const usePreview = () =>
  useSyncExternalStore(
    (changed) => (listeners.add(changed), () => listeners.delete(changed)),
    () => previewing,
  );
function setPreview(on: boolean) {
  previewing = on;
  localStorage.setItem(KEPT, on ? "on" : "off");
  listeners.forEach((changed) => changed());
}

/** What is known besides the project itself. */
export interface Known {
  preview: boolean;
  ratings: Record<string, CommunityRating | undefined>;
}
export function useKnown(): Known {
  const preview = usePreview();
  const ratings = useRift((s) => s.ratings);
  return useMemo(() => ({ preview, ratings }), [preview, ratings]);
}
/** For a page that shows projects: ask what others think of them. */
export function useRatings() {
  const ready = useRift((s) => s.account.stage !== "off");
  useEffect(() => (ready ? freshenRatings() : undefined), [ready]);
}

export interface Signals {
  /** Null when nobody said anything. */
  verdict: Outcome | null;
  /** To put them in order, from 0 to 100. */
  worth: number | null;
  /** It is what you said. */
  yours: boolean;
  /** By everyone who published one, or null. */
  community: CommunityRating | null;
  /** People who follow it on GitHub, or 0 when that is not known. */
  stars: number;
  downloads: number | null;
  /** There were more than that. */
  more: boolean;
  /** Why this is the one to play, or empty. */
  recommended: string;
  /** Which of them are made up. */
  sample: { rating: boolean; downloads: boolean };
}

/** Always the same for one project, from 0 to 1. */
function chance(text: string) {
  let hash = 2166136261;
  for (const letter of text) hash = Math.imul(hash ^ letter.charCodeAt(0), 16777619);
  hash = Math.imul(hash ^ (hash >>> 15), 2246822507);
  return ((hash ^ (hash >>> 13)) >>> 0) / 2 ** 32;
}

const LEAST = { released: 66, beta: 54, early: 34, archived: 26 };
function sample(p: ProjectRow, recommended: boolean) {
  const luck = chance(`rating ${p.id}`);
  const rating = recommended ? 90 : LEAST[p.maturity] + luck * 31;
  const verdict: Outcome = rating >= 70 ? "great" : rating >= 45 ? "problems" : "broken";
  const downloads = Math.round((Math.max(p.stars, p.port ? 3000 : 0) + 3) * (12 + 60 * chance(`downloads ${p.id}`)));
  return { verdict, downloads };
}

/** For one game, or for whichever game it is recommended for. */
export function signalsOf(p: ProjectRow, { preview, ratings }: Known, game = ""): Signals {
  const recommended = p.games.find((g) => g.recommended && (!game || g.id === game))?.recommended ?? "";
  const made = preview ? sample(p, !!recommended) : null;
  const community = ratings[p.repository] ?? null;
  const said = p.review?.verdict ?? community ?? made?.verdict ?? null;
  return {
    verdict: said && (typeof said === "string" ? said : mostSay(said)),
    worth: said && worthOf(said),
    yours: !!p.review,
    community,
    stars: p.stars,
    downloads: p.downloads ?? made?.downloads ?? null,
    more: p.moreDownloads,
    recommended,
    sample: { rating: !p.review && !community && !!made, downloads: p.downloads === null && !!made },
  };
}

export type Order = "" | "rated" | "downloaded" | "updated";

/** In the order they came for an empty order. Unknown ones go last, most followed first. */
export function ordered(items: ProjectRow[], order: Order, known: Known, game = ""): ProjectRow[] {
  if (!order) return items;
  if (order === "updated") return [...items].sort((a, b) => b.published.localeCompare(a.published));
  const value = (p: ProjectRow) => signalsOf(p, known, game)[order === "rated" ? "worth" : "downloads"] ?? -1;
  return items
    .map((p) => [value(p), p] as const)
    .sort(([a, p], [b, q]) => b - a || q.stars - p.stars)
    .map(([, p]) => p);
}

export const countText = (s: Signals) => (s.downloads === null ? "–" : `${short(s.downloads)}${s.more ? "+" : ""}`);
const starsNote = (s: Signals) => `${plural(s.stars, "person", "people")} starred it on GitHub. That is how popular it is, not how well it runs.`;
const by = (r: CommunityRating) => `${short(countOf(r))} ${countOf(r) === 1 ? "review" : "reviews"}`;
const communityNote = (r: CommunityRating) => `What most say, of ${plural(countOf(r), "review", "reviews")} by people who use Rift`;
const verdictNote = (s: Signals) => (s.yours ? "What you said" : s.community ? communityNote(s.community) : "A sample, not real");
const downloadsNote = (s: Signals) =>
  s.downloads === null ? "Not counted yet" : s.sample.downloads ? "Sample downloads, not real" : "Downloads on GitHub";

export function RatingChip({ signals: s }: { signals: Signals }) {
  if (!s.verdict) {
    if (!s.stars) return null;
    return (
      <span title={starsNote(s)} className="tabular flex h-21 shrink-0 items-center gap-4 rounded-full border border-stroke bg-ground-deep/86 px-7 text-small font-semibold text-mid">
        <Icon name="star" className="size-12" />
        {short(s.stars)}
      </span>
    );
  }
  return <VerdictTag verdict={s.verdict} title={`${LOOKS[s.verdict].label}. ${verdictNote(s)}`} short />;
}

export function DownloadCount({ signals: s }: { signals: Signals }) {
  if (s.downloads === null) return null;
  return (
    <span title={downloadsNote(s)} className="tabular flex shrink-0 items-center gap-3 text-small font-semibold">
      <Icon name="download" className="size-13" />
      {countText(s)}
    </span>
  );
}

export function RecommendedBadge({ why, large }: { why: string; large?: boolean }) {
  if (!why) return null;
  return (
    <span
      title={why}
      className={`flex w-fit shrink-0 items-center rounded-full bg-linear-to-r from-accent to-[#a9ccff] font-bold text-ground-deep shadow-[0_2px_10px_#4a86e066] ${large ? "h-28 gap-7 px-12 text-body" : "h-21 gap-4 px-7 text-micro"}`}
    >
      <Icon name="starred" className={large ? "size-14" : "size-11"} />
      Recommended
    </span>
  );
}

/** At the foot of a cover. What the list is sorted by comes first. */
export function CoverSignals({ signals: s, order }: { signals: Signals; order: Order }) {
  return (
    <span className="absolute inset-x-0 bottom-0 flex flex-col gap-6 rounded-b-[inherit] bg-linear-to-t from-ground-deep via-ground-deep/80 to-transparent px-6 pt-34 pb-7 transition-opacity group-hover:opacity-0">
      <RecommendedBadge why={s.recommended} />
      {/* One line: what does not fit beside the first wraps out of sight. */}
      <span className="flex h-21 flex-wrap items-center justify-between gap-x-6 gap-y-10 overflow-hidden">
        {order === "downloaded" && <DownloadCount signals={s} />}
        <RatingChip signals={s} />
        {order !== "downloaded" && <DownloadCount signals={s} />}
      </span>
    </span>
  );
}

/** At the right of a row. They line up from row to row. */
export function SignalColumns({ signals: s }: { signals: Signals }) {
  return (
    <span className="tabular flex shrink-0 gap-10 text-right">
      {!s.verdict ? (
        <span title={starsNote(s)} className={`w-72 ${s.stars ? "" : "invisible"}`}>
          <span className="block text-large leading-tight font-bold text-mid">{short(s.stars)}</span>
          <span className="block text-micro text-dim">GitHub stars</span>
        </span>
      ) : (
        <span title={verdictNote(s)} className="w-72">
          <span className={`block text-medium leading-[1.6] font-bold whitespace-nowrap ${LOOKS[s.verdict].text}`}>{LOOKS[s.verdict].short}</span>
          <span className="block text-micro text-dim">{s.yours ? "you said" : s.community ? by(s.community) : "sample"}</span>
        </span>
      )}
      <span title={downloadsNote(s)} className={`w-72 ${s.downloads === null ? "invisible" : ""}`}>
        <span className="block text-large leading-tight font-bold">{countText(s)}</span>
        <span className="block text-micro text-dim">downloads</span>
      </span>
    </span>
  );
}

/** What the community says, or you when nobody else did. Stars never stand in for it. */
export function communityView(s: Signals): { verdict: Outcome; worth: number; reviews: number } | null {
  if (s.community) return { verdict: mostSay(s.community), worth: worthOf(s.community), reviews: countOf(s.community) };
  return s.verdict && { verdict: s.verdict, worth: s.worth ?? 0, reviews: 0 };
}

export function CommunityColumn({ signals: s }: { signals: Signals }) {
  const said = communityView(s);
  if (!said) return <span className="text-small text-dim">No reviews yet</span>;
  const look = LOOKS[said.verdict];
  return (
    <span title={s.community ? communityNote(s.community) : verdictNote(s)} className="tabular flex items-center gap-9 leading-tight">
      <span className={`relative grid size-28 shrink-0 place-items-center overflow-hidden rounded-[calc(var(--spacing)*8)] ${look.text}`}>
        <span className="absolute inset-0 bg-current opacity-16" />
        <Icon name={look.icon} className="size-18" />
      </span>
      <span>
        <span className={`block text-body font-bold whitespace-nowrap ${look.text}`}>{look.short}</span>
        <span className="mt-1 block text-small whitespace-nowrap text-mid">{s.community ? by(s.community) : s.yours ? "you said" : "sample"}</span>
      </span>
    </span>
  );
}

function Said(props: { verdict: Outcome; title: string; caption: string; sample?: boolean; className?: string }) {
  const look = LOOKS[props.verdict];
  return (
    <div title={props.title} className={`flex items-center gap-12 ${props.className ?? ""}`}>
      <Icon name={look.icon} className={`size-34 ${look.text}`} />
      <div>
        <div className={`text-medium font-bold ${look.text}`}>{look.label}</div>
        <Caption sample={!!props.sample}>{props.caption}</Caption>
      </div>
    </div>
  );
}

/** All of them, large, on a project's own page, each with where it comes from. */
export function SignalPanel({ signals: s }: { signals: Signals }) {
  if (!s.verdict && !s.stars && s.downloads === null && !s.recommended) return null;
  // A line between two parts, not before the first.
  const next = "not-first:border-l not-first:border-stroke not-first:pl-26";
  return (
    <div className="flex w-fit max-w-full flex-wrap items-center gap-x-26 gap-y-14 rounded-panel border border-stroke-soft bg-surface-soft/86 px-18 py-14">
      {s.community && <Said verdict={mostSay(s.community)} title={communityNote(s.community)} caption={by(s.community)} />}
      {s.verdict && (s.yours || !s.community) && (
        <Said verdict={s.verdict} title={verdictNote(s)} caption={s.yours ? "What you said" : "Rating"} sample={s.sample.rating} className={next} />
      )}
      {s.stars > 0 && (
        <div title="How many people follow it on GitHub. That is how popular it is, not how well it runs." className={next}>
          <div className="tabular flex items-center gap-7 text-title leading-tight font-bold">
            <Icon name="star" className="size-20 text-accent" />
            {short(s.stars)}
          </div>
          <Caption sample={false}>GitHub stars</Caption>
        </div>
      )}
      {s.downloads !== null && (
        <div title={downloadsNote(s)} className={next}>
          <div className="tabular flex items-center gap-7 text-title leading-tight font-bold">
            <Icon name="download" className="size-20 text-accent" />
            {countText(s)}
          </div>
          <Caption sample={s.sample.downloads}>GitHub downloads</Caption>
        </div>
      )}
      {s.recommended && (
        <div className={`max-w-300 ${next}`}>
          <RecommendedBadge why={s.recommended} large />
          <div className="mt-6 text-small leading-[1.35] text-mid">{s.recommended}</div>
        </div>
      )}
    </div>
  );
}

const Caption = ({ sample, children }: { sample: boolean; children: ReactNode }) => (
  <div className="mt-2 text-small text-dim">
    {children}
    {sample && <span className="text-gold"> · sample</span>}
  </div>
);

/** Says that some numbers are made up. */
export function PreviewTag() {
  if (!usePreview()) return null;
  return (
    <span
      title="Ratings are samples to show the design. So are downloads that were not counted yet."
      className="flex h-21 w-fit shrink-0 items-center rounded-full border border-dashed border-gold/70 px-8 text-micro font-semibold text-gold"
    >
      Preview data
    </span>
  );
}

export function PreviewSwitch() {
  const on = usePreview();
  if (!SAMPLES) return null;
  return (
    <button
      role="switch"
      aria-checked={on}
      title="Ratings are samples to show the design. So are downloads that were not counted yet."
      onClick={() => setPreview(!on)}
      className={`flex h-32 shrink-0 items-center gap-9 rounded-button border border-dashed px-12 text-small transition-colors hover:bg-surface-up ${on ? "border-gold/70 text-gold" : "border-stroke text-mid"}`}
    >
      Preview data
      <span className={`flex h-15 w-26 items-center rounded-full p-2 ${on ? "justify-end bg-gold" : "bg-stroke"}`}>
        <span className="size-11 rounded-full bg-ground-deep" />
      </span>
    </button>
  );
}

export const RATED = "Highest rated";
const ORDERS: { key: Order; label: string; icon: IconName }[] = [
  { key: "rated", label: RATED, icon: "star" },
  { key: "downloaded", label: "Most downloaded", icon: "download" },
  { key: "updated", label: "Recently updated", icon: "clock" },
];

/** What comes first, and what is left out. Choosing the order it has goes back to the usual one. */
export function SignalBar(props: {
  order: Order;
  onOrder: (order: Order) => void;
  /** Leaves out the others, or for one game puts it first. */
  recommended: boolean;
  onRecommended: () => void;
  nativeOnly: boolean;
  onNative: () => void;
}) {
  const { order, onOrder } = props;
  const pill = (label: string, icon: IconName, on: boolean, onClick: () => void) => (
    <PillButton key={label} on={on} onClick={onClick}>
      <span className="flex items-center gap-7">
        <Icon name={icon} className={`size-14 ${on ? "text-accent" : ""}`} />
        {label}
      </span>
    </PillButton>
  );
  return (
    <>
      {pill("Recommended", "starred", props.recommended, props.onRecommended)}
      {ORDERS.map((o) => pill(o.label, o.icon, o.key === order, () => onOrder(o.key === order ? "" : o.key)))}
      <span className="mx-2 h-22 w-1 self-center bg-stroke" />
      {pill(`Runs on ${systemName}`, system, props.nativeOnly, props.onNative)}
    </>
  );
}

/** To choose from for one game. */
export const SORTS: { key: Order; label: string }[] = [{ key: "", label: "Recommended" }, ...ORDERS];

/** What an order goes by, or nothing for the usual one. */
export const valueOf = (order: Order, known: Known, game: string) =>
  order
    ? (p: ProjectRow) => {
        if (order === "updated") return Date.parse(p.published) || null;
        const signals = signalsOf(p, known, game);
        if (order === "downloaded") return signals.downloads;
        const said = communityView(signals);
        // A few undecided voices join in, so that one review does not beat forty.
        const voices = said && Math.max(1, said.reviews);
        return said && voices && (said.worth * voices + 50 * 3) / (voices + 3);
      }
    : undefined;
