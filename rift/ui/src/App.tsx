import { useCallback, useMemo, useRef, useState } from "react";
import { CollectionsPage, MissingPage, SeriesPage } from "./Collections";
import type { FoundGames, GameQuery, ProjectRow } from "./bindings";
import { type Browse, Catalogue, CATALOGUE, CATALOGUE_MENUS, PROJECT_SORTS } from "./Catalogue";
import type { Hint } from "./buttons";
import { PillButton } from "./controls";
import { ProjectPage } from "./Discover";
import { SignInSheet } from "./Account";
import { AddNative } from "./AddNative";
import { ConsolesPage } from "./Consoles";
import { EmulatorsPage } from "./Emulators";
import { COVER_ROWS, longDate, plural, SORTS } from "./format";
import { FilterPanel } from "./Filters";
import { GameDetail } from "./GameDetail";
import { GameProjectsPage } from "./GameProjects";
import { Grid } from "./Grid";
import { FileChooser } from "./Files";
import { HintBar, useHints } from "./Hints";
import { Home, NativeGames } from "./Home";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { isCancel, useKeys } from "./keys";
import { Keyboard } from "./Keyboard";
import { ConsoleMark } from "./marks";
import { NativePage } from "./Native";
import { PortraitChip, PortraitPrompt } from "./Portraits";
import { LostPage } from "./Lost";
import type { Order } from "./Signals";
import { LaunchProblem, StopPrompt, Toast } from "./prompts";
import { type Category, SettingsPage } from "./Settings";
import { SetupPage, Welcome } from "./Setup";
import { dismissAsked, toast, useGame, useNoGames, useQuery, useRift } from "./store";
import { useSelected } from "./Tiles";
import { TopBar, type MenuName } from "./TopBar";
import { NO_FILTERS, PLACES, toQuery, useView, type View } from "./view";

/** What covers the library. A game's page goes over all of them. */
type Page =
  | { name: "settings"; category: Category }
  /** Below these are the settings, when they led here. */
  | { name: "setup"; found: FoundGames | null; under: Page | null }
  | { name: "collections" | "missing" | "lost" | "consoles"; under: Page | null }
  | { name: "series"; series: string; under: Page | null }
  /** From a game's page, this and the next three lead back to it and to what was below. */
  | { name: "emulators"; id: string; game: string; under: Page | null }
  | { name: "native"; port: string; game: string; under: Page | null }
  | { name: "projects"; game: string; order: Order; under: Page | null }
  | { name: "project"; project: ProjectRow; game: string; under: Page | null };

/** All of a shelf of Home, in the library. It leaves the order you chose alone. */
interface ShelfView {
  title: string;
  query: Partial<GameQuery>;
}
const PLAYED: ShelfView = { title: "Continue playing", query: { played: true, sort: "lastPlayed", descending: true } };
const ADDED: ShelfView = { title: "Recently added", query: { sort: "added", descending: true } };

const MENUS: MenuName[] = ["show", "consoles"];
/** The settings, when they are open. */
const settingsOf = (page: Page | null) => (page?.name === "settings" ? page : null);

export function App() {
  const ready = useRift((s) => s.ready);
  const asked = useRift((s) => s.asked);
  const [view, setView] = useView();
  return (
    <>
      <div className="flex h-full flex-col">
        <div className="relative min-h-0 flex-1">{ready && view && <Shell view={view} onView={setView} />}</div>
        {ready && <HintBar />}
      </div>
      {asked && <FileChooser start={asked} onClose={dismissAsked} />}
      <Keyboard />
      <Toast />
    </>
  );
}

