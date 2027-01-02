import { useEffect, useRef, useState, type ReactNode } from "react";
import { Icon, type IconName } from "./icons";
import { useHints } from "./Hints";
import { moveFocus, useFocusKeys } from "./keys";
import { useGlide } from "./scroll";
import { useNoTyping } from "./typing";

export function PillButton(props: {
  children: ReactNode;
  onClick: () => void;
  primary?: boolean;
  disabled?: boolean;
  /** Something that stays on until it is chosen again. */
  on?: boolean;
}) {
  const look = props.primary
    ? "border-accent bg-accent font-semibold text-ground-deep focus:border-text focus:ring-1 focus:ring-text"
    : "border-stroke text-mid hover:border-accent hover:bg-surface-up hover:text-text focus:border-accent focus:text-text";
  return (
    <button
      type="button"
      data-nav
      aria-pressed={props.on}
      disabled={props.disabled}
      onClick={props.onClick}
      className={`h-32 shrink-0 rounded-button border px-13 text-small transition duration-150 active:scale-96 disabled:pointer-events-none disabled:opacity-45 ${look} ${props.on ? "border-accent bg-surface-press text-text focus:border-text" : ""}`}
    >
      {props.children}
    </button>
  );
}

/** Above a page that covers the library. */
export function PageHeader(props: { title: string; facts: (string | false)[]; back?: string; onClose: () => void }) {
  return (
    <header className="flex h-64 shrink-0 items-center gap-22 border-b border-stroke-soft">
      <button onClick={props.onClose} className="flex items-center gap-7 text-small text-mid hover:text-text">
        <Icon name="back" className="size-17" />
        {props.back ?? "Back"}
      </button>
      <div className="min-w-0">
        <h1 className="truncate font-display text-title leading-tight font-bold tracking-[-0.017em]">{props.title}</h1>
        <div className="tabular truncate text-micro whitespace-pre text-dim">{props.facts.filter(Boolean).join("  ·  ")}</div>
      </div>
    </header>
  );
}

/** A dialog over everything. The first control is selected when it opens. */
export function Sheet(props: { title: string; onClose: () => void; children?: ReactNode; actions: ReactNode; wide?: boolean }) {
  const card = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  useGlide(body, () => 80);
  useFocusKeys(card, props.onClose, true);
  useHints([["Enter", "Select"], ["Escape", "Close"]]);
  useNoTyping();
  useEffect(() => {
    const before = document.activeElement;
    if (!card.current?.contains(before)) moveFocus(card.current, 1);
    return () => {
      if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    };
  }, []);
  // A button can go away while it has the focus, as when an install begins.
  useEffect(() => {
    if (document.activeElement === document.body) moveFocus(card.current, 1);
  });
  return (
    <div className="fixed inset-0 z-50 grid animate-fade place-items-center bg-[#0b1119c8]" onClick={props.onClose}>
      <div
        ref={card}
        role="dialog"
        aria-label={props.title}
        onClick={(event) => event.stopPropagation()}
        className={`flex max-h-[86vh] ${props.wide ? "w-760" : "w-560"} max-w-[calc(100vw-var(--spacing)*60)] animate-pop flex-col gap-14 rounded-panel border border-stroke bg-surface p-24 shadow-[0_12px_40px_#000a]`}
      >
        <h2 className="font-display text-large leading-tight font-bold">{props.title}</h2>
        <div ref={body} className="min-h-0 overflow-y-auto text-body leading-[1.5] text-mid">
          {props.children}
        </div>
        <div className="flex flex-wrap gap-9">{props.actions}</div>
      </div>
    </div>
  );
}

export interface Choice {
  key: string;
  label: string;
  /** Small, on the right. */
  note?: string;
  /** Small, below the label. */
  detail?: string;
  count?: number;
  mark?: ReactNode;
}

