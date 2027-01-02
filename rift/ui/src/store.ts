// What Rust last said about the library, for every component to read.
import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import type {
  Collections,
  CommunityRating,
  Console,
  Emulators,
  Event,
  Facets,
  Game,
  GameDetails,
  GameQuery,
  Iidb,
  LibraryKind,
  NewRelease,
  Performance,
  Portraits,
  Ports,
  Problem,
  Projects,
  ProjectList,
  ProjectQuery,
  ReleaseQuery,
  Releases,
  Report,
  Running,
  RiftAccount,
} from "./bindings";
import * as ipc from "./ipc";
import type { ControllerFamily, FileList } from "./bindings";
import { setMeanings } from "./keys";

export interface State {
  ready: boolean;
  version: string;
  beta: boolean;
  /** The name of the connected one, or empty. */
  controller: string;
  controllerFamily: ControllerFamily;
  /** A file is asked for, to choose with the controller. */
  asked: FileList | null;
  /** Where the games come from. Nothing can be added to an export. */
  library: LibraryKind;
  games: Map<string, Game>;
  /** Changes when any game does, so that views ask Rust for their order again. */
  revision: number;
  consoles: Console[];
  /** Those whose folder cannot be opened, with the reason. */
  away: Console[];
  facets: Facets;
  running: Running | null;
  refreshing: boolean;
  error: string;
  /** How many games you played are no longer where they were. */
  lost: number;
  release: NewRelease;
  toast: { text: string; id: number } | null;
  problem: { game: string; option: string; emulator: string; problem: Problem; report: Report | null } | null;
  emulators: Emulators;
  ports: Ports;
  /** Ways to play natively that were found on GitHub. */
  projects: Projects;
  /** Of the running game, once it has been measured. */
  performance: Performance | null;
  portraits: Portraits;
  account: RiftAccount;
  /** What others think, by the repository of a project. Empty until a page asks. */
  ratings: Record<string, CommunityRating | undefined>;
  iidb: Iidb;
  /** Null until a page asks for them. */
  collections: Collections | null;
  /** Changes when you decide something about them. */
  decisions: number;
}

let state: State = {
  ready: false,
  version: "",
  beta: false,
  controller: "",
  controllerFamily: "xbox",
  asked: null,
  library: "folders",
  games: new Map(),
  revision: 0,
  consoles: [],
  away: [],
  facets: { genres: [], decades: [], franchises: [] },
  running: null,
  refreshing: false,
  error: "",
  lost: 0,
  release: { newer: "", checking: false, automatic: false, supported: false, downloading: false, ready: false, problem: "" },
  toast: null,
  problem: null,
  emulators: {
    items: [],
    installed: 0,
    updates: 0,
    requiredMissing: 0,
    checking: false,
    autoCheck: true,
    fullscreen: true,
    backUpSaves: false,
  },
  ports: { items: [], updates: 0, checking: false },
  projects: {
    total: 0,
    games: 0,
    installed: 0,
    updates: 0,
    searching: false,
    searchText: "",
    searchProgress: 0,
    error: "",
    searched: 0,
    account: "none",
    tool: false,
    jobs: [],
    revision: 0,
  },
  performance: null,
  portraits: { hasKey: false, busy: false, progress: 0, status: "" },
  account: { stage: "off", page: "", profile: null, email: "", provider: "", keeping: "memory", problem: "" },
  ratings: {},
  iidb: { hasKey: false, busy: false, status: "", art: "iisu", choosingTitle: false, results: [] },
  collections: null,
  decisions: 0,
};
const listeners = new Set<() => void>();

function set(change: Partial<State>) {
  state = { ...state, ...change };
  listeners.forEach((listener) => listener());
}

export function useRift<T>(select: (state: State) => T): T {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => select(state),
  );
}

export const useGame = (id: string | null) => useRift((s) => (id === null ? undefined : s.games.get(id)));

export function toast(text: string) {
  set({ toast: { text, id: (state.toast?.id ?? 0) + 1 } });
}
export const dismissToast = () => set({ toast: null });
export const dismissAsked = () => set({ asked: null });
export const dismissProblem = () => set({ problem: null });

async function load() {
  const { games, ...rest } = await ipc.snapshot();
  set({
    ...rest,
    away: rest.consoles.filter((c) => c.problem),
    consoles: rest.consoles
      .filter((c) => c.count > 0)
      .sort((a, b) => (a.year || Infinity) - (b.year || Infinity) || a.order - b.order || a.name.localeCompare(b.name)),
    games: new Map(games.map((g) => [g.id, g])),
    revision: state.revision + 1,
    ready: true,
  });
}

