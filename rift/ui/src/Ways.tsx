import { system } from "./platform";
import { bestNative } from "./choices";
import { useState, type ReactNode } from "react";
import type { GameDetails, PortView, ProjectRow } from "./bindings";
import { PillButton } from "./controls";
import { MAKINGS, MATURITIES, standingOf, Systems } from "./Discover";
import { ago, playTime, plural } from "./format";
import { SectionTitle } from "./Home";
import { Icon } from "./icons";
import { DownloadCount, ordered, PreviewTag, RatingChip, RecommendedBadge, SignalBar, SignalColumns, signalsOf, useKnown, useRatings, type Order } from "./Signals";

/** How many projects to show before you ask for all. */
const FEW = 4;

/** Emulation, the native versions you have and the ones you could have: all of one game. */
export function Ways(props: {
  game: string;
  details: GameDetails;
  ports: PortView[];
  projects: ProjectRow[];
  onPrefer: (option: string) => void;
  onPort: (port: string) => void;
  onProject: (project: ProjectRow) => void;
  onAll: () => void;
}) {
  const { details, projects } = props;
  const known = useKnown();
  useRatings();
  const [order, setOrder] = useState<Order>("");
  const [nativeOnly, setNativeOnly] = useState(false);
  const project = (port?: string) => (port ? projects.find((p) => port === `project:${p.id}` || port === p.port) : undefined);
  const guides = props.ports.filter((p) => p.guided);
  const linked = new Set(details.options.map((o) => o.version?.port));
  // Best first, as Rust has them. The ones you have are above.
  const others = projects.filter((p) => !linked.has(p.port || `project:${p.id}`));
  const shown = ordered(others.filter((p) => !nativeOnly || p[system]), order, known, props.game);
  // Those Rift has a guide for, but no list speaks of yet.
  const alone = guides.filter((g) => !linked.has(g.id) && !projects.some((p) => p.port === g.id));
  const natives = others.length + alone.length + details.options.length - 1;
  if (!natives || details.options.every((o) => o.version)) return null;

  const best = bestNative(props.game, projects, details.options);
  const about = (p: ProjectRow) => ({
    recommended: p === best ? signalsOf(p, known, props.game).recommended : "",
    kind: `${MAKINGS[p.making]}  ·  ${MATURITIES[p.maturity]}`,
    by: [p.owner, p.published && `Updated ${ago(p.published)}`, p.version].filter(Boolean).join("  ·  "),
    text: p.about,
    side: (
      <>
        <Systems project={p} />
        <SignalColumns signals={signalsOf(p, known, props.game)} />
      </>
    ),
  });
  return (
    <section className="mt-28">
      <div className="flex max-w-960 items-center justify-between">
        <SectionTitle title="Ways to play" note={`Emulation and ${plural(natives, "native version", "native versions")}`} />
        {projects.length > 0 && <PreviewTag />}
      </div>
      {others.length > 1 && (
        <div className="mt-10 flex flex-wrap gap-8">
          <SignalBar order={order} onOrder={setOrder} recommended={!order} onRecommended={() => setOrder("")} nativeOnly={nativeOnly} onNative={() => setNativeOnly(!nativeOnly)} />
        </div>
      )}
      <div className="mt-10 grid max-w-960 grid-cols-[minmax(0,1fr)] gap-4 rounded-panel border border-stroke-soft bg-surface-soft p-8">
        {details.options.map((o) => {
          const p = project(o.version?.port);
          const guide = guides.find((g) => g.id === o.version?.port);
          const manage = guide ? () => props.onPort(guide.id) : p && (() => props.onProject(p));
          return (
            <Way
              key={o.key}
              name={o.name || "No emulator"}
              {...(p && about(p))}
              {...(!o.version && !o.problem && !best && { recommended: "Your emulator is ready. No native version has enough evidence to recommend." })}
              tag={o.version ? <Tag tint="text-good">{o.problem ? "Needs setup" : "Installed"}</Tag> : <Tag>Emulation</Tag>}
              text={o.problem || p?.about || o.detail}
              played={o.playTime}
              on={o.key === details.preferred}
              onClick={() => props.onPrefer(o.key)}
              action="Manage"
              onAction={manage}
            />
          );
        })}
        {alone.map((g) => (
          <Way key={g.id} name={g.name} tag={<Tag>{g.statusText}</Tag>} text={g.needs} onClick={() => props.onPort(g.id)} action={g.installed ? "Set up" : "Install"} onAction={() => props.onPort(g.id)} />
        ))}
        {shown.slice(0, FEW).map((p) => {
          const open = p.port ? () => props.onPort(p.port) : () => props.onProject(p);
          return (
            <Way
              key={p.id}
              name={p.title}
              {...about(p)}
              tag={<Tag tint={standingOf(p).tint}>{standingOf(p).label}</Tag>}
              onClick={() => props.onProject(p)}
              action={p.installed ? "Set up" : p.refusal || p.standing === "otherCopy" ? "Details" : "Install"}
              onAction={open}
            />
          );
        })}
      </div>
      {others.length > FEW && (
        <button data-nav onClick={props.onAll} className="mt-10 rounded-[calc(var(--spacing)*4)] text-small text-accent hover:text-text">
          Compare all {plural(others.length, "project", "projects")}
        </button>
      )}
    </section>
  );
}

