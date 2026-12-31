import { useCallback, useEffect, useRef, type ReactNode } from "react";
import { PageHeader } from "./controls";
import { isAccept, isCancel, moveFocus, useKeys } from "./keys";
import { useGlide } from "./scroll";

/** A page with a list, and all about its selected row beside it. Rows are buttons with `aria-selected`. */
export function SplitPage(props: {
  title: string;
  facts: (string | false)[];
  tools: ReactNode;
  rows: ReactNode;
  /** Of the selected row. */
  selected: string;
  children: ReactNode;
  onClose: () => void;
}) {
  const { onClose, selected } = props;
  const tools = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const pane = useRef<HTMLDivElement>(null);
  const zones = [tools, list, pane];
  /** Where the keyboard is. */
  const zone = useRef(list);
  useGlide(list, () => 116);
  const glide = useGlide(pane, () => 100);

  const toRow = useCallback(() => {
    const row = list.current?.querySelector<HTMLElement>("[aria-selected=true]");
    row?.focus({ preventScroll: true });
    row?.scrollIntoView({ block: "nearest" });
  }, []);
  useEffect(toRow, [toRow]);
  useEffect(() => glide.jump(0), [selected, glide]);
  // A button that has done its job goes away, and the focus with it.
  useEffect(() => {
    if (document.querySelector("[role=dialog]") || document.activeElement !== document.body) return;
    if (zone.current === list) toRow();
    else moveFocus(zone.current.current, 1);
  });

  useKeys(({ key, repeat }) => {
    const at = document.activeElement;
    const place = zones.find((z) => z.current?.contains(at)) ?? zone.current;
    const view = place.current;
    const controls = [...(view?.querySelectorAll("[data-nav]:not(:disabled)") ?? [])];
    const first = controls.indexOf(at!) <= 0;
    const back = key === "ArrowUp" || key === "ArrowLeft";
    const on = key === "ArrowDown" || key === "ArrowRight";
    if (isCancel(key)) {
      if (repeat) return true;
      if (place === pane) toRow();
      else onClose();
    } else if (isAccept(key)) {
      if (repeat) return true;
      if (place === list) moveFocus(pane.current, 1);
      else if (at instanceof HTMLElement && view?.contains(at)) at.click();
    } else if (place === tools && key === "ArrowDown") toRow();
    else if (place === tools && key === "ArrowUp") return true;
    else if (place === list && key === "ArrowRight") moveFocus(pane.current, 1);
    else if (place === list && key === "ArrowLeft") return true;
    else if (place === list && key === "ArrowUp" && first) moveFocus(tools.current, 1);
    // Buttons are beside each other, everything below them is not.
    else if (place === pane && key === "ArrowLeft" && (first || !at?.closest("[data-row]"))) toRow();
    else if (back || on) moveFocus(view, on ? 1 : -1);
    return true;
  });

  return (
    <div
      onFocus={(event) => (zone.current = zones.find((z) => z.current?.contains(event.target)) ?? list)}
      className="absolute inset-0 z-20 flex flex-col bg-ground px-20 pb-20"
    >
      <PageHeader title={props.title} facts={props.facts} onClose={onClose} />
      <div ref={tools} className="mt-12 flex shrink-0 flex-wrap gap-8">
        {props.tools}
      </div>
      <div className="mt-10 flex min-h-0 flex-1">
        <div ref={list} role="listbox" aria-label={props.title} className="w-[58%] overflow-y-auto pr-10">
          {props.rows}
        </div>
        <div ref={pane} className="min-w-0 flex-1 overflow-y-auto border-l border-stroke-soft pr-12 pl-34">
          {props.children}
        </div>
      </div>
    </div>
  );
}

/** A row of the list. */
export function SplitRow(props: { current: boolean; onSelect: () => void; children: ReactNode }) {
  return (
    <button
      data-nav
      role="option"
      aria-selected={props.current}
      onFocus={props.onSelect}
      onClick={props.onSelect}
      className={`my-2 flex h-54 w-full items-center gap-13 rounded-button border border-transparent px-12 text-left transition-colors duration-150 hover:bg-surface-up focus:border-accent ${props.current ? "bg-surface-up" : ""}`}
    >
      {props.children}
    </button>
  );
}

export function Facts({ facts }: { facts: [string, string][] }) {
  return (
    <dl className="grid grid-cols-[calc(var(--spacing)*90)_1fr] gap-y-6 text-small">
      {facts.map(
        ([name, value]) =>
          value && (
            <div key={name} className="contents">
              <dt className="text-dim">{name}</dt>
              <dd>{value}</dd>
            </div>
          ),
      )}
    </dl>
  );
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  if (!children || (Array.isArray(children) && !children.flat().some(Boolean))) return null;
  return (
    <section>
      <h3 className="mb-4 text-micro font-bold tracking-[0.1em] text-dim uppercase">{title}</h3>
      {children}
    </section>
  );
}

export function Line(props: { text: string; note: string; state: ReactNode; onClick: () => void }) {
  return (
    <button
      data-nav
      onClick={props.onClick}
      className="mt-4 flex w-full items-center gap-10 rounded-[calc(var(--spacing)*8)] border border-transparent px-10 py-7 text-left hover:bg-surface-up focus:border-accent focus:bg-surface-up"
    >
      <span className="min-w-0 flex-1">
        <span className="block truncate">{props.text}</span>
        <span className="mt-2 block text-micro wrap-anywhere text-dim">{props.note}</span>
      </span>
      <span className="text-small text-mid">{props.state}</span>
    </button>
  );
}