export function receive(event: Exclude<Event, { type: "key" }>) {
  switch (event.type) {
    case "libraryChanged":
      return void load();
    case "gamesChanged": {
      const games = new Map(state.games);
      event.games.forEach((g) => games.has(g.id) && games.set(g.id, g));
      return set({ games, revision: state.revision + 1 });
    }
    case "runningChanged":
      return set({ running: event.running, performance: event.running && state.performance });
    case "refreshingChanged":
      return set({ refreshing: event.refreshing });
    case "emulatorsChanged":
      return set({ emulators: event.emulators });
    case "releaseChanged":
      return set({ release: event.release });
    case "portsChanged":
      return set({ ports: event.ports });
    case "projectsChanged":
      return set({ projects: event.projects });
    case "accountChanged":
      return set({ account: event.account });
    case "performanceChanged":
      return set({ performance: event.performance });
    case "portraitsChanged":
      return set({ portraits: event.portraits });
    case "iidbChanged":
      return set({ iidb: event.iidb });
    case "controllerChanged":
      return set({ controller: event.name, controllerFamily: event.family });
    case "fileAsked":
      return set({ asked: event.list });
    case "collectionsChanged":
      return set({ decisions: state.decisions + 1 });
    case "notice":
      return toast(event.text);
    case "launchProblem":
      // Only some have something to decide or to read.
      if (event.problem.kind === "failed" && !event.report) toast(event.problem.message);
      else set({ problem: event });
  }
}

/** Why there are no games, when that is known. */
export const useNoGames = () =>
  useRift((s) => s.error || s.away.map((c) => `${c.name}: ${c.problem}`).join("\n")) ||
  "No games found. Add files to a configured folder and refresh the library.";

/** Listen first, so that nothing said while loading is missed. */
export async function connect(onKey: (key: string) => void) {
  await ipc.onEvent((event) => (event.type === "key" ? onKey(event.key) : receive(event)));
  setMeanings(await ipc.keyMap());
  await load();
}

export const everything: GameQuery = {
  console: "",
  search: "",
  favourites: null,
  played: false,
  status: null,
  genres: [],
  decades: [],
  franchises: [],
  sort: "status",
  descending: false,
};

/** The IDs of matching games in order, or null until Rust has answered. */
export function useQuery(query: GameQuery): string[] | null {
  const revision = useRift((s) => s.revision);
  const [ids, setIds] = useState<string[] | null>(null);
  const key = JSON.stringify(query);
  useEffect(() => {
    if (revision === 0) return;
    let current = true;
    ipc.query(JSON.parse(key)).then((next) => {
      // Keep the array while the order stands: the grid need not redraw.
      if (current) setIds((old) => (old && old.join("\0") === next.join("\0") ? old : next));
    });
    return () => {
      current = false;
    };
  }, [key, revision]);
  return ids;
}

/** Everything in the catalogue, kept up to date while a page shows it. */
export function useCollections(): Collections | null {
  const revision = useRift((s) => `${s.revision} ${s.decisions}`);
  useEffect(() => {
    let current = true;
    ipc.collections().then((collections) => current && set({ collections }));
    return () => {
      current = false;
    };
  }, [revision]);
  return useRift((s) => s.collections);
}

export function useReleases(query: ReleaseQuery): Releases | null {
  const revision = useRift((s) => `${s.revision} ${s.decisions}`);
  const [found, setFound] = useState<Releases | null>(null);
  const key = JSON.stringify(query);
  useEffect(() => {
    let current = true;
    ipc.releases(JSON.parse(key)).then((next) => {
      if (current) setFound((old) => (old && old.ids.join("\0") === next.ids.join("\0") ? { ...next, ids: old.ids } : next));
    });
    return () => {
      current = false;
    };
  }, [key, revision]);
  return found;
}

export const ALL_PROJECTS: ProjectQuery = {
  scope: "all",
  text: "",
  system: null,
  making: null,
  maturity: null,
  offer: null,
  console: "",
  game: "",
  sort: "popular",
  limit: 0,
};

/** When to ask for the ratings again. */
let ratingsUntil = 0;
/** Get what others think, unless that is known since a few minutes. Without a connection there is none. */
export function freshenRatings(now = false) {
  if (state.account.stage === "off" || (!now && Date.now() < ratingsUntil)) return;
  ratingsUntil = Date.now() + 60_000;
  ipc.communityRatings().then(
    (ratings) => {
      ratingsUntil = Date.now() + 10 * 60_000;
      set({ ratings });
    },
    () => {},
  );
}

/** Projects from the catalogue on this computer, kept up to date. */
export function useProjects(query: ProjectQuery): ProjectList | null {
  // What Rift's own guides installed counts as well.
  const revision = useRift((s) => `${s.projects.revision} ${s.ports.items.filter((p) => p.installed).map((p) => p.id)}`);
  const [found, setFound] = useState<ProjectList | null>(null);
  const key = JSON.stringify(query);
  useEffect(() => {
    let current = true;
    ipc.queryProjects(JSON.parse(key)).then((list) => current && setFound(list));
    return () => {
      current = false;
    };
  }, [key, revision]);
  return found;
}

/** Ask again whenever the game changes: Rust decides what can be played. */
export function useDetails(id: string): [GameDetails | null, () => void] {
  const revision = useRift((s) => s.revision);
  const [details, setDetails] = useState<GameDetails | null>(null);
  const [asked, setAsked] = useState(0);
  const projects = useRift((s) => s.projects.revision);
  const emulators = useRift((s) => s.emulators.items.filter((e) => e.installed).map((e) => e.id).join());
  useEffect(() => {
    let current = true;
    ipc.details(id).then((next) => current && setDetails(next));
    return () => {
      current = false;
    };
  }, [id, revision, asked, emulators, projects]);
  return [details?.id === id ? details : null, useCallback(() => setAsked((n) => n + 1), [])];
}
