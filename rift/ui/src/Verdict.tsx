// How a project runs, shown and chosen.
import type { Outcome } from "./bindings";
import { Icon } from "./icons";
import { LOOKS, OUTCOMES } from "./outcome";

export function VerdictTag({ verdict, short, title }: { verdict: Outcome; short?: boolean; title?: string }) {
  const look = LOOKS[verdict];
  return (
    <span title={title ?? look.label} className={`flex h-21 shrink-0 items-center gap-4 rounded-full pr-8 pl-5 text-small font-bold whitespace-nowrap text-ground-deep ${look.fill}`}>
      <Icon name={look.icon} className="size-14" />
      {short ? look.short : look.label}
    </span>
  );
}

export function VerdictPicker({ value, onPick }: { value: Outcome | null; onPick: (verdict: Outcome) => void }) {
  return (
    <div data-row role="radiogroup" aria-label="How did it run?" className="grid grid-cols-[repeat(auto-fit,minmax(calc(var(--spacing)*165),1fr))] gap-10">
      {OUTCOMES.map((o) => {
        const look = LOOKS[o];
        const on = o === value;
        return (
          <button
            key={o}
            type="button"
            role="radio"
            aria-checked={on}
            data-nav
            onClick={() => onPick(o)}
            className={`relative flex items-center gap-12 rounded-panel border bg-linear-to-br to-transparent px-15 py-13 text-left transition duration-150 hover:brightness-120 focus:brightness-120 active:scale-98 ${on ? `${look.chosen} ring-3` : look.card}`}
          >
            <Icon name={look.icon} className={`size-24 shrink-0 ${look.text}`} />
            <span className="min-w-0">
              <span className="block leading-tight font-bold text-text">{look.label}</span>
              <span className="mt-4 block text-small leading-[1.35] text-mid">{look.about}</span>
            </span>
            {on && (
              <span className={`absolute top-7 right-7 grid size-16 place-items-center rounded-full text-ground-deep ${look.fill}`}>
                <Icon name="check" className="size-11" />
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
