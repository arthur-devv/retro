import { useEffect, useRef, useState, type ReactNode } from "react";
import type { EmulatorView, FoundGames, GamesPlace, Plan, Unsorted } from "./bindings";
import { Menu, PageHeader, Picker, PillButton } from "./controls";
import { plural } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { moveFocus, useFocusKeys } from "./keys";
import { EmulatorIcon, EmulatorState, ProgressLine } from "./marks";
import { useGlide } from "./scroll";
import { toast, useRift } from "./store";

const complain = (why: unknown) => toast(String(why));

/** Where to look for games: places that have some, or a folder of your own. */
function Places({ onFound }: { onFound: (found: FoundGames) => void }) {
  const [places, setPlaces] = useState<GamesPlace[] | null>(null);
  const [looking, setLooking] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let current = true;
    ipc.gamesPlaces().then(
      (found) => current && setPlaces(found),
      () => current && setPlaces([]),
    );
    return () => {
      current = false;
    };
  }, []);
  useEffect(() => {
    if (places && !looking && document.activeElement === document.body) moveFocus(list.current, 1);
  }, [places, looking]);

  const look = async (place: number | null) => {
    setLooking(true);
    try {
      const found = await ipc.findGames(place);
      if (found) return onFound(found);
    } catch (why) {
      complain(why);
    }
    setLooking(false);
  };

  if (!places || looking) {
    return <p className="motion-safe:animate-pulse text-mid">Looking for games…</p>;
  }
  return (
    <div ref={list} className="flex flex-col gap-10">
      {places.map((place, row) => (
        <button
          key={place.folder}
          data-nav
          onClick={() => look(row)}
          className="flex items-center gap-16 rounded-panel border border-stroke bg-surface px-18 py-14 text-left transition-colors hover:border-accent hover:bg-surface-up focus:border-accent focus:bg-surface-up"
        >
          <Icon name="folder" className="size-26 text-accent" />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-medium font-semibold">
              {plural(place.games, "game", "games")} in {place.folder}
            </span>
            <span className="mt-3 block truncate text-small text-dim">{place.consoles.join(", ")}</span>
          </span>
          <Icon name="next" className="size-17 text-dim" />
        </button>
      ))}
      <div className={places.length ? "mt-4" : ""}>
        <PillButton primary={!places.length} onClick={() => look(null)}>
          {places.length ? "Choose another folder…" : "Choose your games folder…"}
        </PillButton>
      </div>
    </div>
  );
}