function Tag({ tint = "text-mid", children }: { tint?: string; children: ReactNode }) {
  return <span className={`flex h-20 shrink-0 items-center rounded-full border border-current px-8 text-micro font-semibold ${tint}`}>{children}</span>;
}

/** Beside the play button: the native version to try, before you scroll to all of them. */
export function BestNative({ game, project: p, onOpen }: { game: string; project: ProjectRow; onOpen: () => void }) {
  const signals = signalsOf(p, useKnown(), game);
  if (!signals.recommended) return null;
  return (
    <button data-nav onClick={onOpen} className="mt-14 flex w-fit max-w-full items-center gap-12 rounded-button border border-accent/45 bg-surface-soft/86 py-9 pr-12 pl-14 text-left transition-colors hover:border-accent hover:bg-surface-up">
      <span className="min-w-0">
        <span className="block text-micro text-dim">Native version</span>
        <span className="block truncate text-medium leading-tight font-semibold">{p.title}</span>
      </span>
      <RecommendedBadge why={signals.recommended} />
      <RatingChip signals={signals} />
      <DownloadCount signals={signals} />
      <PreviewTag />
      <Icon name="open" className="size-15 -rotate-90 text-mid" />
    </button>
  );
}

function Way(props: {
  name: string;
  recommended?: string;
  tag: ReactNode;
  kind?: string;
  by?: string;
  text: string;
  side?: ReactNode;
  played?: number;
  on?: boolean;
  onClick: () => void;
  action: string;
  onAction?: () => void;
}) {
  return (
    <div className={`flex items-center gap-16 rounded-button border pr-12 transition-colors hover:bg-surface-up ${props.on ? "border-accent bg-surface-up" : props.recommended ? "border-accent/35 bg-linear-to-r from-accent/14 to-transparent" : "border-transparent"}`}>
      <button data-nav aria-pressed={props.on} onClick={props.onClick} className="min-w-0 rounded-button flex-1 py-10 pl-14 text-left">
        <span className="flex flex-wrap items-center gap-8">
          <span className="text-medium leading-tight font-semibold">{props.name}</span>
          <RecommendedBadge why={props.recommended ?? ""} />
          {props.tag}
        </span>
        {(props.by || props.kind) && (
          <span className="mt-4 block truncate text-small whitespace-pre text-mid">{[props.kind, props.by].filter(Boolean).join("  ·  ")}</span>
        )}
        {props.text && <span className="mt-3 block truncate text-small text-dim">{props.text}</span>}
        {!!props.played && <span className="mt-3 block text-small text-dim">{playTime(props.played)} played</span>}
      </button>
      {props.side}
      {props.on && <Icon name="check" className="size-17 text-accent" />}
      {props.onAction && <PillButton onClick={props.onAction}>{props.action}</PillButton>}
    </div>
  );
}
