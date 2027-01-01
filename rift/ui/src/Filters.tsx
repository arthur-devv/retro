import { useEffect, useRef, type ReactNode } from "react";
import { STATUS_LABELS, STATUSES } from "./format";
import { Icon } from "./icons";
import { useHints } from "./Hints";
import { moveFocus, useFocusKeys, useKeys } from "./keys";
import { StatusMark } from "./marks";
import { useGlide } from "./scroll";
import { useRift } from "./store";
import { NO_FILTERS, type Filters } from "./view";

/** Every filter at once, over the library it changes. */
export function FilterPanel(props: { filters: Filters; onChange: (filters: Filters) => void; onClose: () => void }) {
  const { filters, onChange, onClose } = props;
  const panel = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const consoles = useRift((s) => s.consoles);
  const facets = useRift((s) => s.facets);
  useGlide(list, () => 100);
  useFocusKeys(panel, onClose);
  useHints([["Enter", "Select"], ["f", "Clear all"], ["Escape", "Close"]]);
  useKeys(({ key, repeat }) => {
    if (key !== "f") return false;
    if (!repeat) onChange(NO_FILTERS);
    return true;
  });
  useEffect(() => moveFocus(panel.current, 1), []);

  const toggle = (list: "genres" | "decades" | "franchises", name: string) => {
    const on = filters[list].includes(name);
    onChange({ ...filters, [list]: on ? filters[list].filter((n) => n !== name) : [...filters[list], name] });
  };
  const any = JSON.stringify(filters) !== JSON.stringify(NO_FILTERS);
  return (
    <>
      <div className="fixed inset-0 z-14" onClick={onClose} />
      <div
        ref={panel}
        role="dialog"
        aria-label="Filters"
        className="absolute top-126 right-18 z-15 flex max-h-[62vh] w-[min(calc(var(--spacing)*420),40vw)] animate-pop flex-col rounded-panel border border-stroke bg-surface p-18 shadow-[0_12px_40px_#000a]"
      >
        <div className="mb-8 flex h-30 items-center gap-10">
          <span className="flex-1 text-micro font-bold tracking-[0.15em] text-dim">FILTERS</span>
          {any && (
            <button onClick={() => onChange(NO_FILTERS)} className="text-small text-accent hover:text-text">
              Clear all
            </button>
          )}
          <button aria-label="Close" onClick={onClose} className="text-dim hover:text-text">
            <Icon name="close" />
          </button>
        </div>
        <div ref={list} className="scroll-hidden flex flex-col gap-16 overflow-y-auto">
          <Section title="Show">
            {([true, false] as const).map((on) => (
              <Chip
                key={String(on)}
                on={filters.favourites === on}
                onClick={() => onChange({ ...filters, favourites: filters.favourites === on ? null : on })}
              >
                <Icon name={on ? "starred" : "star"} className="size-13" />
                {on ? "Favourites" : "Not favourites"}
              </Chip>
            ))}
            {STATUSES.map((s) => (
              <Chip key={s} on={filters.status === s} onClick={() => onChange({ ...filters, status: filters.status === s ? null : s })}>
                <StatusMark status={s} className="size-12" />
                {STATUS_LABELS[s]}
              </Chip>
            ))}
          </Section>
          <Section title="Console">
            {consoles.map((c) => (
              <Chip
                key={c.shortName}
                count={c.count}
                on={filters.console === c.shortName}
                onClick={() => onChange({ ...filters, console: filters.console === c.shortName ? "" : c.shortName })}
              >
                {c.name}
              </Chip>
            ))}
          </Section>
          {([["Genre", "genres"], ["Released", "decades"], ["Franchise", "franchises"]] as const).map(
            ([title, key]) =>
              facets[key].length > 0 && (
                <Section key={key} title={title}>
                  {facets[key].map((f) => (
                    <Chip key={f.name} count={f.count} on={filters[key].includes(f.name)} onClick={() => toggle(key, f.name)}>
                      {f.name}
                    </Chip>
                  ))}
                </Section>
              ),
          )}
        </div>
      </div>
    </>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h3 className="mb-7 text-micro font-bold tracking-[0.12em] text-dim uppercase">{title}</h3>
      <div className="flex flex-wrap gap-6">{children}</div>
    </section>
  );
}

function Chip(props: { on: boolean; count?: number; onClick: () => void; children: ReactNode }) {
  return (
    <button
      data-nav
      aria-pressed={props.on}
      onClick={props.onClick}
      className={`flex h-28 items-center gap-6 rounded-full border px-10 text-small transition-colors focus:border-text ${
        props.on ? "border-accent bg-accent font-semibold text-ground-deep" : "border-stroke bg-surface-soft text-mid hover:bg-surface-up"
      }`}
    >
      {props.children}
      {props.count !== undefined && <span className="tabular text-micro opacity-70">{props.count}</span>}
    </button>
  );
}
