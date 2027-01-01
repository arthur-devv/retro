// The rows that settings are made of.
import type { ReactNode } from "react";
import { Icon, type IconName } from "./icons";

export function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h3 className="mb-8 px-4 text-micro font-bold tracking-[0.1em] text-dim uppercase">{title}</h3>
      <div className="rounded-panel border border-stroke-soft bg-surface *:border-stroke-soft *:not-first:border-t">{children}</div>
    </section>
  );
}

export function Words({ title, note }: { title: string; note?: ReactNode }) {
  return (
    <span className="min-w-200 flex-1">
      <span className="block text-medium leading-tight font-medium">{title}</span>
      {note && <span className="mt-4 block text-small leading-[1.4] text-dim">{note}</span>}
    </span>
  );
}

export const ROW = "flex min-h-62 w-full items-center gap-x-18 gap-y-10 px-18 py-12 text-left";
/** A row that is a button, with the corners of its group. */
const PRESSED =
  "transition-colors duration-150 first:rounded-t-panel last:rounded-b-panel hover:bg-surface-up/50 focus:bg-surface-up/50 focus:shadow-[inset_0_0_0_1px_var(--color-accent)]";

/** A setting with its controls on the right, or below when it is narrow. */
export function Row({ title, note, children }: { title: string; note?: ReactNode; children?: ReactNode }) {
  return (
    <div className={`${ROW} flex-wrap`}>
      <Words title={title} note={note} />
      {children && (
        <div data-row className="flex flex-wrap items-center gap-8">
          {children}
        </div>
      )}
    </div>
  );
}

export function SwitchRow(props: { title: string; note: string; on: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  const { on, disabled } = props;
  return (
    <button data-nav role="switch" aria-checked={on} aria-label={props.title} disabled={disabled} onClick={() => props.onChange(!on)} className={`${ROW} ${PRESSED} disabled:pointer-events-none`}>
      <Words title={props.title} note={props.note} />
      <span className={`flex h-24 w-42 shrink-0 items-center rounded-full p-3 transition-colors duration-150 ${on ? "bg-linear-to-r from-accent-deep to-accent" : "bg-stroke"} ${disabled ? "opacity-45" : ""}`}>
        <span className={`size-18 rounded-full bg-text shadow-[0_1px_3px_#0008] transition-transform duration-150 ${on ? "translate-x-18" : ""}`} />
      </span>
    </button>
  );
}

export function LinkRow(props: { title: string; note: string; state?: string; icon?: IconName; onClick: () => void }) {
  return (
    <button data-nav onClick={props.onClick} className={`${ROW} ${PRESSED}`}>
      <Words title={props.title} note={props.note} />
      {props.state && <span className="tabular shrink-0 text-small font-semibold text-gold">{props.state}</span>}
      <Icon name={props.icon ?? "next"} className="size-17 text-dim" />
    </button>
  );
}
