import { useEffect, useRef, useState } from "react";
import { boxOf, controlsIn, nearest } from "./across";
import type { FileList } from "./bindings";
import { PillButton } from "./controls";
import { Icon } from "./icons";
import { useHints } from "./Hints";
import * as ipc from "./ipc";
import { isAccept, isCancel, useKeys } from "./keys";
import { toast } from "./store";
import { useNoTyping } from "./typing";

/** How far the triggers go. */
const PAGE = 10;
const lastPart = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? "";

/** Choose a file or a folder with a controller. With a mouse, the dialog of the desktop does this. */
export function FileChooser({ start, onClose }: { start: FileList; onClose: () => void }) {
  const [list, setList] = useState(start);
  const card = useRef<HTMLDivElement>(null);
  const rows = useRef<HTMLDivElement>(null);
  /** The folder you came out of, to go on from there. */
  const left = useRef("");
  useEffect(() => setList(start), [start]);
  useNoTyping();
  useHints([["Enter", "Select"], ...(list.folder ? [["f", "Use this folder"] as [string, string]] : []), [["PageUp", "PageDown"], "Scroll"], ["Escape", "Cancel"]]);

  const open = (next: Promise<FileList>) => void next.then(setList, (why) => toast(String(why)));
  const up = () => {
    left.current = lastPart(list.path);
    open(ipc.goUp());
  };
  const answer = (index: number | null) =>
    void ipc.answerFile(list.token, index).then(
      (taken) => (taken ? onClose() : toast("It is gone. Choose another one.")),
      (why) => toast(String(why)),
    );
  const cancel = () => {
    void ipc.answerFile(null, null);
    onClose();
  };
  const pick = (index: number) => (list.entries[index]!.isFolder ? open(ipc.goIntoFolder(list.token, index)) : answer(index));

  const focus = (row?: Element | null) => {
    if (!(row instanceof HTMLElement)) return;
    row.focus({ preventScroll: true });
    row.scrollIntoView({ block: "nearest" });
  };
  useEffect(() => {
    const before = document.activeElement;
    return () => {
      if (before instanceof HTMLElement) before.focus({ preventScroll: true });
    };
  }, []);
  useEffect(() => {
    const items = [...(rows.current?.querySelectorAll<HTMLElement>("[data-entry]") ?? [])];
    focus(items.find((row) => row.dataset.entry === left.current) ?? items[0] ?? rows.current?.querySelector("[data-nav]"));
    left.current = "";
  }, [list.token]);

  useKeys(({ key, repeat }) => {
    const view = card.current;
    const at = document.activeElement;
    if (!view) return true;
    if (isCancel(key)) repeat || cancel();
    else if (key === "f") list.folder && !repeat && answer(null);
    else if (!(at instanceof HTMLElement) || !view.contains(at)) focus(rows.current?.querySelector("[data-nav]"));
    else if (isAccept(key)) repeat || at.click();
    else if (key === "PageUp" || key === "PageDown") {
      const all = [...rows.current!.querySelectorAll("[data-nav]")];
      focus(all[Math.min(all.length - 1, Math.max(0, all.indexOf(at) + (key === "PageDown" ? PAGE : -PAGE)))]);
    } else {
      const level = key === "ArrowLeft" || key === "ArrowRight";
      const column = (c: Element) => c.closest("[data-column]");
      // Up and down stay in their column, apart from the buttons below both.
      const controls = controlsIn(view).filter((c) => level || !column(c) || !column(at) || column(c) === column(at));
      const to = controls[nearest(boxOf(at), controls.map(boxOf), key)];
      // The places end above where a long list goes on.
      focus(to ?? (key === "ArrowLeft" && rows.current!.contains(at) ? controls[0] : null));
    }
    return true;
  });

  const row = "flex h-38 w-full shrink-0 items-center gap-11 rounded-button border border-transparent px-12 text-left hover:bg-surface-up focus:border-accent focus:bg-surface-up";
  return (
    <div className="fixed inset-0 z-55 grid animate-fade place-items-center bg-[#0b1119c8]" onClick={cancel}>
      <div
        ref={card}
        role="dialog"
        aria-label={list.title}
        onClick={(event) => event.stopPropagation()}
        className="flex h-[min(78vh,calc(var(--spacing)*720))] w-[min(calc(100vw-var(--spacing)*80),calc(var(--spacing)*860))] animate-pop flex-col rounded-panel border border-stroke bg-surface shadow-[0_12px_40px_#000a]"
      >
        <header className="border-b border-stroke-soft px-22 py-14">
          <h2 className="truncate font-display text-large leading-tight font-bold">{list.title}</h2>
          <p className="mt-3 truncate text-small text-dim">{list.path}</p>
        </header>
        <div className="flex min-h-0 flex-1 gap-14 p-14">
          <nav data-column className="scroll-hidden flex w-170 shrink-0 flex-col gap-3 overflow-y-auto">
            {list.places.map((place, i) => (
              <button key={i} data-nav onClick={() => open(ipc.goToPlace(i))} className={`${row} text-mid`}>
                <span className="truncate">{place}</span>
              </button>
            ))}
          </nav>
          <div ref={rows} data-column className="flex min-w-0 flex-1 flex-col gap-2 overflow-y-auto">
            {list.canGoUp && (
              <button data-nav onClick={up} className={`${row} text-mid`}>
                <Icon name="back" className="size-17" />
                Up a folder
              </button>
            )}
            {list.entries.map((entry, i) => (
              <button key={entry.name} data-nav data-entry={entry.name} onClick={() => pick(i)} className={`${row} ${entry.fits ? "" : "text-dim"}`}>
                {entry.isFolder ? <Icon name="folder" className="size-17 shrink-0 text-accent" /> : <span className="w-17 shrink-0" />}
                <span className="truncate">{entry.name}</span>
              </button>
            ))}
            {list.entries.length === 0 && <p className="px-12 py-10 text-dim">{list.problem || (list.folder ? "No folders in here." : "This folder is empty.")}</p>}
          </div>
        </div>
        <footer className="flex h-56 shrink-0 items-center gap-8 border-t border-stroke-soft px-18">
          {list.folder && (
            <PillButton primary disabled={!!list.problem} onClick={() => answer(null)}>
              Use this folder
            </PillButton>
          )}
          <PillButton onClick={cancel}>Cancel</PillButton>
        </footer>
      </div>
    </div>
  );
}