/** What Home shows before there are any games. */
export function Welcome({ onFound, onPc, children }: { onFound: (found: FoundGames) => void; onPc: () => void; children?: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const error = useRift((s) => s.error);
  const fresh = useRift((s) => s.library === "new");
  useFocusKeys(ref, () => {});
  return (
    <div ref={ref} data-ring className="scroll-hidden flex min-h-0 flex-1 flex-col overflow-x-hidden overflow-y-auto">
      <div className="mx-auto flex w-620 max-w-full flex-1 shrink-0 flex-col justify-center gap-22 px-20 py-30">
        <header>
          <img src="/logo.svg" alt="" className="size-64" />
          <h1 className="mt-16 font-display text-title leading-tight font-bold tracking-[-0.017em]">
            {fresh ? "Welcome to Rift" : "No games yet"}
          </h1>
          <p className="mt-8 text-medium leading-[1.5] text-mid">
            Show Rift where your games are. It recognises their consoles and installs the emulators they need.
          </p>
          {!fresh && error && <p className="mt-8 text-bad">{error}</p>}
        </header>
        <Places onFound={onFound} />
        <div>
          <p className="mb-10 text-mid">Or start with a game that runs on this computer without an emulator.</p>
          <PillButton onClick={onPc}>Add a PC game…</PillButton>
        </div>
        <p className="text-small text-dim">Your files stay where they are. Rift does not include games.</p>
      </div>
      {children}
    </div>
  );
}

/** From a folder to games that can be played. */
export function SetupPage(props: { start: FoundGames | null; onClose: () => void; onDone: () => void }) {
  const [found, setFound] = useState(props.start);
  /** The emulators of what was added. */
  const [added, setAdded] = useState<string[] | null>(null);
  const page = useRef<HTMLDivElement>(null);
  const body = useRef<HTMLDivElement>(null);
  useGlide(body, () => 100);
  useFocusKeys(page, props.onClose, true);
  // What had the focus goes away with each step.
  useEffect(() => {
    if (!page.current?.contains(document.activeElement)) moveFocus(body.current, 1);
  });
  return (
    <div ref={page} className="absolute inset-0 z-20 flex flex-col bg-ground px-20">
      <PageHeader title="Add games" facts={[!!found && found.folder]} onClose={props.onClose} />
      <div ref={body} className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex w-720 max-w-full flex-col gap-20 pt-26 pb-40">
          {added ? (
            <Ready emulators={added} onDone={props.onDone} />
          ) : found ? (
            <Review found={found} onFound={setFound} onAdded={setAdded} onBack={() => setFound(null)} />
          ) : (
            <>
              <Heading title="Where are your games?" note="Choose the folder that holds them all. Your files stay where they are." />
              <Places onFound={setFound} />
            </>
          )}
        </div>
      </div>
    </div>
  );
}

function Heading({ title, note }: { title: string; note?: ReactNode }) {
  return (
    <header>
      <h2 className="font-display text-title leading-tight font-bold tracking-[-0.017em]">{title}</h2>
      {note && <p className="mt-6 leading-[1.5] text-mid">{note}</p>}
    </header>
  );
}

const GROUP = "rounded-panel border border-stroke-soft bg-surface *:border-stroke-soft *:not-first:border-t";

function Review(props: {
  found: FoundGames;
  onFound: (found: FoundGames) => void;
  onAdded: (emulators: string[]) => void;
  onBack: () => void;
}) {
  const { found } = props;
  const emulators = useRift((s) => s.emulators.items);
  const [skip, setSkip] = useState<string[]>([]);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [busy, setBusy] = useState(false);
  const fresh = found.consoles.filter((c) => !c.known);
  const chosen = fresh.filter((c) => !skip.includes(c.id));
  const games = chosen.reduce((sum, c) => sum + c.games, 0);

  useEffect(() => {
    let current = true;
    setPlan(null);
    ipc.planGames(skip).then((next) => current && setPlan(next), complain);
    return () => {
      current = false;
    };
  }, [found, skip]);

  const add = async (install: Plan | null) => {
    setBusy(true);
    try {
      await ipc.addGames(skip);
      if (install) await ipc.changeEmulators(install);
      props.onAdded([...new Set(chosen.map((c) => c.emulator))]);
    } catch (why) {
      complain(why);
      setBusy(false);
    }
  };
  const sort = (row: number, console: string) => ipc.sortGames(row, console).then(props.onFound, complain);

  const installs = plan?.button ? plan.ids.length : 0;
  const count = plural(games, "game", "games");
  return (
    <>
      <Heading
        title={fresh.length ? `Found ${plural(fresh.reduce((sum, c) => sum + c.games, 0), "game", "games")}` : "No new games found"}
        note={
          fresh.length
            ? "Uncheck what you do not want on your shelf."
            : found.consoles.length
              ? "Your library has these consoles already. Refresh it to see games you added to their folders."
              : found.unsorted.length
                ? "Rift needs your help to tell which console these games are for."
                : "Rift knows none of the files here as a game. Choose the folder that holds your games."
        }
      />
      {found.partial && <p className="text-gold">This folder holds too much to read all of it. Choose your games folder itself to find every game.</p>}

      {found.consoles.length > 0 && (
        <div className={GROUP}>
          {found.consoles.map((c) => {
            const on = !c.known && !skip.includes(c.id);
            const emulator = emulators.find((e) => e.id === c.emulator);
            return (
              <button
                key={c.id}
                data-nav
                role="checkbox"
                aria-checked={on}
                disabled={!!c.known || busy}
                onClick={() => setSkip(on ? [...skip, c.id] : skip.filter((id) => id !== c.id))}
                className="flex min-h-62 w-full items-center gap-14 px-18 py-10 text-left transition-colors first:rounded-t-panel last:rounded-b-panel focus:bg-surface-up/50 focus:shadow-[inset_0_0_0_1px_var(--color-accent)] enabled:hover:bg-surface-up/50"
              >
                <span className={`grid size-20 shrink-0 place-items-center rounded-[30%] border ${on ? "border-accent bg-accent text-ground-deep" : "border-stroke"}`}>
                  {on && <Icon name="check" className="size-15" />}
                </span>
                {emulator && <EmulatorIcon emulator={emulator} className="size-34" />}
                <span className={`min-w-0 flex-1 ${on ? "" : "opacity-60"}`}>
                  <span className="block truncate text-medium leading-tight font-semibold">{c.name}</span>
                  <span className="mt-3 block truncate text-small text-dim">
                    {c.known ? `Already in your library, from ${c.known}` : `${c.folder}${emulator ? `  ·  Plays in ${emulator.name}` : ""}`}
                  </span>
                </span>
                <span className="tabular shrink-0 text-small text-mid">{plural(c.games, "game", "games")}</span>
              </button>
            );
          })}
        </div>
      )}

      {found.unsorted.length > 0 && (
        <section>
          <h3 className="mb-8 px-4 text-micro font-bold tracking-[0.1em] text-dim uppercase">Not added yet</h3>
          <div className={GROUP}>
            {found.unsorted.map((u, row) => (
              <UnsortedRow key={u.folder + u.note} unsorted={u} onPick={(console) => sort(row, console)} />
            ))}
          </div>
        </section>
      )}

      {chosen.length > 0 && plan?.body && (
        <section>
          <h3 className="mb-8 px-4 text-micro font-bold tracking-[0.1em] text-dim uppercase">Emulators</h3>
          <p className="px-4 leading-[1.5] whitespace-pre-line text-mid">{plan.body}</p>
        </section>
      )}

      <div className="flex flex-wrap gap-9">
        {chosen.length > 0 && (
          <PillButton primary disabled={busy || !plan} onClick={() => add(installs ? plan : null)}>
            {busy ? "Adding…" : installs ? `Add ${count} and install ${plural(installs, "emulator", "emulators")}` : `Add ${count}`}
          </PillButton>
        )}
        {chosen.length > 0 && installs > 0 && (
          <PillButton disabled={busy} onClick={() => add(null)}>
            Only add the games
          </PillButton>
        )}
        <PillButton disabled={busy} onClick={props.onBack}>
          Choose another folder
        </PillButton>
      </div>
    </>
  );
}

function UnsortedRow({ unsorted: u, onPick }: { unsorted: Unsorted; onPick: (console: string) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="flex min-h-62 flex-wrap items-center gap-x-18 gap-y-10 px-18 py-12">
      <span className="min-w-200 flex-1">
        <span className="block text-medium leading-tight font-medium wrap-anywhere">
          {plural(u.games, "file", "files")} in {u.folder}
        </span>
        <span className="mt-4 block text-small leading-[1.4] text-dim">
          {u.note || `${u.extensions.map((e) => e.toUpperCase()).join(", ")} files are used by several consoles.`}
        </span>
      </span>
      {u.choices.length > 0 && (
        <Picker name="Console" label="Choose the console" highlighted={false} open={open} onToggle={() => setOpen(!open)}>
          <Menu
            title="Console"
            value=""
            choices={u.choices.map((c) => ({ key: c.id, label: c.name }))}
            onClose={() => setOpen(false)}
            onPick={(console) => {
              setOpen(false);
              onPick(console);
            }}
          />
        </Picker>
      )}
    </div>
  );
}

/** The emulators as they are installed, and what only the user can add. */
function Ready({ emulators, onDone }: { emulators: string[]; onDone: () => void }) {
  const all = useRift((s) => s.emulators.items);
  const items = all.filter((e) => emulators.includes(e.id));
  const busy = items.filter((e) => e.busy).length;
  const open = items.filter((e) => !e.busy && (!e.installed || lacking(e).length > 0)).length;
  return (
    <>
      <Heading
        title={busy ? "Installing emulators" : open ? "Almost ready" : "Ready to play"}
        note={
          busy
            ? "Your games are on the shelf. You can look around while this goes on."
            : open
              ? "Your games are on the shelf. Some need one more thing before they start."
              : "Your games are on the shelf. Pick one and play."
        }
      />
      <div className={GROUP}>
        {items.map((e) => (
          <EmulatorRow key={e.id} emulator={e} />
        ))}
      </div>
      <div>
        <PillButton primary onClick={onDone}>
          Go to my games
        </PillButton>
      </div>
    </>
  );
}

const lacking = (e: EmulatorView) => e.firmware.filter((f) => f.required && !f.present);

function EmulatorRow({ emulator: e }: { emulator: EmulatorView }) {
  const missing = e.busy ? [] : lacking(e);
  const install = () => ipc.planEmulators("install", e.id).then((plan) => ipc.changeEmulators(plan), complain);
  return (
    <div className="px-18 py-12">
      <div className="flex items-center gap-14">
        <EmulatorIcon emulator={e} className="size-34" />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-medium leading-tight font-semibold">{e.name}</span>
          <span className="mt-3 block truncate text-small text-dim">{e.consoles}</span>
        </span>
        <EmulatorState emulator={e} />
        {e.status === "failed" && <PillButton onClick={() => ipc.retryEmulator(e.id)}>Retry</PillButton>}
        {/* One that asks for more than a download has its own page for that. */}
        {e.status === "missing" && e.sources[0]?.source !== "aur" && <PillButton onClick={install}>Install</PillButton>}
      </div>
      {e.busy && <ProgressLine value={e.progress} className="mt-10" />}
      {e.detail && <p className={`tabular mt-8 text-small whitespace-pre-line ${e.status === "failed" ? "text-bad" : "text-dim"}`}>{e.detail}</p>}
      {missing.map((f) => (
        <div key={f.name} className="mt-10 flex items-center gap-14">
          <span className="min-w-0 flex-1 text-small leading-[1.4]">
            <span className="block text-gold">Needs {f.name}</span>
            <span className="block text-dim">{f.help}</span>
          </span>
          {f.canImport && <PillButton onClick={() => ipc.importFirmware(e.id, e.firmware.indexOf(f))}>Import…</PillButton>}
        </div>
      ))}
    </div>
  );
}
