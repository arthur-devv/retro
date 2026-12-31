import type { ReactNode } from "react";
import type { GameDetails, PortView, ProjectRow } from "./bindings";
import { PillButton } from "./controls";
import { downloads, MAKINGS, MATURITIES, Recommended, Score, standingOf, stars, Systems } from "./Discover";
import { ago, playTime, plural } from "./format";
import { SectionTitle } from "./Home";
import { Icon } from "./icons";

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
  const project = (port?: string) => (port ? projects.find((p) => port === `project:${p.id}` || port === p.port) : undefined);
  const guides = props.ports.filter((p) => p.guided);
  const linked = new Set(details.options.map((o) => o.version?.port));
  // Best first, as Rust has them. The ones you have are above.
  const others = projects.filter((p) => !linked.has(p.port || `project:${p.id}`));
  // Those Rift has a guide for, but no list speaks of yet.
  const alone = guides.filter((g) => !linked.has(g.id) && !projects.some((p) => p.port === g.id));
  const natives = others.length + alone.length + details.options.length - 1;
  if (!natives) return null;

  const about = (p: ProjectRow) => ({
    badges: (
      <>
        <Score project={p} />
        {why(p, props.game) && <Recommended why={why(p, props.game)} />}
      </>
    ),
    by: [p.owner, p.published && `Updated ${ago(p.published)}`, p.version].filter(Boolean).join("  ·  "),
    text: p.about,
    side: <Side project={p} />,
  });
  return (
    <section className="mt-28">
      <SectionTitle title="Ways to play" note={`Emulation and ${plural(natives, "native version", "native versions")}`} />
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
        {others.slice(0, FEW).map((p) => {
          const open = p.port ? () => props.onPort(p.port) : () => props.onProject(p);
          return (
            <Way
              key={p.id}
              name={p.title}
              {...about(p)}
              tag={<Tag tint={standingOf(p).tint}>{standingOf(p).label}</Tag>}
              kind={`${MAKINGS[p.making]}  ·  ${MATURITIES[p.maturity]}`}
              onClick={() => props.onProject(p)}
              action={p.installed ? "Set up" : p.refusal ? "Details" : "Install"}
              onAction={open}
            />
          );
        })}
      </div>
      {others.length > FEW && (
        <button onClick={props.onAll} className="mt-10 text-small text-accent hover:text-text">
          Compare all {plural(others.length, "project", "projects")}
        </button>
      )}
    </section>
  );
}

/** Why it is recommended for this game, or empty. */
const why = (p: ProjectRow, game: string) => p.games.find((g) => g.id === game)?.recommended ?? "";

function Tag({ tint = "text-mid", children }: { tint?: string; children: ReactNode }) {
  return <span className={`flex h-20 shrink-0 items-center rounded-full border border-current px-8 text-micro font-semibold ${tint}`}>{children}</span>;
}

function Side({ project: p }: { project: ProjectRow }) {
  const count = downloads(p);
  return (
    <>
      <Systems project={p} />
      <span className="tabular w-74 shrink-0 text-right">
        <span className="block text-medium leading-tight font-semibold">{count || stars(p)}</span>
        <span className="block text-micro text-dim">{count ? "downloads" : p.stars ? "on GitHub" : ""}</span>
      </span>
    </>
  );
}

function Way(props: {
  name: string;
  badges?: ReactNode;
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
    <div className={`flex items-center gap-16 rounded-button border pr-12 transition-colors hover:bg-surface-up ${props.on ? "border-accent bg-surface-up" : "border-transparent"}`}>
      <button aria-pressed={props.on} onClick={props.onClick} className="min-w-0 flex-1 py-10 pl-14 text-left">
        <span className="flex flex-wrap items-center gap-8">
          <span className="text-medium leading-tight font-semibold">{props.name}</span>
          {props.badges}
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
