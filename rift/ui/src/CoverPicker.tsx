import { useEffect, useMemo, useRef, useState } from "react";
import type { Folder, Game, Place } from "./bindings";
import { PillButton } from "./controls";
import { lastPlayed } from "./format";
import { useHints } from "./Hints";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { isAccept, isCancel, moveFocus, useKeys } from "./keys";
import { toast, useRift } from "./store";
import { Tiles, type Edge, type Layout } from "./Tiles";

const PLACES: { place: Place; label: string }[] = [
  { place: "recent", label: "Recent" },
  { place: "pictures", label: "Pictures" },
  { place: "downloads", label: "Downloads" },
  { place: "desktop", label: "Desktop" },
  { place: "home", label: "Home" },
];

interface Cell {
  name: string;
  note: string;
  isFolder: boolean;
  picture: string;
}

/** Choose a cover from this computer, or from iiDB after you search it. */
export function CoverPicker({ game, canReset, onClose }: { game: Game; canReset: boolean; onClose: () => void }) {
  const iidb = useRift((s) => s.iidb);
  const [online, setOnline] = useState(false);
  const [folder, setFolder] = useState<Folder | null>(null);
  const [selected, setSelected] = useState<string | null>(null);

  const rail = useRef<HTMLDivElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const foot = useRef<HTMLDivElement>(null);
  const zones = [rail, form, foot];
  /** Off the pictures, which have no focus of their own. */
  const [aside, setAside] = useState(false);
  // What had the focus can be gone without it having said so.
  useEffect(() => {
    if (aside && document.activeElement === document.body) setAside(false);
  });
  const toCells = () => (document.activeElement as HTMLElement | null)?.blur();

  const show = (next: Promise<Folder>) => {
    setOnline(false);
    next.then(
      (folder) => {
        setFolder(folder);
        setSelected(null);
      },
      (why) => toast(String(why)),
    );
  };
  useEffect(() => {
    show(ipc.browsePictures(null));
    return () => void ipc.clearIidb();
  }, []);

  const cells: Cell[] = useMemo(() => {
    if (online) {
      return iidb.results.map((r) => ({
        name: r.title,
        note: r.note,
        isFolder: false,
        picture: r.preview && ipc.picture("iidb", r.preview),
      }));
    }
    return (folder?.entries ?? []).map((e, i) => ({
      name: e.name,
      note: folder!.place === "recent" ? lastPlayed(e.modified) : "",
      isFolder: e.isFolder,
      picture: e.isFolder ? "" : ipc.picture("file", `${folder!.token}/${i}`),
    }));
  }, [online, iidb.results, folder]);
  const ids = useMemo(() => cells.map((_, i) => String(i)), [cells]);
  useEffect(() => setSelected(null), [iidb.choosingTitle]);
  const current = cells[Number(selected ?? 0)];

  const done = (outcome: Promise<void>, said: string) =>
    outcome.then(
      () => {
        toast(said);
        onClose();
      },
      (why) => toast(`Could not change the cover: ${why}`),
    );
  const use = (id: string) => {
    const index = Number(id);
    const cell = cells[index];
    if (!cell) return;
    if (online) {
      if (iidb.busy) return;
      if (iidb.choosingTitle) return void ipc.openIidbTitle(index);
      done(ipc.chooseIidbCover(index), "Fetching that cover from iiDB…");
    } else if (cell.isFolder) show(ipc.enterFolder(folder!.token, index));
    else done(ipc.setCover(game.id, folder!.token, index), "Cover set.");
  };

  useKeys(({ key, repeat }) => {
    const at = document.activeElement;
    const zone = zones.find((z) => z.current?.contains(at));
    if (key === "Escape" || (isCancel(key) && (online || !folder?.canGoUp))) {
      if (!repeat) onClose();
    } else if (key === "Backspace") {
      if (!repeat) show(ipc.leaveFolder());
    } else if (!zone) return false;
    else if (isAccept(key)) {
      if (!repeat && at instanceof HTMLElement) at.click();
    } else if (zone === rail && key === "ArrowRight") toCells();
    else if (zone === form && key === "ArrowDown") toCells();
    else if (zone === foot && key === "ArrowUp") toCells();
    else if (key === "ArrowUp" || key === "ArrowLeft") zone === form && key === "ArrowUp" ? undefined : moveFocus(zone.current, -1);
    else if (key === "ArrowDown" || key === "ArrowRight") moveFocus(zone.current, 1);
    return true;
  });
  useHints([["Enter", aside ? "Select" : current?.isFolder ? "Open folder" : "Use"], ["Escape", "Close"]]);
  const leave = (edge: Edge) => {
    const zone = { left: rail, up: online ? form : null, down: foot }[edge];
    if (!zone) return false;
    const here = zone === rail ? zone.current?.querySelector<HTMLElement>("[aria-current=true]") : null;
    here ? here.focus() : moveFocus(zone.current, 1);
    return true;
  };

  const layout = (width: number, _: number, unit: number): Layout => {
    const gap = Math.round(10 * unit);
    const columns = Math.max(1, Math.floor(width / (148 * unit)));
    const tile = Math.floor((width - 8 * unit) / columns) - gap;
    return { columns, tile, gap, rowHeight: Math.round(172 * unit), pad: 2, top: 2 };
  };
  const empty = online
    ? iidb.busy
      ? "Contacting iiDB…"
      : iidb.status || "Search sends the title to iiDB."
    : folder?.place === "recent"
      ? "Nothing saved in those folders yet"
      : "No images or folders here";
  const hint = online
    ? iidb.busy
      ? "Contacting iiDB…"
      : iidb.status
    : folder?.canGoUp
      ? "Double-click or Enter to use  ·  Backspace goes up  ·  Esc closes"
      : "Double-click or Enter to use  ·  Esc closes";
  return (
    <div className="fixed inset-0 z-50 grid animate-fade place-items-center bg-[#0b0d11e6]" onClick={onClose}>
      <Wall />
      <div
        role="dialog"
        aria-label={`Cover for ${game.title}`}
        onClick={(event) => event.stopPropagation()}
        onContextMenu={(event) => event.preventDefault()}
        onFocus={(event) => setAside(zones.some((z) => z.current?.contains(event.target)))}
        onBlur={() => setAside(false)}
        className="flex h-[min(calc(100vh-var(--spacing)*110),calc(var(--spacing)*760))] w-[min(calc(100vw-var(--spacing)*120),calc(var(--spacing)*1100))] animate-pop flex-col rounded-panel border border-stroke bg-surface"
      >
        <header className="flex items-start gap-16 border-b border-stroke-soft px-22 py-14">
          <div className="min-w-0 flex-1">
            <h2 className="truncate text-large leading-tight font-semibold">Cover for {game.title}</h2>
            {online ? (
              <IidbForm key={game.id} ref={form} game={game} />
            ) : (
              <p className="mt-3 truncate text-micro text-dim">
                {folder?.place === "recent" ? "Newest images from Downloads, Pictures and Desktop" : folder?.path}
              </p>
            )}
          </div>
          <button aria-label="Close" onClick={onClose} className="grid size-30 place-items-center rounded-full text-mid hover:bg-surface-up hover:text-text">
            <Icon name="close" className="size-16" />
          </button>
        </header>

        <div className="flex min-h-0 flex-1 gap-14 p-14">
          <nav ref={rail} className="flex w-150 shrink-0 flex-col gap-2">
            <PlaceButton label="iiDB" here={online} onClick={() => setOnline(true)} />
            {PLACES.map((p) => (
              <PlaceButton key={p.place} label={p.label} here={!online && folder?.place === p.place} onClick={() => show(ipc.browsePictures(p.place))} />
            ))}
            {!online && folder?.canGoUp && (
              <button
                data-nav
                onClick={() => show(ipc.leaveFolder())}
                className="mt-10 h-34 rounded-button border border-stroke text-small text-mid hover:bg-surface-up focus:border-accent"
              >
                Up a folder
              </button>
            )}
          </nav>
          {cells.length > 0 ? (
            <Tiles
              key={online ? `iidb ${iidb.choosingTitle}` : folder!.token}
              ids={ids}
              layout={layout}
              selected={selected}
              onSelect={setSelected}
              onOpen={use}
              active={!aside}
              onEdge={leave}
              byClick
            >
              {(id, { width, selected }) => <CellView cell={cells[Number(id)]!} width={width} selected={selected} onSelect={() => setSelected(id)} onUse={() => use(id)} />}
            </Tiles>
          ) : (
            <>
              <EdgeKeys active={!aside} onEdge={leave} />
              <p className="m-auto max-w-420 text-center text-dim">{online || folder ? empty : ""}</p>
            </>
          )}
        </div>

        <footer ref={foot} className="flex h-56 items-center gap-8 border-t border-stroke-soft px-18">
          <span className="min-w-0 flex-1 truncate text-micro whitespace-pre text-dim">{hint}</span>
          <PillButton disabled={!canReset} onClick={() => done(ipc.resetCover(game.id), "Back to the default cover.")}>
            Use default cover
          </PillButton>
          <PillButton primary disabled={!current || (online && iidb.busy)} onClick={() => use(selected ?? "0")}>
            {current?.isFolder ? "Open folder" : !online ? "Use this image" : iidb.choosingTitle ? "Show covers" : "Download and use"}
          </PillButton>
        </footer>
      </div>
    </div>
  );
}

