import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { isAccept, useKeys } from "./keys";
import { useGlide } from "./scroll";

/** Size of an element and the length of one spacing step inside it. */
export function useSize(ref: RefObject<HTMLElement | null>) {
  const [size, setSize] = useState({ width: 0, height: 0, unit: 1 });
  useLayoutEffect(() => {
    const element = ref.current!;
    const measure = () =>
      setSize({
        // With the scroll bar, which fits in the margin.
        width: element.offsetWidth,
        height: element.clientHeight,
        unit: Math.min(2, Math.max(0.8, innerHeight / 1080)),
      });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [ref]);
  return size;
}

export interface Layout {
  columns: number;
  /** Width of one tile. */
  tile: number;
  gap: number;
  rowHeight: number;
  /** Around all of them: at the sides, and above. */
  pad: number;
  top: number;
}
export interface Tile {
  width: number;
  selected: boolean;
  /** False while the pointer rests because keys are in charge. */
  hoverable: boolean;
}
export type Edge = "left" | "up" | "down";

const OVERSCAN = 2;

/** Tiles in rows, of which only those near the window exist. */
export function Tiles(props: {
  ids: string[];
  layout: (width: number, height: number, unit: number) => Layout;
  selected: string | null;
  onSelect: (id: string) => void;
  onOpen: (id: string) => void;
  active: boolean;
  /** Any other key, for the selected tile. */
  onKey?: (key: string, id: string) => boolean;
  /** An arrow key leaves on this side. True when there is somewhere to go. */
  onEdge?: (edge: Edge) => boolean;
  /** The last row is near. More may be added at the end. */
  onEnd?: () => void;
  /** The pointer selects by clicking, not by passing over. */
  byClick?: boolean;
  className?: string;
  children: (id: string, tile: Tile) => ReactNode;
}) {
  const { ids, onSelect, onOpen, onKey, onEdge } = props;
  const view = useRef<HTMLDivElement>(null);
  const { width, height, unit } = useSize(view);
  const { columns, tile, gap, rowHeight, pad, top } = props.layout(width, height, unit);
  const ready = width > 0;
  const lines = Math.ceil(ids.length / columns);

  const [scroll, setScroll] = useState(0);
  const glide = useGlide(view, () => rowHeight * 2);
  const index = Math.max(0, props.selected ? ids.indexOf(props.selected) : 0);

  // The pointer rests while keys are in charge, even as tiles move under it.
  const [byKeys, setByKeys] = useState(false);
  const pointer = useRef("");

  const reveal = (to: number, animated: boolean) => {
    const from = glide.target();
    const y = Math.floor(to / columns) * rowHeight;
    const next = y < from ? y : y + rowHeight + top > from + height ? y + rowHeight + top - height : from;
    if (next !== from) animated ? glide.to(next) : glide.jump(next);
  };
  const select = (to: number) => {
    const next = ids[Math.min(ids.length - 1, Math.max(0, to))];
    if (next === undefined) return;
    setByKeys(true);
    onSelect(next);
    reveal(ids.indexOf(next), true);
  };

  // Keep the selected one in sight when the layout or the order changes.
  const before = useRef(ids);
  useLayoutEffect(() => {
    const old = before.current;
    before.current = ids;
    // More at the end moves nothing.
    if (old !== ids && ids.length > old.length && old.every((id, i) => id === ids[i])) return;
    if (ready) reveal(index, false);
  }, [columns, rowHeight, ids]);

  useKeys(({ key, repeat }) => {
    const page = columns * Math.max(1, Math.floor(height / rowHeight));
    const steps: Record<string, number> = {
      ArrowLeft: -1,
      ArrowRight: 1,
      PageUp: -page,
      PageDown: page,
      Home: -ids.length,
      End: ids.length,
    };
    const last = Math.floor(index / columns) >= lines - 1;
    const edge = key === "ArrowUp" && index < columns ? "up" : key === "ArrowDown" && last ? "down" : key === "ArrowLeft" && index % columns === 0 ? "left" : null;
    if (edge && !repeat && onEdge?.(edge)) return true;
    if (key === "ArrowUp") index >= columns && select(index - columns);
    // Down from a full row onto a short last one lands on its last tile.
    else if (key === "ArrowDown") !last && select(index + columns);
    else if (key in steps) select(index + steps[key]!);
    else if (isAccept(key) && !repeat) ids[index] !== undefined && onOpen(ids[index]);
    else return !repeat && ids[index] !== undefined && (onKey?.(key, ids[index]) ?? false);
    return true;
  }, props.active);

  const first = Math.max(0, Math.floor(scroll / rowHeight) - OVERSCAN);
  const last = Math.min(lines, Math.ceil((scroll + height) / rowHeight) + OVERSCAN);
  const ending = ready && last >= lines - 1;
  const { onEnd } = props;
  useEffect(() => {
    if (ending) onEnd?.();
  }, [ending, ids]);
  return (
    <div
      ref={view}
      onScroll={(event) => setScroll(event.currentTarget.scrollTop)}
      className={`relative min-h-0 flex-1 overflow-x-hidden overflow-y-auto ${props.className ?? ""}`}
    >
      {ready && (
        <div className="relative" style={{ height: top + lines * rowHeight }}>
          {ids.slice(first * columns, last * columns).map((id, i) => {
            const at = first * columns + i;
            return (
              <div
                key={id}
                className="absolute hover:z-1"
                style={{
                  left: Math.round(pad) + (at % columns) * (tile + gap),
                  top: top + Math.floor(at / columns) * rowHeight,
                  zIndex: at === index ? 1 : undefined,
                }}
                onPointerMove={(event) => {
                  const spot = `${event.clientX} ${event.clientY}`;
                  if (byKeys && spot === pointer.current) return;
                  pointer.current = spot;
                  if (byKeys) setByKeys(false);
                  if (at !== index && !props.byClick) onSelect(id);
                }}
              >
                {props.children(id, { width: tile, selected: at === index, hoverable: !byKeys })}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

/** The selection, which moves on when what it was on is gone. */
export function useSelected(ids: string[] | null) {
  const [selected, setSelected] = useState<string | null>(null);
  useEffect(() => {
    if (ids && selected && !ids.includes(selected)) setSelected(ids[0] ?? null);
  }, [ids, selected]);
  return [selected, setSelected] as const;
}