/** The list a picker drops down. It takes the keys while it is open. */
export function Menu(props: {
  title: string;
  choices: Choice[];
  value: string;
  onPick: (key: string) => void;
  onClose: () => void;
  className?: string;
  header?: ReactNode;
  footer?: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  useGlide(list, () => 100);
  useFocusKeys(panel, props.onClose);
  useHints([["Enter", "Select"], ["Escape", "Close"]]);
  useEffect(() => {
    const chosen = panel.current?.querySelector<HTMLElement>("[data-chosen=true]");
    if (chosen) {
      chosen.focus({ preventScroll: true });
      chosen.scrollIntoView({ block: "center" });
    } else moveFocus(panel.current, 1);
  }, []);
  return (
    <>
      <div className="fixed inset-0 z-30" onClick={props.onClose} onContextMenu={(e) => (e.preventDefault(), props.onClose())} />
      <div
        ref={panel}
        role="listbox"
        aria-label={props.title}
        className={`absolute top-[calc(100%+var(--spacing)*8)] z-40 flex origin-top animate-pop flex-col rounded-menu border border-stroke bg-surface p-7 shadow-[0_10px_30px_#000a] ${props.className ?? "right-0 w-208"}`}
      >
        <div className="px-11 pt-8 pb-7 text-micro font-bold tracking-[0.09em] text-mid uppercase">{props.title}</div>
        {props.header}
        <div ref={list} className="scroll-hidden max-h-[min(calc(var(--spacing)*470),calc(100vh-var(--spacing)*140))] overflow-y-auto">
          {props.choices.map((choice) => {
            const chosen = choice.key === props.value;
            return (
              <button
                key={choice.key}
                data-nav
                data-chosen={chosen}
                role="option"
                aria-selected={chosen}
                onClick={() => props.onPick(choice.key)}
                className={`flex min-h-35 w-full items-center gap-9 rounded-[calc(var(--spacing)*8)] px-11 text-left hover:bg-surface-press focus:bg-surface-press ${chosen ? "bg-surface-soft" : ""}`}
              >
                {choice.mark}
                <span className="min-w-0 flex-1 py-4">
                  <span className={`block truncate ${chosen ? "text-accent" : ""}`}>
                    {choice.label}
                    {choice.count !== undefined && <span className="tabular ml-7 text-micro text-dim">{choice.count}</span>}
                  </span>
                  {choice.detail && <span className="block text-micro text-dim">{choice.detail}</span>}
                </span>
                {choice.note && <span className={`tabular text-small ${chosen ? "text-accent" : "text-dim"}`}>{choice.note}</span>}
                {chosen && !choice.note && <Icon name="check" className="size-15 text-accent" />}
              </button>
            );
          })}
        </div>
        {props.footer}
      </div>
    </>
  );
}

/** One of a few, in a button that opens them. The first one is the usual. */
export function Dropdown<T extends string>(props: { name: string; choices: { key: T; label: string }[]; value: T; onPick: (key: T) => void; className?: string }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const label = props.choices.find((c) => c.key === props.value)!.label;
  const changed = props.value !== props.choices[0]!.key;
  /** The keyboard goes on from here. */
  const close = () => {
    setOpen(false);
    button.current?.focus({ preventScroll: true });
  };
  return (
    <div className="relative">
      <button
        ref={button}
        data-nav
        aria-label={`${props.name}: ${label}`}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={`flex h-32 items-center gap-7 rounded-button border pr-9 pl-12 text-small transition-colors hover:bg-surface-up focus:border-accent ${open || changed ? "border-accent text-text" : "border-stroke text-mid"}`}
      >
        {label}
        <Icon name="open" className={`size-14 transition-transform duration-200 ${open ? "rotate-180" : ""}`} />
      </button>
      {open && (
        <Menu
          title={props.name}
          choices={props.choices}
          value={props.value}
          className={props.className}
          onClose={close}
          onPick={(key) => {
            props.onPick(key as T);
            close();
          }}
        />
      )}
    </div>
  );
}

/** A pill that opens a menu. */
export function Picker(props: {
  name: string;
  label: string;
  mark?: ReactNode;
  highlighted: boolean;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}) {
  return (
    <div className="relative">
      <button
        data-nav
        aria-label={`${props.name}: ${props.label}`}
        aria-expanded={props.open}
        onClick={props.onToggle}
        className={`flex h-38 max-w-188 items-center gap-6 rounded-full border pr-11 pl-14 text-small transition-colors duration-150 hover:bg-surface-press focus:border-text ${
          props.open ? "bg-surface-press" : "bg-surface-soft"
        } ${props.open || props.highlighted ? "border-accent" : "border-stroke"}`}
      >
        {props.mark}
        <span className="truncate">{props.label}</span>
        <Icon
          name="open"
          className={`size-15 transition-transform duration-200 ${props.open ? "rotate-180" : ""} ${props.highlighted ? "text-accent" : "text-mid"}`}
        />
      </button>
      {props.open && props.children}
    </div>
  );
}

export function RoundButton(props: { icon: IconName; label: string; onClick: () => void; spinning?: boolean; open?: boolean }) {
  return (
    <button
      aria-label={props.label}
      onClick={props.onClick}
      className={`group relative grid size-38 place-items-center rounded-full border transition duration-150 hover:bg-surface-press hover:text-text active:scale-94 ${
        props.open ? "border-accent bg-surface-press text-text focus:border-text" : "border-stroke bg-surface-soft text-mid"
      }`}
    >
      <Icon name={props.icon} className={`size-17 ${props.spinning ? "animate-spin text-text" : ""}`} />
      {!props.open && (
        <span className="pointer-events-none absolute top-[calc(100%+var(--spacing)*8)] z-40 rounded-[calc(var(--spacing)*8)] bg-surface-up px-9 py-5 text-small whitespace-nowrap text-text opacity-0 transition-opacity group-hover:opacity-100 group-hover:delay-450">
          {props.label}
        </span>
      )}
    </button>
  );
}