/** Stands in for the pictures when there are none. */
function EdgeKeys({ active, onEdge }: { active: boolean; onEdge: (edge: Edge) => boolean }) {
  useKeys(({ key }) => {
    const edge = ({ ArrowLeft: "left", ArrowUp: "up", ArrowDown: "down" } as const)[key];
    return !!edge && onEdge(edge);
  }, active);
  return null;
}

/** First inside a dialog, so that what nothing in it uses stops here. */
function Wall() {
  useKeys(() => true);
  return null;
}

function PlaceButton({ label, here, onClick }: { label: string; here: boolean; onClick: () => void }) {
  return (
    <button
      data-nav
      aria-current={here}
      onClick={onClick}
      className={`h-34 rounded-button border border-transparent px-12 text-left hover:text-text focus:border-accent ${here ? "bg-surface-press" : "text-mid hover:bg-surface-up"}`}
    >
      {label}
    </button>
  );
}

function CellView(props: { cell: Cell; width: number; selected: boolean; onSelect: () => void; onUse: () => void }) {
  const { cell, selected } = props;
  const [failed, setFailed] = useState("");
  const drawn = cell.picture && failed !== cell.picture;
  return (
    <button
      onClick={props.onSelect}
      onDoubleClick={props.onUse}
      title={cell.name}
      className={`flex h-162 flex-col items-center gap-6 rounded-button border p-8 transition-colors ${selected ? "border-accent bg-surface-press" : "border-stroke-soft bg-surface-soft hover:bg-surface-up"}`}
      style={{ width: props.width }}
    >
      <span className="grid min-h-0 w-full flex-1 place-items-center">
        {cell.isFolder ? (
          <Icon name="folder" className="size-52 text-dim" />
        ) : drawn ? (
          <img src={cell.picture} alt="" decoding="async" onError={() => setFailed(cell.picture)} className="size-full min-h-0 object-contain" />
        ) : (
          <Icon name="picture" className="size-34 text-stroke" />
        )}
      </span>
      <span className="w-full text-center">
        <span className={`block truncate text-micro ${selected ? "text-text" : "text-dim"}`}>{cell.name}</span>
        {cell.note && <span className="tabular block truncate text-[calc(var(--spacing)*9)] text-dim">{cell.note}</span>}
      </span>
    </button>
  );
}

