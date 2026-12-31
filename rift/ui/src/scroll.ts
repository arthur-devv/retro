import { useEffect, useMemo, useRef, type RefObject } from "react";

export interface Glide {
  /** Scroll there smoothly. */
  to(top: number): void;
  jump(top: number): void;
  /** Where it is going, or where it is. */
  target(): number;
}

/** Scrolling that eases to where it is going, for the wheel and for keys.
    `step` is how far one notch goes. A touchpad already moves smoothly. */
export function useGlide(ref: RefObject<HTMLElement | null>, step: () => number): Glide {
  const glide = useMemo(() => {
    let frame = 0;
    let at = 0;
    let to = 0;
    let last = 0;
    const stop = () => {
      cancelAnimationFrame(frame);
      frame = 0;
    };
    const move = (now: number) => {
      const view = ref.current;
      if (!view) return stop();
      const left = to - at;
      at = Math.abs(left) < 0.5 ? to : at + left * (1 - Math.exp(-Math.min((now - last) / 1000, 0.05) / 0.04));
      last = now;
      view.scrollTop = at;
      frame = at === to ? 0 : requestAnimationFrame(move);
    };
    return {
      target: () => (frame ? to : (ref.current?.scrollTop ?? 0)),
      to(top: number) {
        const view = ref.current;
        if (!view) return;
        to = Math.max(0, Math.min(top, view.scrollHeight - view.clientHeight));
        if (frame) return;
        at = view.scrollTop;
        last = performance.now();
        if (to !== at) frame = requestAnimationFrame(move);
      },
      jump(top: number) {
        stop();
        if (ref.current) ref.current.scrollTop = top;
      },
      stop,
    };
  }, [ref]);

  const notch = useRef(step);
  notch.current = step;
  useEffect(() => {
    const view = ref.current;
    if (!view) return;
    const wheel = (event: WheelEvent) => {
      if (event.ctrlKey || event.deltaY === 0) return;
      const notches = -(event as WheelEvent & { wheelDeltaY: number }).wheelDeltaY / 120;
      if (!Number.isInteger(notches)) return glide.stop();
      event.preventDefault();
      glide.to(glide.target() + notches * notch.current());
    };
    view.addEventListener("wheel", wheel, { passive: false });
    view.addEventListener("pointerdown", glide.stop);
    return () => {
      view.removeEventListener("wheel", wheel);
      view.removeEventListener("pointerdown", glide.stop);
      glide.stop();
    };
  }, [ref, glide]);
  return glide;
}
