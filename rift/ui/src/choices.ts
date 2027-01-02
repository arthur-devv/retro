import type { GameDetails, PlayOption, PortView, ProjectRow } from "./bindings";

export function status(p: Pick<ProjectRow, "standing" | "refusal" | "games" | "installed">) {
  if (p.standing === "installed") return { label: "Needs setup", tint: "text-gold" };
  if (p.standing === "playable") return { label: "Ready to play", tint: "text-good" };
  if (p.refusal) return { label: "Unsupported", tint: "text-dim" };
  if (p.standing === "otherCopy") return { label: "Incompatible copy", tint: "text-gold" };
  if (p.standing === "discovered") return { label: "Available", tint: "text-dim" };
  return { label: p.games[0]?.evidence === "title" ? "Likely match" : "Compatible", tint: "text-accent" };
}

// A linked option can still need setup or a missing runtime.
export function bestNative(game: string, projects: ProjectRow[], options: GameDetails["options"]) {
  return projects.find((p) => {
    if (!p.games.some((g) => g.id === game && g.recommended)) return false;
    const linked = options.find((o) => o.version?.port === (p.port || `project:${p.id}`));
    return !linked?.problem && (!p.installed || p.standing === "playable");
  });
}

/** One native version of a game, whoever knows it: the catalogue, a guide of Rift's, or only you. */
export interface NativeWay {
  key: string;
  project?: ProjectRow;
  guide?: PortView;
  /** How the game starts with it, once it is linked. */
  option?: PlayOption;
}

/** Each of them once, in the order of the catalogue. */
export function nativeWays(projects: ProjectRow[], ports: PortView[], options: PlayOption[]): NativeWay[] {
  const linked = (port: string) => options.find((o) => port && o.version?.port === port);
  const known: NativeWay[] = projects.map((project) => ({
    key: project.id,
    project,
    guide: ports.find((g) => g.guided && g.id === project.port),
    option: linked(`project:${project.id}`) ?? linked(project.port),
  }));
  const guided = ports
    .filter((g) => g.guided && !projects.some((p) => p.port === g.id))
    .map((guide) => ({ key: guide.id, guide, option: linked(guide.id) }));
  const taken = new Set([...known, ...guided].map((w) => w.option));
  const yours = options.filter((o) => o.version && !taken.has(o)).map((option) => ({ key: option.key, option }));
  return [...known, ...guided, ...yours];
}

/** By a value, highest first, or as they came without one. What has no such value gets no rank either. */
export function ranked(ways: NativeWay[], value?: (project: ProjectRow) => number | null): { way: NativeWay; rank: number | null }[] {
  const all = ways.map((way) => ({ way, value: way.project ? (value ? value(way.project) : 0) : null }));
  const known = all.filter((w) => w.value !== null).sort((a, b) => b.value! - a.value!);
  return [...known.map(({ way }, i) => ({ way, rank: i + 1 })), ...all.filter((w) => w.value === null).map(({ way }) => ({ way, rank: null }))];
}
