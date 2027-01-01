import type { Game } from "./bindings";
import type { Hint } from "./buttons";
import { PillButton } from "./controls";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { useHints } from "./Hints";
import { isCancel, useKeys } from "./keys";

/** One picture at a time, at whole pixels where it fits. */
export function Lightbox(props: { game: Game; media: string[]; at: number; onMove: (at: number) => void; onClose: () => void }) {
  const { game, media, at, onMove, onClose } = props;
  const step = (by: number) => onMove((at + by + media.length) % media.length);
  useKeys(({ key, repeat }) => {
    if (key === "ArrowLeft") step(-1);
    else if (key === "ArrowRight") step(1);
    else if (isCancel(key) && !repeat) onClose();
    return true;
  });
  const several = media.length > 1;
  useHints([...(several ? [[["ArrowLeft", "ArrowRight"], "Previous, next"] as Hint] : []), ["Escape", "Close"]]);
  return (
    <div className="fixed inset-0 z-40 grid animate-fade place-items-center bg-[#0b0d11c0]" onClick={onClose}>
      <div
        role="dialog"
        aria-label="Media"
        onClick={(event) => event.stopPropagation()}
        className="flex h-[min(78vh,calc(var(--spacing)*820))] w-[min(72vw,calc(var(--spacing)*1180))] flex-col rounded-panel border border-stroke bg-surface"
      >
        <div className="relative min-h-0 flex-1 p-18">
          <img
            src={ipc.picture(media[at]!, game.id, game.cover)}
            alt=""
            onClick={() => (several ? step(1) : onClose())}
            className={`size-full object-contain ${several ? "cursor-pointer" : ""} ${media[at] === "box" ? "" : "[image-rendering:pixelated]"}`}
          />
          {several &&
            ([-1, 1] as const).map((by) => (
              <button
                key={by}
                aria-label={by < 0 ? "Previous" : "Next"}
                onClick={() => step(by)}
                className={`absolute top-1/2 grid size-42 -translate-y-1/2 place-items-center rounded-full border border-stroke bg-surface-up hover:bg-surface-press ${by < 0 ? "left-14" : "right-14"}`}
              >
                <Icon name={by < 0 ? "previous" : "next"} className="size-26" />
              </button>
            ))}
        </div>
        <div className="flex h-48 items-center gap-14 border-t border-stroke-soft px-18">
          <span className="tabular flex-1">
            {media[at] === "box" ? "Original box" : `${at + 1} / ${media.length}`}
          </span>
          {several && <span className="text-micro text-dim">Arrow keys to move</span>}
          <PillButton onClick={onClose}>Close</PillButton>
        </div>
      </div>
    </div>
  );
}