function Shell({ view, onView: change }: { view: View; onView: (change: Partial<View>) => void }) {
  const [search, setSearchText] = useState("");
  const [menu, setMenu] = useState<MenuName>("");
  const [open, setOpen] = useState<string | null>(null);
  const [page, setPage] = useState<Page | null>(null);
  /** Which series the collections are on, to come back to. */
  const [series, setSeries] = useState<string | null>(null);
  const [portraits, setPortraits] = useState(false);
  const [signing, setSigning] = useState(false);
  const stage = useRift((s) => s.account.stage);
  const [stopping, setStopping] = useState(false);
  /** A PC game is being added. */
  const [adding, setAdding] = useState(false);
  const [projects, setProjects] = useState(CATALOGUE);
  const [whole, setWhole] = useState<ShelfView | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const ids = useQuery(useMemo(() => ({ ...toQuery(view, search), ...whole?.query }), [view, search, whole]));
  const [selected, setSelected] = useSelected(ids);
  const game = useGame(open);
  // Other games than before start at the top.
  const onView = (next: Partial<View>) => {
    if (next.filters) setSelected(null);
    // Choosing anything but the size of covers leads back to the library itself.
    if (!("coverSize" in next)) setWhole(null);
    change(next);
  };
  const setSearch = (text: string) => {
    setSelected(null);
    setSearchText(text);
  };
  const showAll = (shelf: ShelfView) => {
    setSearch("");
    onView({ place: "library", filters: NO_FILTERS });
    setWhole(shelf);
  };
  // Other projects than before start at the top.
  const onProjects = useCallback(
    (next: Partial<Browse>) => setProjects((old) => ({ ...old, limit: CATALOGUE.limit, ...next })),
    [],
  );
  const discovering = view.place === "discover";
  const menus: readonly MenuName[] = discovering ? CATALOGUE_MENUS : MENUS;
  const covered = !!game || page !== null;
  const empty = useRift((s) => s.games.size === 0 && s.library !== "export" && !s.away.length);
  const shelf = !covered && menu === "";

  const openGame = useCallback((id: string) => {
    setSelected(id);
    setOpen(id);
  }, [setSelected]);
  const openEmulators = useCallback((id = "", game = "") => {
    setMenu("");
    setOpen(null);
    setPage((page) => ({ name: "emulators", id, game, under: game || page?.name === "consoles" ? page : settingsOf(page) }));
  }, []);
  const openSettings = useCallback((category: Category = "general") => {
    setMenu("");
    setPage({ name: "settings", category });
  }, []);
  const closeSigning = useCallback(() => setSigning(false), []);
  const openNative = useCallback((port = "", game = "") => {
    setMenu("");
    setOpen(null);
    setPage((under) => ({ name: "native", port, game, under }));
  }, []);
  const openProjects = useCallback((game: string, order: Order = "") => {
    setOpen(null);
    setPage((under) => ({ name: "projects", game, order, under }));
  }, []);
  /** From the catalogue, or for a game from its own page. */
  const openProject = useCallback((project: ProjectRow, game = "") => {
    setMenu("");
    setOpen(null);
    setPage((under) => ({ name: "project", project, game, under }));
  }, []);
  const openSetup = useCallback((found: FoundGames | null = null) => {
    setMenu("");
    setPage((under) => ({ name: "setup", found, under }));
  }, []);
  const closePage = useCallback(() => setPage((page) => (page && "under" in page ? page.under : null)), []);
  const closePortraits = useCallback(() => setPortraits(false), []);
  // Not selected in the library: coming back leads to the page it was on.
  const openOwned = useCallback((id: string) => setOpen(id), []);
  const closeStop = useCallback(() => setStopping(false), []);

  useKeys(({ key, repeat }) => {
    if (covered) return true;
    if (key === "q" || key === "e") {
      const step = key === "e" ? 1 : menus.length - 1;
      // In a menu these walk the menus, else the tabs. The settings are last.
      const at = Math.max(0, menus.indexOf(menu)) + (key === "e" ? 1 : -1);
      if (menu && !discovering && !menus[at]) repeat || openSettings();
      else if (menu) setMenu(menus[(Math.max(0, menus.indexOf(menu)) + step) % menus.length]!);
      else onView({ place: PLACES[PLACES.indexOf(view.place) + (key === "e" ? 1 : -1)] ?? view.place });
      return true;
    }
    if (key === "+" || key === "=" || key === "-") {
      const size = view.coverSize + (key === "-" ? -1 : 1);
      if (COVER_ROWS[size]) onView({ coverSize: size });
      return true;
    }
    if (repeat) return false;
    if (key === ",") openSettings();
    // Without games there is nothing to filter.
    else if (key === "t" && empty && view.place === "home") openSettings();
    else if (key === "t") setMenu(menu ? "" : menus[0]!);
    else if (key === "F5") ipc.refresh();
    else if (key === "/") {
      setMenu("");
      field.current?.focus();
    } else if (key === "s" && discovering) {
      const next = PROJECT_SORTS[(PROJECT_SORTS.findIndex((s) => s.key === projects.sort) + 1) % PROJECT_SORTS.length]!;
      onProjects({ sort: next.key, order: "" });
    } else if (key === "s") {
      const sort = (view.sort + 1) % SORTS.length;
      onView({ sort, descending: !SORTS[sort]!.ascending });
      // Nothing else on the page says what the order is.
      toast(`Sorted by ${SORTS[sort]!.label}`);
    } else if (isCancel(key)) discovering ? onProjects({ text: "" }) : setSearch("");
    else return false;
    return true;
  });

  const searching: Hint[] = [["t", "Filters"], [["h", "/"], "Search"], [["q", "e"], "Change tab"]];
  const sorting: Hint = ["s", "Sort"];
  useHints(
    covered
      ? [["Enter", "Select"], ["Escape", "Back"]]
      : view.place === "home"
        ? empty
          ? [["Enter", "Select"], ["t", "Settings"]]
          : [["Enter", "Open"], ...searching]
        : discovering
          ? [["Enter", "Open"], sorting, ...searching]
          : [["Enter", "Open"], ["f", "Favourite"], sorting, ...searching],
  );

  return (
    <div className="relative flex h-full flex-col">
      <TopBar view={view} onView={onView} search={discovering ? projects.text : search} onSearch={discovering ? (text) => onProjects({ text }) : setSearch} field={field} menu={menu} onMenu={setMenu} onSettings={() => openSettings()} onAccount={() => (["out", "waiting", "new"].includes(stage) ? setSigning(true) : openSettings("account"))} active={!covered} />
      {/* Kept while a game's page is over it, so that going back is instant. */}
      <main className={`flex min-h-0 flex-1 flex-col ${covered ? "invisible" : ""}`}>
        {view.place === "home" && empty ? (
          <Welcome onFound={openSetup} onPc={() => setAdding(true)}>
            <NativeGames onOpen={openProject} onAll={() => onView({ place: "discover" })} />
          </Welcome>
        ) : view.place === "home" ? (
          <Home
            active={shelf}
            coverSize={view.coverSize}
            onOpen={openGame}
            onProject={openProject}
            onPlayed={() => showAll(PLAYED)}
            onAdded={() => showAll(ADDED)}
            onDiscover={() => onView({ place: "discover" })}
          />
        ) : discovering ? (
          <Catalogue
            query={projects}
            onQuery={onProjects}
            menu={menu}
            onMenu={setMenu}
            rows={COVER_ROWS[view.coverSize]!}
            active={shelf}
            onOpen={openProject}
          />
        ) : (
          <>
            <Masthead title={whole?.title} console={view.filters.console} count={ids?.length ?? 0} />
            {ids && ids.length > 0 && (
              <Grid
                key={JSON.stringify([view.filters, search, view.sort, view.descending, whole?.title])}
                ids={ids}
                rows={COVER_ROWS[view.coverSize]!}
                selected={selected}
                onSelect={setSelected}
                onOpen={openGame}
                active={shelf}
              />
            )}
            {ids?.length === 0 && <Nothing onAdd={empty ? openSetup : undefined} />}
          </>
        )}
      </main>
      {menu === "filters" && <FilterPanel filters={view.filters} onChange={(filters) => onView({ filters })} onClose={() => setMenu("")} />}
      {page?.name === "settings" && (
        <SettingsPage
          category={page.category}
          onCategory={(category) => setPage({ name: "settings", category })}
          view={view}
          onView={onView}
          onOpen={(place) => {
            if (place === "portraits") setPortraits(true);
            else if (place === "pc") setAdding(true);
            else if (place === "emulators") openEmulators();
            else if (place === "setup") openSetup();
            else if (place === "native") openNative();
            else if (place === "collections" || place === "missing" || place === "lost" || place === "consoles") setPage({ name: place, under: page });
            else {
              setPage(null);
              onView({ place: place === "discover" ? "discover" : "library" });
              if (place === "filters") setMenu("filters");
            }
          }}
          onClose={closePage}
        />
      )}
      {page?.name === "setup" && (
        <SetupPage
          start={page.found}
          onClose={closePage}
          onDone={() => {
            setPage(null);
            onView({ place: "library" });
          }}
        />
      )}
      {page?.name === "collections" && (
        <CollectionsPage
          active={!game}
          selected={series}
          onSelect={setSeries}
          onOpen={(name) => {
            setSeries(name);
            setPage({ name: "series", series: name, under: page });
          }}
          onClose={closePage}
        />
      )}
      {page?.name === "series" && (
        <SeriesPage name={page.series} active={!game} rows={COVER_ROWS[view.coverSize]!} onOpen={openOwned} onClose={closePage} />
      )}
      {page?.name === "missing" && <MissingPage active={!game} rows={COVER_ROWS[view.coverSize]!} onOpen={openOwned} onClose={closePage} />}
      {page?.name === "lost" && <LostPage onClose={closePage} />}
      {page?.name === "consoles" && <ConsolesPage onAdd={() => openSetup()} onEmulators={() => openEmulators()} onClose={closePage} />}
      {page?.name === "emulators" && (
        <EmulatorsPage
          startAt={page.id}
          onClose={() => {
            setPage(page.under);
            setOpen(page.game || null);
          }}
        />
      )}
      {page?.name === "native" && (
        <NativePage
          port={page.port}
          game={page.game}
          onClose={() => {
            setPage(page.under);
            setOpen(page.game || null);
          }}
        />
      )}
      {page?.name === "project" && (
        <ProjectPage
          key={page.project.id}
          project={page.project}
          game={page.game}
          onPort={openNative}
          onGame={openOwned}
          onClose={() => {
            setPage(page.under);
            setOpen(page.game || null);
          }}
          onStop={() => setStopping(true)}
        />
      )}
      {page?.name === "projects" && (
        <GameProjectsPage
          game={page.game}
          order={page.order}
          onPort={openNative}
          onClose={() => {
            setPage(page.under);
            setOpen(page.game || null);
          }}
          onStop={() => setStopping(true)}
        />
      )}
      {game && <GameDetail game={game} active onNative={openNative} onProject={openProject} onDiscover={openProjects} onEmulator={openEmulators} onClose={() => setOpen(null)} onStop={() => setStopping(true)} />}
      {!covered && <PortraitChip onOpen={() => setPortraits(true)} />}
      {adding && (
        <AddNative
          onClose={() => setAdding(false)}
          onAdded={(id) => {
            setAdding(false);
            setPage(null);
            openGame(id);
          }}
        />
      )}
      {signing && <SignInSheet onClose={closeSigning} />}
      {portraits && <PortraitPrompt onClose={closePortraits} />}
      <LaunchProblem onEmulators={openEmulators} />
      {stopping && <StopPrompt onClose={closeStop} />}
    </div>
  );
}

