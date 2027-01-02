import { useState } from "react";
import type { Console, EmulatorStatus, EmulatorView, Status } from "./bindings";
import { hueOf } from "./format";
import { Icon } from "./icons";
import { picture } from "./ipc";

const TINTS: Record<Status, string> = {
  unplayed: "text-text",
  playing: "text-accent",
  beaten: "text-good",
  completed: "text-purple",
};

/** How far you are: an empty ring, a dot, a tick, or a tick in a ring. */
export function StatusMark({ status, className = "size-15" }: { status: Status; className?: string }) {
  const done = status === "beaten" || status === "completed";
  return (
    <span
      className={`relative grid shrink-0 place-items-center rounded-full border-[max(1px,0.1em)] border-current ${
        done ? "bg-current" : "bg-ground-deep"
      } ${TINTS[status]} ${className}`}
    >
      {status === "playing" && <span className="size-1/2 rounded-full bg-current" />}
      {status === "completed" && <span className="absolute inset-0 rounded-full border-[max(1px,0.1em)] border-ground-deep" />}
      {done && <Icon name="check" className="size-[76%] text-ground-deep [stroke-width:3.4]" />}
    </span>
  );
}
export const statusTint = (status: Status) => TINTS[status];

const BRANDS: Record<string, string> = {
  nintendo: "from-[#e8404a] to-[#b4252f]",
  sega: "from-[#3d9be0] to-[#1d63a8]",
  sony: "from-[#7b8698] to-[#4c5565]",
};

/** A console's icon, or its initials on its maker's colour. */
export function ConsoleMark({ console, className = "size-22" }: { console: Console; className?: string }) {
  if (console.hasIcon) {
    return (
      <img
        src={picture("icon", console.shortName)}
        alt=""
        className={`shrink-0 rounded-[30%] object-contain ${className}`}
      />
    );
  }
  return (
    <span
      className={`@container grid shrink-0 place-items-center overflow-hidden rounded-[30%] border border-stroke bg-linear-to-b ${
        BRANDS[console.brand] ?? "from-[#7f8aa3] to-[#565f73]"
      } ${className}`}
    >
      <span className={`font-black text-white ${console.abbr.length > 3 ? "text-[30cqw]" : "text-[35cqw]"}`}>
        {console.abbr}
      </span>
    </span>
  );
}

/** How well an emulator plays a game. */
export const RATINGS: Record<string, { label: string; level: number; tint: string }> = {
  perfect: { label: "Perfect", level: 5, tint: "text-good" },
  great: { label: "Great", level: 4, tint: "text-good" },
  playable: { label: "Playable", level: 3, tint: "text-accent" },
  issues: { label: "Has problems", level: 2, tint: "text-gold" },
  broken: { label: "Does not run", level: 1, tint: "text-bad" },
};

/** An emulator's own icon. They ship with Rift, so one that is not installed looks the same. */
export function EmulatorIcon({ emulator, className = "" }: { emulator: Pick<EmulatorView, "id" | "name">; className?: string }) {
  const [missing, setMissing] = useState(false);
  if (missing) {
    return (
      <span className={`grid shrink-0 place-items-center rounded-[26%] border border-stroke bg-surface-up font-display font-bold text-mid ${className}`}>
        {emulator.name[0]}
      </span>
    );
  }
  return (
    <img
      src={`/emulators/${emulator.id}.png`}
      alt=""
      onError={() => setMissing(true)}
      className={`shrink-0 object-contain ${className}`}
    />
  );
}

/** A filled dot is something that is there, a ring something that is not. */
export function EmulatorState({ emulator: { status, statusText } }: { emulator: { status: EmulatorStatus; statusText: string } }) {
  const absent = status === "missing" || status === "queued" || status === "unsupported";
  const tint = {
    installed: "text-good",
    updateAvailable: "text-gold",
    failed: "text-bad",
    downloading: "text-accent",
    installing: "text-accent",
    missing: "text-dim",
    queued: "text-dim",
    unsupported: "text-dim",
  }[status];
  return (
    <span className="flex items-center gap-7 text-small">
      <span className={`size-8 shrink-0 rounded-full border border-current ${absent ? "" : "bg-current"} ${tint}`} />
      <span className={absent ? "text-dim" : "text-mid"}>{statusText}</span>
    </span>
  );
}

/** Without a number it stays empty; the words beside it say what happens. */
export function ProgressLine({ value, className = "" }: { value: number | null; className?: string }) {
  return (
    <span className={`block h-3 overflow-hidden rounded-full bg-surface-press ${className}`}>
      {value === null ? (
        <span className="block h-full w-full rounded-full bg-accent/40 motion-safe:animate-pulse" />
      ) : (
        <span className="block h-full rounded-full bg-accent transition-[width] duration-250" style={{ width: `${100 * value}%` }} />
      )}
    </span>
  );
}

/** Tells projects of one game apart, which all have the same cover. */
export function ProjectMark({ name }: { name: string }) {
  const letters = (name.match(/\p{Lu}|(?<=^|\s)\p{L}/gu) ?? [...name]).slice(0, 2).join("").toUpperCase();
  const hue = hueOf(name);
  return (
    <span
      aria-hidden
      style={{ background: `linear-gradient(135deg, oklch(0.55 0.11 ${hue}), oklch(0.38 0.09 ${hue + 25}))` }}
      className="grid size-34 shrink-0 place-items-center rounded-[26%] font-display text-body font-bold text-white"
    >
      {letters}
    </span>
  );
}
