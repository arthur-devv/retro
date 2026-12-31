import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import type { Status } from "./bindings";
import { Menu, Picker, RoundButton } from "./controls";
import { COVER_NAMES, COVER_ROWS, plural, STATUS_LABELS, STATUSES } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { ConsoleMark, StatusMark } from "./marks";
import { useRift } from "./store";
import type { CatalogueMenu } from "./Catalogue";
import { PLACES, type Place, type View } from "./view";

export type MenuName = "" | "show" | "consoles" | "settings" | "filters" | CatalogueMenu;

export function TopBar(props: {
  view: View;
  onView: (change: Partial<View>) => void;
  search: string;
  onSearch: (text: string) => void;
  field: RefObject<HTMLInputElement | null>;
  menu: MenuName;
  onMenu: (menu: MenuName) => void;
  onPage: (page: "portraits" | "collections" | "missing" | "emulators" | "native" | "computer") => void;
}) {
  const { view, onView, search, onSearch, field, menu, onMenu } = props;
  const { filters } = view;
  const discovering = view.place === "discover";
  const consoles = useRift((s) => s.consoles);
  const total = useRift((s) => s.games.size);
  const refreshing = useRift((s) => s.refreshing);
  const missing = useRift((s) => s.emulators.requiredMissing);
  const updates = useRift((s) => s.emulators.updates);
  const portUpdates = useRift((s) => s.ports.updates);
  const projectUpdates = useRift((s) => s.projects.updates);
  const console = consoles.find((c) => c.shortName === filters.console);
  const close = () => onMenu("");
  const toggle = (name: MenuName) => onMenu(menu === name ? "" : name);

  const shown = filters.status ?? (filters.favourites ? "favourites" : filters.favourites === false ? "others" : "");
  const labels: Record<string, string> = { ...STATUS_LABELS, favourites: "Favourites", others: "Not favourites", "": "Show" };
  const extra =
    filters.genres.length + filters.decades.length + filters.franchises.length + (filters.status && filters.favourites !== null ? 1 : 0);

  return (
    <header className="relative z-20 flex h-64 shrink-0 items-center gap-9 border-b border-stroke bg-surface px-18 [--spacing:min(clamp(0.8px,100vh/1080,2px),100vw/1060)]">
      <img src="/logo.svg" alt="Rift" className="size-34" />
      <Tabs place={view.place} updates={projectUpdates} onPick={(place) => (close(), onView({ place }))} />
      <div className="flex-1" />

      <label
        className={`flex h-38 w-210 min-w-118 shrink items-center gap-8 rounded-full border border-stroke bg-surface-soft px-13 text-dim transition-colors focus-within:border-accent focus-within:bg-surface-press focus-within:text-accent`}
      >
        <Icon name="search" className="size-16" />
        <input
          ref={field}
          value={search}
          placeholder={discovering ? "Search projects" : "Search"}
          aria-label={discovering ? "Search projects" : "Search"}
          spellCheck={false}
          onFocus={close}
          onChange={(event) => {
            onSearch(event.target.value);
            if (event.target.value && view.place === "home") onView({ place: "library" });
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
            // Once empties the field, twice leaves it.
            if (event.key === "Escape" && search) {
              event.preventDefault();
              onSearch("");
            }
          }}
          className="min-w-0 flex-1 bg-transparent text-text placeholder:text-dim"
        />
        {search && (
          <button aria-label="Clear" onClick={() => onSearch("")} className="text-dim hover:text-text">
            <Icon name="close" className="size-14" />
          </button>
        )}
      </label>

      {/* These are about your library. The catalogue has its own. */}
      {!discovering && (
      <>
      <Picker name="Show" label={labels[shown] + (extra ? `  +${extra}` : "")} highlighted={!!shown || extra > 0} open={menu === "show"} onToggle={() => toggle("show")}>
        <Menu
          title="Show"
          value={shown}
          onClose={close}
          choices={[
            { key: "", label: "All" },
            { key: "favourites", label: "Favourites", mark: <Icon name="starred" className="size-15 text-gold" /> },
            ...STATUSES.map((s) => ({ key: s, label: STATUS_LABELS[s], mark: <StatusMark status={s} className="size-13" /> })),
          ]}
          onPick={(key) => {
            const next = key === shown ? "" : key;
            const status = STATUSES.includes(next as Status) ? (next as Status) : null;
            onView({ place: "library", filters: { ...filters, status, favourites: next === "favourites" || null } });
            close();
          }}
        />
      </Picker>

      <Picker
        name="Console"
        label={console?.name ?? "All consoles"}
        mark={console && <ConsoleMark console={console} className="size-20" />}
        highlighted={!!console}
        open={menu === "consoles"}
        onToggle={() => toggle("consoles")}
      >
        <Menu
          title="Console"
          className="right-0 w-352"
          value={filters.console}
          onClose={close}
          choices={[
            { key: "", label: "All consoles", count: total },
            ...consoles.map((c) => ({
              key: c.shortName,
              label: c.name,
              count: c.count,
              note: c.year ? String(c.year) : "",
              mark: <ConsoleMark console={c} />,
            })),
          ]}
          onPick={(key) => {
            onView({ place: "library", filters: { ...filters, console: key } });
            close();
          }}
        />
      </Picker>

      <RoundButton icon="refresh" label={refreshing ? "Refreshing…" : "Refresh library"} spinning={refreshing} onClick={() => refreshing || ipc.refresh()} />
      </>
      )}

      <div className="relative">
        <RoundButton icon="settings" label="Settings" open={menu === "settings"} onClick={() => toggle("settings")} />
        {menu === "settings" && (
          <Menu
            title="Cover size"
            className="right-0 w-242"
            value={String(view.coverSize)}
            onClose={close}
            choices={[
              ...COVER_NAMES.map((name, i) => ({ key: String(i), label: name, note: `${COVER_ROWS[i]} rows` })),
              { key: "portraits", label: "Portrait covers…" },
              { key: "filters", label: "More filters…" },
              { key: "collections", label: "Collections" },
              { key: "missing", label: "Missing Games" },
              {
                key: "emulators",
                label: "Emulators",
                note: missing ? `${missing} needed` : updates ? plural(updates, "update", "updates") : "",
              },
              { key: "native", label: "Native Versions", note: portUpdates ? plural(portUpdates, "update", "updates") : "" },
              { key: "computer", label: "This Computer…" },
            ]}
            onPick={(key) => {
              if (key === "filters") {
                onView({ place: "library" });
                onMenu("filters");
              } else if (COVER_ROWS[Number(key)]) onView({ coverSize: Number(key) });
              else props.onPage(key as Parameters<typeof props.onPage>[0]);
            }}
          />
        )}
      </div>
    </header>
  );
}