function Masthead({ title, console: id, count }: { title?: string; console: string; count: number }) {
  const console = useRift((s) => s.consoles.find((c) => c.shortName === id));
  return (
    <div className="mt-4 flex h-58 shrink-0 items-center gap-14 px-18">
      {console ? (
        <ConsoleMark console={console} className="size-46" />
      ) : (
        <span className="grid size-46 place-items-center rounded-[30%] border border-text bg-linear-to-b from-[#262b33] to-[#1a1e25]">
          <Icon name="games" className="size-30" />
        </span>
      )}
      <div>
        <h1 className="font-display text-title leading-tight font-bold tracking-[-0.017em]">{title ?? console?.name ?? "Library"}</h1>
        <div className="tabular mt-2 flex gap-10 text-micro text-dim">
          {console?.date && <span>{longDate(console.date)}</span>}
          {console?.note && <span className="opacity-80">{console.note}</span>}
          <span className="font-medium text-accent">{plural(count, "game", "games")}</span>
        </div>
      </div>
    </div>
  );
}

function Nothing({ onAdd }: { onAdd?: () => void }) {
  const total = useRift((s) => s.games.size);
  const none = useNoGames();
  return (
    <div className="m-auto max-w-420 pb-60 text-center">
      <div className="text-large font-semibold">Nothing here</div>
      <p className="mt-8 leading-[1.35] whitespace-pre-line text-mid">
        {total > 0
          ? "No game matches the current search or filters. Clear them to see the whole collection."
          : none}
      </p>
      {onAdd && (
        <div className="mt-16">
          <PillButton primary onClick={() => onAdd()}>
            Add games
          </PillButton>
        </div>
      )}
    </div>
  );
}
