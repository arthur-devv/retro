// Reviews that people published, wherever they are listed.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import type { PublishedReview, ReviewsOf } from "./bindings";
import { PillButton } from "./controls";
import { day } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { VerdictTag } from "./Verdict";
import { Busy, Problem } from "./work";

/** How long a project stays selected before its reviews are asked for. */
export const PASSING = 350;
const PLAYED: Record<string, string> = { linux: "Linux", windows: "Windows" };
/** About as much as the lines that are shown hold. */
const isLong = (text: string) => text.length > 420 || text.split("\n").length > 6;

/** `title` is who wrote it, or what it is about. */
export function ReviewCard({ review: r, title, className = "" }: { review: PublishedReview; title: ReactNode; className?: string }) {
  const [whole, setWhole] = useState(false);
  const facts = [day(r.created), PLAYED[r.system] && `Played on ${PLAYED[r.system]}`, r.version].filter(Boolean).join("  ·  ");
  return (
    <article className={`rounded-panel border border-stroke-soft bg-surface-soft px-16 py-13 ${className}`}>
      <div className="flex items-center gap-12">
        <div className="min-w-0 flex-1">{title}</div>
        <VerdictTag verdict={r.verdict} />
      </div>
      {r.text && (
        <p className={`mt-9 leading-[1.5] wrap-anywhere whitespace-pre-line text-text ${whole || !isLong(r.text) ? "" : "line-clamp-6"}`}>{r.text}</p>
      )}
      {isLong(r.text) && (
        <button data-nav onClick={() => setWhole(!whole)} className="mt-6 rounded-[calc(var(--spacing)*4)] text-small text-accent hover:text-text">
          {whole ? "Show less" : "Read all of it"}
        </button>
      )}
      {r.specs && (
        <div className="mt-9 flex items-start gap-7 text-small text-mid">
          <Icon name="chip" className="mt-1 size-14 shrink-0" />
          <span className="min-w-0 wrap-anywhere">{r.specs}</span>
        </div>
      )}
      <div className={`${r.specs ? "mt-4" : "mt-8"} text-small whitespace-pre-wrap text-dim`}>{facts}</div>
    </article>
  );
}

/** Loads a few at a time. `again` changes when they have to be read anew. */
export function useReviews(of: ReviewsOf, again = 0, active = true) {
  const [reviews, setReviews] = useState<PublishedReview[] | null>(null);
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [tries, setTries] = useState(0);
  const { type, id } = of;
  // Every answer belongs to the question that was asked last.
  const turn = useRef(0);
  const get = useCallback(
    async (known: PublishedReview[]) => {
      const mine = ++turn.current;
      setBusy(true);
      setError("");
      try {
        const page = await ipc.publishedReviews({ type, id }, known.length);
        if (mine !== turn.current) return;
        // One that was published meanwhile moves the others on.
        const key = (r: PublishedReview) => `${r.author.id} ${r.project}`;
        const had = new Set(known.map(key));
        setReviews([...known, ...page.reviews.filter((r) => !had.has(key(r)))]);
        setMore(page.more);
      } catch (why) {
        if (mine === turn.current) setError(String(why));
      }
      if (mine === turn.current) setBusy(false);
    },
    [type, id],
  );
  useEffect(() => {
    if (!active) return;
    // Passing by asks for nothing.
    const timer = setTimeout(() => void get([]), PASSING);
    return () => {
      clearTimeout(timer);
      turn.current++;
    };
  }, [get, again, active, tries]);
  return { reviews, more, busy, error, load: () => (reviews ? void get(reviews) : setTries((n) => n + 1)) };
}

export function MoreReviews({ list }: { list: ReturnType<typeof useReviews> }) {
  return (
    <>
      {list.busy && !list.reviews && <Busy>Getting the reviews…</Busy>}
      <Problem>{list.error}</Problem>
      {(list.more || (list.error && !list.reviews)) && (
        <div data-row className="mt-10">
          <PillButton disabled={list.busy} onClick={list.load}>
            {list.busy ? "Loading…" : list.error ? "Try again" : "Show more"}
          </PillButton>
        </div>
      )}
    </>
  );
}

/** On someone's public profile. */
export function ReviewsBy({ person }: { person: string }) {
  const list = useReviews({ type: "person", id: person });
  return (
    <>
      {list.reviews?.length === 0 && (
        <p className="rounded-panel border border-dashed border-stroke px-18 py-20 text-center text-dim">No published reviews yet.</p>
      )}
      <div className="flex flex-col gap-8">
        {list.reviews?.map((r) => (
          // The arrow keys lead to each, so that a controller can scroll.
          <div key={r.project} data-nav tabIndex={0} className="rounded-panel">
            <ReviewCard review={r} title={<span className="block truncate font-semibold text-text">{r.project}</span>} />
          </div>
        ))}
      </div>
      <MoreReviews list={list} />
    </>
  );
}
