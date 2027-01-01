import type { Hint } from "./buttons";
import { useHints } from "./Hints";
import { actionsOf, keyAt, pressKey, rowsOf, useTypingState } from "./typing";

const KEY = "grid h-34 place-items-center rounded-[calc(var(--spacing)*8)] border text-medium font-medium transition-colors duration-100";

/** Over the lower part, so that what is found stays in view. */
export function Keyboard() {
  const typing = useTypingState();
  useHints(
    [["Enter", "Type"], ["f", "Delete"], ["t", "Space"], ["s", "Clear"], ...(typing?.exact ? [[["q", "e"], "Capitals and signs"] as Hint] : []), ["Escape", "Done"]],
    !!typing,
  );
  if (!typing) return null;
  const on = keyAt(typing);
  const look = (key: string) => `${KEY} ${key === on ? "border-text bg-accent text-ground-deep" : "border-stroke bg-surface-soft hover:bg-surface-up"}`;
  return (
    <div className="fixed inset-x-0 bottom-0 z-70 flex justify-center px-20 pb-48">
      <div
        role="dialog"
        aria-label="On-screen keyboard"
        className="w-560 max-w-full animate-pop rounded-panel border border-stroke bg-surface p-12 shadow-[0_12px_40px_#000a]"
      >
        <div className="mb-10 flex h-30 items-center rounded-button border border-accent bg-surface-press px-12 text-medium whitespace-pre">
          <span className="min-w-0 truncate [direction:rtl]">
            <bdi>{typing.secret ? "•".repeat([...typing.text].length) : typing.text}</bdi>
          </span>
          <span className="h-16 w-2 shrink-0 bg-accent" />
          {!typing.text && <span className="ml-6 text-dim">{typing.label}</span>}
        </div>
        <div className="grid grid-cols-10 gap-5">
          {rowsOf(typing).flatMap((row) => [...row]).map((key) => (
            <button key={key} tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={() => pressKey(key)} className={look(key)}>
              {typing.exact ? key : key.toUpperCase()}
            </button>
          ))}
        </div>
        <div className="mt-5 grid auto-cols-fr grid-flow-col gap-5">
          {actionsOf(typing).map((key) => (
            <button key={key} tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={() => pressKey(key)} className={look(key)}>
              {key}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