/** Nothing is sent until you search. */
function IidbForm({ game, ref }: { game: Game; ref: React.RefObject<HTMLFormElement | null> }) {
  const { hasKey, busy, art } = useRift((s) => s.iidb);
  const [title, setTitle] = useState(game.title);
  const [key, setKey] = useState("");
  const input = "h-32 rounded-button border border-stroke bg-surface-soft px-10 text-small text-text placeholder:text-dim focus:border-accent";
  const search = async () => {
    try {
      if (!hasKey) await ipc.setIidbKey(key);
      setKey("");
      await ipc.searchIidb(game.id, title);
    } catch (why) {
      toast(String(why));
    }
  };
  return (
    <form
      ref={ref}
      onSubmit={(event) => {
        event.preventDefault();
        // On to the results.
        (document.activeElement as HTMLElement | null)?.blur();
        if (!busy) search();
      }}
      className="mt-8 flex flex-wrap items-center gap-8"
    >
      {!hasKey && (
        <input
          data-nav
          type="password"
          aria-label="iiDB API key"
          placeholder="iiDB API key for this session"
          maxLength={1024}
          value={key}
          onChange={(event) => setKey(event.target.value)}
          className={`${input} w-230`}
        />
      )}
      <input data-nav aria-label="Title" maxLength={200} spellCheck={false} value={title} onChange={(event) => setTitle(event.target.value)} className={`${input} w-260`} />
      <button hidden type="submit" />
      <PillButton primary disabled={busy} onClick={() => ref.current?.requestSubmit()}>
        Search
      </PillButton>
      <PillButton disabled={busy} onClick={() => ipc.setIidbArt(art === "iisu" ? "originalBox" : "iisu")}>
        {art === "iisu" ? "iiSU covers" : "Original box art"}
      </PillButton>
      <button
        type="button"
        data-nav
        onClick={() => ipc.openWebsite("https://iidb.iisu.network/").catch((why) => toast(String(why)))}
        className="text-micro text-accent underline focus:text-text"
      >
        Artwork source: iiDB
      </button>
    </form>
  );
}
