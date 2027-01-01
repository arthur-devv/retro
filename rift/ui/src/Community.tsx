// What people published about a project, and publishing your own review. Your
// score and notes stay on this computer until you choose to.
import { useEffect, useState, type ReactNode } from "react";
import { Avatar, Official, PublicProfile, SignInSheet } from "./Account";
import type { ProjectOpinion, ProjectRow, PublishedReview } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { plural } from "./format";
import * as ipc from "./ipc";
import { MoreReviews, PASSING, ReviewCard, useReviews } from "./Reviews";
import { ScoreTag } from "./Signals";
import { Section } from "./Split";
import { freshenRatings, toast, useRift } from "./store";
import { Problem, useWork } from "./work";

export const SCORES = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100];
const LONGEST = 2000;

/** How you played it, when it is installed. */
type Played = { system: string; version: string } | null;

export function Community(props: {
  project: ProjectRow;
  played: Played;
  ask: (sheet: ReactNode) => void;
  then: (work: Promise<void>) => void;
}) {
  const { project: p, played, ask, then } = props;
  const { stage, profile } = useRift((s) => s.account);
  const [opinion, setOpinion] = useState<ProjectOpinion | null>(null);
  const [asked, setAsked] = useState(0);
  const off = stage === "off" || !p.repository;
  const list = useReviews({ type: "project", id: p.repository }, asked, !off);
  useEffect(() => {
    if (off) return;
    let current = true;
    // What fails here also fails for the list, which says so.
    const timer = setTimeout(
      () =>
        ipc.projectOpinion(p.repository).then(
          (next) => current && setOpinion(next),
          () => current && setOpinion(null),
        ),
      PASSING,
    );
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [off, p.repository, stage, asked]);
  if (off) return null;

  const close = () => ask(null);
  const changed = (yours: PublishedReview | null) => {
    setOpinion((now) => ({ rating: now?.rating ?? null, yours }));
    setAsked((n) => n + 1);
    freshenRatings(true);
  };
  const yours = (stage === "in" && opinion?.yours) || null;
  const write = () => {
    if (stage !== "in") return ask(<SignInSheet onClose={close} />);
    ask(
      <PublishSheet
        project={p}
        yours={yours}
        played={played}
        name={`@${profile!.username}`}
        onClose={close}
        onDone={(review) => {
          close();
          changed(review);
          // Otherwise Rift would show two scores of yours.
          if (review.score !== p.review?.score) then(ipc.reviewProject(p.id, review.score, p.review?.note ?? ""));
        }}
      />,
    );
  };
  const remove = () => ask(<RemoveSheet project={p} onClose={close} onDone={() => (close(), changed(null))} />);
  const others = list.reviews?.filter((r) => r.author.id !== yours?.author.id) ?? [];
  const count = opinion?.rating?.count ?? 0;
  return (
    <Section title="Reviews by people who use Rift">
      {opinion && (
        <p className="mt-4 text-small text-mid">
          {opinion.rating ? `${opinion.rating.score}% on average, from ${plural(count, "rating", "ratings")}.` : "Nobody has published a review yet."}
        </p>
      )}
      {yours && (
        <ReviewCard
          review={yours}
          className="mt-10 border-accent/45"
          title={<span className="font-semibold text-text">{yours.hidden ? "Your review was taken down by a moderator. Only you see it." : "Your published review"}</span>}
        />
      )}
      {!yours?.hidden && (
        <div data-row className="mt-10 flex flex-wrap items-center gap-8">
          <PillButton onClick={write}>{yours ? "Edit your review…" : stage === "in" ? "Write a review…" : stage === "new" ? "Finish your profile to write a review" : "Sign in to write a review"}</PillButton>
          {yours && <PillButton onClick={remove}>Remove…</PillButton>}
        </div>
      )}
      <div className="mt-10 flex flex-col gap-8">
        {others.map((r) => (
          <ReviewCard
            key={r.author.id}
            review={r}
            title={
              <button
                data-nav
                onClick={() => ask(<PublicProfile username={r.author.username} onClose={close} />)}
                className="flex max-w-full items-center gap-10 rounded-button text-left hover:text-accent"
              >
                <Avatar profile={r.author} className="size-32 text-body" />
                <span className="min-w-0">
                  <span className="flex items-center gap-8">
                    <span className="truncate leading-tight font-semibold">{r.author.displayName}</span>
                    {r.author.official && <Official />}
                  </span>
                  <span className="block truncate text-small text-dim">@{r.author.username}</span>
                </span>
              </button>
            }
          />
        ))}
      </div>
      <MoreReviews list={list} />
    </Section>
  );
}

function PublishSheet(props: {
  project: ProjectRow;
  yours: PublishedReview | null;
  played: Played;
  name: string;
  onClose: () => void;
  onDone: (review: PublishedReview) => void;
}) {
  const { project: p, yours, played } = props;
  const [score, setScore] = useState(yours?.score ?? p.review?.score ?? null);
  // Never your notes: those are for yourself.
  const [text, setText] = useState(yours?.text ?? "");
  const { busy, error, run, setError } = useWork();
  // What is said of an older version stays with it, unless it is there again.
  const origin = played ?? { system: yours?.system ?? "", version: yours?.version ?? "" };
  const publish = () =>
    void run("publish", async () => {
      const review = await ipc.publishReview(p.repository, { score: score!, text, ...origin });
      toast(yours ? "Your review was changed" : "Your review is published");
      props.onDone(review);
    });
  const system = origin.system === "linux" ? "Linux" : origin.system === "windows" ? "Windows" : "";
  const shown = [props.name, "the score", "the text", system && `that you played on ${system}`, origin.version && `the version ${origin.version}`].filter(Boolean);
  return (
    <Sheet
      wide
      title={`${yours ? "Edit your review of" : "Review"} ${p.title}`}
      onClose={props.onClose}
      actions={
        <>
          <PillButton primary disabled={score === null || !!busy} onClick={publish}>
            {busy ? "Publishing…" : yours ? "Save" : "Publish"}
          </PillButton>
          <PillButton onClick={props.onClose}>Cancel</PillButton>
        </>
      }
    >
      <div className="mb-8 flex items-center gap-10 text-small font-semibold text-text">
        Your score {score !== null && <ScoreTag score={score} />}
      </div>
      <div className="flex flex-wrap gap-6">
        {SCORES.map((s) => (
          <PillButton key={s} on={s === score} onClick={() => (setScore(s), setError(""))}>
            {s}
          </PillButton>
        ))}
      </div>
      <label className="mt-16 block">
        <span className="mb-6 block text-small font-semibold text-text">Your review</span>
        <textarea
          data-nav
          aria-label="Your review"
          placeholder="How does it run? What is better than in an emulator, and what is missing?"
          rows={6}
          maxLength={LONGEST}
          value={text}
          onChange={(event) => (setText(event.target.value), setError(""))}
          className="block w-full resize-none rounded-button border border-stroke bg-surface-soft px-12 py-10 leading-[1.5] text-text placeholder:text-dim focus:border-accent"
        />
        <span className="mt-5 block text-small text-dim">
          If you like. {text.length} of {LONGEST} characters.
        </span>
      </label>
      <p className="mt-12 text-small">
        Everyone can see {shown.slice(0, -1).join(", ")} and {shown.at(-1)}. Your notes stay on this computer.
      </p>
      <Problem>{error}</Problem>
    </Sheet>
  );
}

function RemoveSheet({ project: p, onClose, onDone }: { project: ProjectRow; onClose: () => void; onDone: () => void }) {
  const { busy, error, run } = useWork();
  const remove = () =>
    void run("remove", async () => {
      await ipc.unpublishReview(p.repository);
      toast("Your review was removed");
      onDone();
    });
  return (
    <Sheet
      title="Remove your published review?"
      onClose={onClose}
      actions={
        <>
          <PillButton primary disabled={!!busy} onClick={remove}>
            {busy ? "Removing…" : "Remove"}
          </PillButton>
          <PillButton onClick={onClose}>Keep it</PillButton>
        </>
      }
    >
      <p>Nobody sees it any more, and it no longer counts for the rating of {p.title}. Your score and notes on this computer stay.</p>
      <Problem>{error}</Problem>
    </Sheet>
  );
}
