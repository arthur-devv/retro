import type { GameDetails, ProjectRow } from "./bindings";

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