function Tabs({ place, updates, onPick }: { place: Place; updates: number; onPick: (place: Place) => void }) {
  const row = useRef<HTMLDivElement>(null);
  const [line, setLine] = useState({ left: 0, width: 0 });
  useLayoutEffect(() => {
    const measure = () => {
      const label = row.current?.querySelector<HTMLElement>("[aria-current=page] span");
      if (label) setLine({ left: label.offsetLeft + label.parentElement!.offsetLeft, width: label.offsetWidth });
    };
    measure();
    document.fonts.ready.then(measure);
    addEventListener("resize", measure);
    return () => removeEventListener("resize", measure);
  }, [place]);
  return (
    <nav ref={row} className="relative flex h-full gap-6">
      {PLACES.map((tab) => (
        <button
          key={tab}
          aria-current={tab === place ? "page" : undefined}
          onClick={() => onPick(tab)}
          className={`relative px-12 font-display text-tab font-bold tracking-[0.02em] transition-colors hover:text-text ${tab === place ? "text-text" : "text-dim"}`}
        >
          <span>{tab.toUpperCase()}</span>
          {tab === "discover" && updates > 0 && (
            <i title={plural(updates, "update", "updates")} className="absolute top-18 right-4 size-7 rounded-full bg-gold" />
          )}
        </button>
      ))}
      <div className="absolute bottom-0 h-3 rounded-full bg-accent transition-[left,width] duration-200 ease-out" style={line} />
    </nav>
  );
}
