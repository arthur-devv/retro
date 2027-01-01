import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { PadButton, useButtonMap, useHints } from "./Hints";
import { buttonActions } from "./buttons";
import { ComputerFacts, useHardware } from "./Computer";
import { Menu, Picker, PillButton } from "./controls";
import { AccountSheet } from "./Discover";
import { COVER_NAMES, COVER_ROWS, plural, SORTS } from "./format";
import { Icon, type IconName } from "./icons";
import * as ipc from "./ipc";
import { isAccept, isCancel, meaning, moveFocus, useKeys } from "./keys";
import { ProgressLine } from "./marks";
import { windows } from "./platform";
import { useGlide } from "./scroll";
import { toast, useRift } from "./store";
import type { View } from "./view";

const CATEGORIES = [
  { key: "general", label: "General", icon: "sliders", about: "The window, and the computer your games run on" },
  { key: "appearance", label: "Appearance", icon: "palette", about: "Covers, and how large they are" },
  { key: "library", label: "Game Library", icon: "shelf", about: "Which games are shown, and in what order" },
  { key: "emulation", label: "Emulation", icon: "chip", about: "The emulators that play your games" },
  { key: "native", label: "Native Gaming", icon: "monitor", about: "Versions of your games that run without an emulator" },
  { key: "controllers", label: "Controllers", icon: "games", about: "What the buttons do in Rift" },
  { key: "downloads", label: "Downloads", icon: "download", about: "Updates, and what is being installed" },
  { key: "about", label: "About Rift", icon: "info", about: "This release, and where to find help" },
] as const satisfies { key: string; label: string; icon: IconName; about: string }[];
export type Category = (typeof CATEGORIES)[number]["key"];

/** Where a setting leads. */
export type Destination = "setup" | "portraits" | "filters" | "collections" | "missing" | "lost" | "consoles" | "pc" | "emulators" | "native" | "discover";

interface Pane {
  view: View;
  onView: (change: Partial<View>) => void;
  onOpen: (place: Destination) => void;
}

const complain = (why: unknown) => toast(String(why));

export function SettingsPage(
  props: Pane & { category: Category; onCategory: (category: Category) => void; onClose: () => void },
) {
  const { category, onCategory, onClose } = props;
  const side = useRef<HTMLElement>(null);
  const pane = useRef<HTMLDivElement>(null);
  const last = useRef<HTMLElement | null>(null);
  const glide = useGlide(pane, () => 100);
  const missing = useRift((s) => s.emulators.requiredMissing);
  const updates = useRift((s) => s.emulators.updates + s.ports.updates + s.projects.updates);
  const newer = useRift((s) => s.release.newer);
  const notes: Partial<Record<Category, string>> = {
    emulation: missing ? `${missing} needed` : "",
    about: newer ? "New version" : "",
    downloads: updates ? plural(updates, "update", "updates") : "",
  };
  const current = CATEGORIES.find((c) => c.key === category)!;
  useHints([["Enter", "Select"], ["Escape", "Back"], [["q", "e"], "Change section"], [["PageUp", "PageDown"], "Scroll"]]);

  const toSide = useCallback(() => side.current?.querySelector<HTMLElement>("[aria-current=page]")?.focus(), []);
  useEffect(toSide, [toSide]);
  useEffect(() => glide.jump(0), [category, glide]);

  useKeys(({ key, repeat }) => {
    if (key === "q" || key === "e") {
      const at = CATEGORIES.indexOf(current) + (key === "e" ? 1 : -1);
      const next = CATEGORIES[(at + CATEGORIES.length) % CATEGORIES.length]!;
      onCategory(next.key);
      side.current?.querySelector<HTMLElement>(`[data-category=${next.key}]`)?.focus();
      return true;
    }
    if (key === "PageUp" || key === "PageDown") {
      glide.to(glide.target() + (pane.current?.clientHeight ?? 0) * (key === "PageUp" ? -0.85 : 0.85));
      return true;
    }
    if (key === ",") {
      if (!repeat) onClose();
      return true;
    }
    // A click beside a control, or a closed menu, takes the focus away.
    const focused = document.activeElement;
    const lost = !(focused instanceof HTMLElement) || focused === document.body;
    const at = lost ? (last.current?.isConnected ? last.current : null) : focused;
    const inPane = !!at && !!pane.current?.contains(at);
    if (isCancel(key)) {
      if (repeat) return true;
      if (inPane && !lost) toSide();
      else onClose();
    } else if (!at) toSide();
    else if (isAccept(key)) {
      if (repeat) return true;
      if (lost) at.focus();
      else if (at.dataset.category) moveFocus(pane.current, 1);
      else at.click();
    } else if (!inPane) {
      if (key === "ArrowRight") moveFocus(pane.current, 1);
      else if (key === "ArrowUp" || key === "ArrowDown") {
        if (lost) at.focus();
        moveFocus(side.current, key === "ArrowDown" ? 1 : -1);
      }
    } else if (key.startsWith("Arrow")) {
      if (lost) at.focus({ preventScroll: true });
      const row = at.closest<HTMLElement>("[data-row]");
      const beside = [...(row?.querySelectorAll<HTMLElement>("[data-nav]:not(:disabled)") ?? [])];
      if (key === "ArrowLeft" && beside.indexOf(at) <= 0) toSide();
      else if (key === "ArrowLeft" || key === "ArrowRight") row && moveFocus(row, key === "ArrowRight" ? 1 : -1);
      else {
        // Up and down go past what is beside this one.
        const all = [...pane.current!.querySelectorAll<HTMLElement>("[data-nav]:not(:disabled)")];
        const others = all.filter((c) => c === at || !row?.contains(c));
        const next = others[others.indexOf(at) + (key === "ArrowDown" ? 1 : -1)];
        const into = next?.closest<HTMLElement>("[data-row]");
        const first = into?.querySelector<HTMLElement>("[aria-checked=true]") ?? into?.querySelector<HTMLElement>("[data-nav]:not(:disabled)");
        (first ?? next)?.focus({ preventScroll: true });
        if (next) next.scrollIntoView({ block: "center" });
        // What cannot be selected is still worth reading.
        else glide.to(key === "ArrowDown" ? Infinity : 0);
      }
    }
    return true;
  });

  return (
    <div
      onFocus={(event) => (last.current = event.target)}
      className="absolute inset-0 z-20 flex bg-ground [--spacing:min(clamp(0.8px,100vh/1080,2px),max(0.72px,100vw/780))]"
    >
      <aside ref={side} className="flex w-252 shrink-0 flex-col border-r border-stroke bg-surface">
        <button
          data-nav
          onClick={onClose}
          className="mx-12 mt-14 flex h-36 shrink-0 items-center gap-9 rounded-button border border-transparent px-11 text-mid transition-colors hover:bg-surface-up hover:text-text focus:border-accent focus:text-text"
        >
          <Icon name="back" className="size-17" />
          Back
        </button>
        <h1 className="shrink-0 px-24 pt-14 pb-12 font-display text-title leading-tight font-bold tracking-[-0.017em]">Settings</h1>
        <nav aria-label="Settings" className="scroll-hidden flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-12 pb-12">
          {CATEGORIES.map(({ key, label, icon }) => (
            <button
              key={key}
              data-nav
              data-category={key}
              aria-current={key === category ? "page" : undefined}
              onFocus={() => key !== category && onCategory(key)}
              onClick={() => onCategory(key)}
              className={`relative flex h-40 shrink-0 items-center gap-12 rounded-button border border-transparent px-12 text-left text-medium transition-colors focus:border-accent ${
                key === category ? "bg-linear-to-r from-accent/22 to-purple/14 font-semibold text-text" : "text-mid hover:bg-surface-up hover:text-text"
              }`}
            >
              {key === category && <span className="absolute top-10 bottom-10 left-0 w-3 rounded-full bg-linear-to-b from-accent to-purple" />}
              <Icon name={icon} className={`size-18 ${key === category ? "text-accent" : ""}`} />
              <span className="min-w-0 flex-1 truncate">{label}</span>
              {notes[key] && <span className="tabular shrink-0 text-micro font-semibold text-gold">{notes[key]}</span>}
            </button>
          ))}
        </nav>
        <Footer />
      </aside>

      <div ref={pane} className="min-w-0 flex-1 overflow-y-auto">
        <main key={category} className="mx-auto flex max-w-960 animate-fade flex-col gap-22 px-34 pt-30 pb-40">
          <header>
            <h2 className="font-display text-title leading-tight font-bold tracking-[-0.017em]">{current.label}</h2>
            <p className="mt-4 text-dim">{current.about}</p>
          </header>
          {category === "general" && <General />}
          {category === "appearance" && <Appearance {...props} />}
          {category === "library" && <Library {...props} />}
          {category === "emulation" && <Emulation {...props} />}
          {category === "native" && <Native {...props} />}
          {category === "controllers" && <Controllers />}
          {category === "downloads" && <Downloads {...props} />}
          {category === "about" && <About />}
        </main>
      </div>
    </div>
  );
}

function Footer() {
  const version = useRift((s) => s.version);
  return (
    <footer className="flex shrink-0 flex-col gap-14 px-12 pt-10 pb-16">
      <button
        data-nav
        onClick={() => ipc.openWebsite("https://arthur-devv.github.io/rift/submit/").catch(complain)}
        className="-mb-4 flex h-40 items-center justify-center gap-9 rounded-button border border-stroke bg-surface-soft font-semibold text-mid transition duration-150 hover:border-accent hover:bg-surface-up hover:text-text focus:border-accent focus:text-text active:scale-98"
      >
        <Icon name="add" className="size-16 text-accent" />
        Submit a Recomp
      </button>
      {/* It leads nowhere until there is a place for it to lead to. */}
      <button
        data-nav
        onClick={() => toast("Thank you for supporting Rift! More ways to support the project are coming soon.")}
        className="group flex h-40 items-center justify-center gap-9 rounded-button border border-purple/45 bg-linear-to-r from-accent/20 to-purple/28 font-semibold transition duration-150 hover:border-purple hover:from-accent/30 hover:to-purple/42 focus:border-text active:scale-98"
      >
        <Icon name="heart" className="size-16 text-[#ff7aa8] transition-transform duration-200 group-hover:scale-115" />
        Support Us
      </button>
      <div className="mx-6 h-1 bg-stroke-soft" />
      <div className="flex items-center gap-11 px-8">
        <img src="/logo.svg" alt="" className="size-32" />
        <div className="min-w-0">
          <div className="font-display text-medium leading-tight font-bold">Rift</div>
          <div className="tabular truncate text-micro text-dim">Version {version}</div>
        </div>
        <BetaBadge />
      </div>
    </footer>
  );
}

function BetaBadge() {
  if (!useRift((s) => s.beta)) return null;
  return (
    <span className="ml-auto shrink-0 rounded-full border border-purple/50 bg-purple/16 px-8 py-2 text-micro font-bold text-purple">Beta</span>
  );
}

// ── parts of a category ─────────────────────────────────────────────

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h3 className="mb-8 px-4 text-micro font-bold tracking-[0.1em] text-dim uppercase">{title}</h3>
      <div className="rounded-panel border border-stroke-soft bg-surface *:border-stroke-soft *:not-first:border-t">{children}</div>
    </section>
  );
}

function Words({ title, note }: { title: string; note?: ReactNode }) {
  return (
    <span className="min-w-200 flex-1">
      <span className="block text-medium leading-tight font-medium">{title}</span>
      {note && <span className="mt-4 block text-small leading-[1.4] text-dim">{note}</span>}
    </span>
  );
}

const ROW = "flex min-h-62 w-full items-center gap-x-18 gap-y-10 px-18 py-12 text-left";
/** A row that is a button, with the corners of its group. */
const PRESSED =
  "transition-colors duration-150 first:rounded-t-panel last:rounded-b-panel hover:bg-surface-up/50 focus:bg-surface-up/50 focus:shadow-[inset_0_0_0_1px_var(--color-accent)]";

/** A setting with its controls on the right, or below when it is narrow. */
function Row({ title, note, children }: { title: string; note?: ReactNode; children?: ReactNode }) {
  return (
    <div className={`${ROW} flex-wrap`}>
      <Words title={title} note={note} />
      {children && (
        <div data-row className="flex flex-wrap items-center gap-8">
          {children}
        </div>
      )}
    </div>
  );
}

function SwitchRow(props: { title: string; note: string; on: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  const { on, disabled } = props;
  return (
    <button data-nav role="switch" aria-checked={on} aria-label={props.title} disabled={disabled} onClick={() => props.onChange(!on)} className={`${ROW} ${PRESSED} disabled:pointer-events-none`}>
      <Words title={props.title} note={props.note} />
      <span className={`flex h-24 w-42 shrink-0 items-center rounded-full p-3 transition-colors duration-150 ${on ? "bg-linear-to-r from-accent-deep to-accent" : "bg-stroke"} ${disabled ? "opacity-45" : ""}`}>
        <span className={`size-18 rounded-full bg-text shadow-[0_1px_3px_#0008] transition-transform duration-150 ${on ? "translate-x-18" : ""}`} />
      </span>
    </button>
  );
}

function LinkRow(props: { title: string; note: string; state?: string; icon?: IconName; onClick: () => void }) {
  return (
    <button data-nav onClick={props.onClick} className={`${ROW} ${PRESSED}`}>
      <Words title={props.title} note={props.note} />
      {props.state && <span className="tabular shrink-0 text-small font-semibold text-gold">{props.state}</span>}
      <Icon name={props.icon ?? "next"} className="size-17 text-dim" />
    </button>
  );
}

// ── the categories ──────────────────────────────────────────────────

function General() {
  const hardware = useHardware();
  const [overlay, setOverlay] = useState<boolean | null>(null);
  useEffect(() => void ipc.preferences().then((p) => {
    setOverlay(p["overlay"] === true);
    setFull(p["startFullscreen"] === true);
  }), []);
  const [full, setFull] = useState<boolean | null>(null);
  const [inMenu, setInMenu] = useState<boolean | null>(null);
  useEffect(() => void ipc.appMenu().then(setInMenu), []);
  const mangohud = hardware?.helpers.some((h) => h.name === "MangoHud" && h.present);
  return (
    <>
      <Group title="Window">
        <SwitchRow
          title="Open fullscreen"
          note="Rift fills the screen when it starts. F11 switches at any time."
          on={full === true}
          disabled={full === null}
          onChange={(on) => {
            setFull(on);
            ipc.setPreference("startFullscreen", on);
            ipc.fillScreen(on).catch(complain);
          }}
        />
        {inMenu !== null && (
          <SwitchRow
            title="Show Rift in the application menu"
            note="Adds an entry for you only. It finds the new version after you update."
            on={inMenu}
            onChange={(on) => void ipc.setAppMenu(on).then(() => setInMenu(on), complain)}
          />
        )}
        <LinkRow title="Quit Rift" note="Also from here with a controller." icon="close" onClick={() => void ipc.quit().catch(complain)} />
      </Group>
      {!windows && (
        <Group title="While you play">
          <SwitchRow
            title="Show frame rate over games"
            note={
              hardware && !mangohud
                ? "Needs MangoHud, which is not installed on this computer."
                : "MangoHud shows the frame rate and load. It does not reach emulators installed as a Flatpak."
            }
            on={overlay === true}
            disabled={!mangohud || overlay === null}
            onChange={(on) => {
              setOverlay(on);
              ipc.setPreference("overlay", on);
            }}
          />
        </Group>
      )}
      <Group title="This computer">
        <div className="min-h-120 px-18 py-16">{hardware && <ComputerFacts hardware={hardware} />}</div>
      </Group>
    </>
  );
}

function Appearance({ view, onView, onOpen }: Pane) {
  const { hasKey, busy, progress } = useRift((s) => s.portraits);
  return (
    <>
      <Group title="Covers">
        <div className="px-18 py-16">
          <Words title="Cover size" note="How many rows of covers fit the window. The + and - keys change it in the library." />
          <div data-row role="radiogroup" aria-label="Cover size" className="mt-14 grid grid-cols-5 gap-10">
            {COVER_NAMES.map((name, size) => {
              const on = size === view.coverSize;
              const rows = COVER_ROWS[size]!;
              return (
                <button
                  key={name}
                  data-nav
                  role="radio"
                  aria-checked={on}
                  onClick={() => onView({ coverSize: size })}
                  className={`flex min-w-0 flex-col items-center gap-9 rounded-button border px-6 pt-12 pb-10 transition-colors duration-150 focus:border-text ${
                    on ? "border-accent bg-surface-press" : "border-stroke bg-surface-soft hover:bg-surface-up"
                  }`}
                >
                  <span className="flex h-56 flex-col gap-3" aria-hidden>
                    {Array.from({ length: rows }, (_, row) => (
                      <span key={row} className="flex min-h-0 flex-1 justify-center gap-3">
                        {Array.from({ length: rows }, (_, i) => (
                          <span key={i} className={`aspect-2/3 h-full rounded-[12%] ${on ? "bg-linear-to-b from-accent to-purple" : "bg-stroke"}`} />
                        ))}
                      </span>
                    ))}
                  </span>
                  <span className="w-full text-center">
                    <span className={`block truncate text-small ${on ? "font-semibold" : "text-mid"}`}>{name}</span>
                    <span className="block truncate text-micro text-dim">{rows} rows</span>
                  </span>
                </button>
              );
            })}
          </div>
        </div>
        <LinkRow
          title="Portrait covers"
          note={
            hasKey
              ? "Look on SteamGridDB for games without portrait artwork, or change your key."
              : "Look on SteamGridDB for games without portrait artwork. Needs a free key from your account there."
          }
          state={busy ? `${Math.round(progress * 100)}%` : ""}
          onClick={() => onOpen("portraits")}
        />
      </Group>
    </>
  );
}

function Library({ view, onView, onOpen }: Pane) {
  const library = useRift((s) => s.library);
  const [sorting, setSorting] = useState(false);
  const games = useRift((s) => s.games.size);
  const consoles = useRift((s) => s.consoles.length);
  const away = useRift((s) => s.away);
  const lost = useRift((s) => s.lost);
  const refreshing = useRift((s) => s.refreshing);
  const error = useRift((s) => s.error);
  return (
    <>
      <Group title="Order">
        <Row title="Sort games by" note="Pressing S in the library changes it too.">
          <Picker name="Sort by" label={SORTS[view.sort]!.label} highlighted={false} open={sorting} onToggle={() => setSorting(!sorting)}>
            <Menu
              title="Sort by"
              value={String(view.sort)}
              choices={SORTS.map((s, i) => ({ key: String(i), label: s.label }))}
              onClose={() => setSorting(false)}
              onPick={(key) => {
                onView({ sort: Number(key), descending: !SORTS[Number(key)]!.ascending });
                setSorting(false);
              }}
            />
          </Picker>
        </Row>
        <SwitchRow
          title="Reverse the order"
          note="Starts with what would come last."
          on={view.descending === SORTS[view.sort]!.ascending}
          onChange={(on) => onView({ descending: on === SORTS[view.sort]!.ascending })}
        />
      </Group>
      <Group title="Games">
        <Row title={`${plural(games, "game", "games")} on ${plural(consoles, "console", "consoles")}`} note={error || "Refresh after you add or remove game files."}>
          <PillButton onClick={() => refreshing || ipc.refresh()}>{refreshing ? "Refreshing…" : "Refresh library"}</PillButton>
        </Row>
        {away.map((c) => (
          <Row key={c.shortName} title={c.name} note={`${c.problem} Connect the drive or check the folder, then refresh. Your progress is kept.`}>
            <span className="text-small font-semibold text-gold">Unavailable</span>
          </Row>
        ))}
        {lost > 0 && (
          <LinkRow
            title="Moved or renamed games"
            note="Give their progress to the files they are now."
            state={plural(lost, "game", "games")}
            onClick={() => onOpen("lost")}
          />
        )}
        {library !== "export" && (
          <LinkRow title="Add games" note="Choose a folder. Rift recognises the consoles and installs their emulators." icon="add" onClick={() => onOpen("setup")} />
        )}
        <LinkRow title="Add a PC game" note="Anything that runs on this computer, without a ROM." icon="add" onClick={() => onOpen("pc")} />
        {library === "folders" && (
          <LinkRow title="Consoles" note="Change a folder or an emulator, or take a console out of the library." onClick={() => onOpen("consoles")} />
        )}
        <LinkRow title="More filters" note="Show only some genres, decades or series." onClick={() => onOpen("filters")} />
        <LinkRow title="Collections" note="Your progress through each series." onClick={() => onOpen("collections")} />
        <LinkRow title="Missing Games" note="Releases you do not have, and your wishlist." onClick={() => onOpen("missing")} />
      </Group>
    </>
  );
}

function Emulation({ onOpen }: Pane) {
  const { items, installed, requiredMissing, fullscreen, backUpSaves } = useRift((s) => s.emulators);
  return (
    <>
      <Group title="Playing">
        <SwitchRow title="Play fullscreen" note="Emulators Rift manages start games over the whole screen." on={fullscreen} onChange={ipc.setFullscreen} />
        <SwitchRow
          title="Back up saves"
          note="Copies your saves before and after you play in an emulator Rift manages. To restore one, open the game and choose Saves."
          on={backUpSaves}
          onChange={ipc.setBackUpSaves}
        />
      </Group>
      <Group title="Emulators">
        <LinkRow
          title="Manage emulators"
          note={`${installed} of ${items.length} installed. Install, update and open them, and import firmware.`}
          state={requiredMissing ? `${requiredMissing} needed` : ""}
          onClick={() => onOpen("emulators")}
        />
      </Group>
    </>
  );
}

function Native({ onOpen }: Pane) {
  const hardware = useHardware();
  const installed = useRift((s) => s.ports.items.filter((p) => p.installed).length);
  const updates = useRift((s) => s.ports.updates);
  const account = useRift((s) => s.projects.account);
  const total = useRift((s) => s.projects.total);
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Group title="Native versions">
        <LinkRow
          title="Manage native versions"
          note={`${installed} installed with Rift’s own guides. Update them and back up their saves.`}
          state={updates ? plural(updates, "update", "updates") : ""}
          onClick={() => onOpen("native")}
        />
        <LinkRow title="Add a PC game" note="Anything that runs on this computer, without a ROM." icon="add" onClick={() => onOpen("pc")} />
        <LinkRow
          title="Discover"
          note={total ? `${plural(total, "project", "projects")} found on GitHub.` : "Find ports, decompilations and recompilations on GitHub."}
          onClick={() => onOpen("discover")}
        />
      </Group>
      <Group title="GitHub">
        <Row
          title="Account for finding projects"
          note={
            account === "none"
              ? "None. GitHub answers more questions with one, so Rift finds more projects."
              : `Rift uses ${account === "tool" ? "the GitHub tool’s account" : "your token"}.`
          }
        >
          <PillButton onClick={() => setAsking(true)}>{account === "none" ? "Add an account…" : "Change…"}</PillButton>
        </Row>
      </Group>
      {!windows && (
        <Group title="For Windows versions">
          {hardware?.helpers
            .filter((h) => h.name !== "MangoHud")
            .map((h) => (
              <Row key={h.name} title={h.name} note={h.about}>
                <span className={`text-small font-semibold ${h.present ? "text-good" : "text-dim"}`}>{h.present ? "Found" : "Not found"}</span>
              </Row>
            ))}
        </Group>
      )}
      {asking && <AccountSheet onClose={() => setAsking(false)} />}
    </>
  );
}

function Controllers() {
  const controller = useRift((s) => s.controller);
  const family = useRift((s) => s.controllerFamily);
  const map = useButtonMap();
  return (
    <>
      <Group title="Connected">
        <Row title={controller || "No controller"} note={controller ? "The first controller that is connected controls Rift." : "Connect one and it works right away."}>
          {controller && <span className="text-small font-semibold text-good">Connected</span>}
        </Row>
      </Group>
      <Group title="Buttons">
        <dl className="px-18 py-10">
          {buttonActions(map, meaning).map(([action, buttons]) => (
            <div key={action} className="flex items-center gap-16 py-5">
              <dt className="w-40/100 shrink-0 text-mid">{action}</dt>
              <dd className="flex flex-wrap gap-6">
                {buttons.map((b) => (
                  <PadButton key={b} button={b} family={family} long />
                ))}
              </dd>
            </div>
          ))}
        </dl>
        <LinkRow
          title="Change the buttons"
          note="Opens the folder with pad.json. Rift reads it when it starts."
          icon="folder"
          onClick={() => ipc.openButtonMap().catch(complain)}
        />
      </Group>
    </>
  );
}

/** Something that is downloaded or installed right now. */
interface Transfer {
  key: string;
  name: string;
  text: string;
  progress: number | null;
  cancel?: () => void;
}

function Downloads({ onOpen }: Pane) {
  const emulators = useRift((s) => s.emulators);
  const ports = useRift((s) => s.ports);
  const projects = useRift((s) => s.projects);
  const portraits = useRift((s) => s.portraits);
  const release = useRift((s) => s.release);
  const checking = emulators.checking || ports.checking || release.checking;
  const now: Transfer[] = [
    ...emulators.items
      .filter((e) => e.busy)
      .map((e) => ({ key: e.id, name: e.name, text: e.statusText, progress: e.progress, cancel: e.canCancel ? () => ipc.cancelEmulator(e.id) : undefined })),
    ...ports.items
      .filter((p) => p.busy)
      .map((p) => ({ key: `port ${p.id}`, name: p.name, text: p.statusText, progress: p.progress, cancel: p.canCancel ? () => ipc.cancelPort(p.id) : undefined })),
    ...projects.jobs
      .filter((j) => j.stage !== "idle")
      .map((j) => ({ key: `project ${j.id}`, name: j.id, text: j.text, progress: j.progress, cancel: j.canCancel ? () => ipc.cancelProject(j.id) : undefined })),
    ...(portraits.busy
      ? [{ key: "portraits", name: "Portrait covers", text: portraits.status, progress: portraits.progress, cancel: () => ipc.stopPortraits() }]
      : []),
  ];
  const update = (title: string, count: number, place: Destination) =>
    count > 0 && <LinkRow title={title} note="Choose which to update." state={plural(count, "update", "updates")} onClick={() => onOpen(place)} />;
  return (
    <>
      <Group title="Updates">
        <SwitchRow
          title="Check for updates daily"
          note="When Rift starts, it looks for new releases of Rift itself, and of the emulators and native versions you have. Nothing is installed by itself."
          on={emulators.autoCheck}
          onChange={ipc.setAutoCheck}
        />
        <Row title="Check now" note="Rift, emulators and native versions.">
          <PillButton
            disabled={checking}
            onClick={() => {
              ipc.checkForUpdates();
              ipc.checkPorts();
              ipc.checkRelease();
            }}
          >
            {checking ? "Checking…" : "Check for updates"}
          </PillButton>
        </Row>
        {release.newer && <NewVersion version={release.newer} />}
        {update("Emulators", emulators.updates, "emulators")}
        {update("Native versions", ports.updates, "native")}
        {update("Projects from Discover", projects.updates, "discover")}
      </Group>
      <Group title="Now">
        {now.length === 0 ? (
          <p className="px-18 py-20 text-dim">Nothing is being downloaded or installed.</p>
        ) : (
          now.map((t) => (
            <div key={t.key} data-row className={ROW}>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-medium font-medium">{t.name}</span>
                <span className="tabular mt-2 mb-8 block truncate text-small text-dim">{t.text}</span>
                <ProgressLine value={t.progress} />
              </span>
              {t.cancel && <PillButton onClick={t.cancel}>Cancel</PillButton>}
            </div>
          ))
        )}
      </Group>
    </>
  );
}

const PROJECT = "https://github.com/arthur-devv/rift";

/** Where to get it. Rift does not replace itself. */
function NewVersion({ version }: { version: string }) {
  return (
    <LinkRow
      title={`Rift ${version} is available`}
      note="Opens its page on GitHub, with the changes and the download."
      state="New"
      icon="external"
      onClick={() => void ipc.openWebsite(`${PROJECT}/releases`).catch(complain)}
    />
  );
}

function About() {
  const newer = useRift((s) => s.release.newer);
  const version = useRift((s) => s.version);
  const beta = useRift((s) => s.beta);
  const open = (url: string) => () => void ipc.openWebsite(url).catch(complain);
  return (
    <>
      <div className="flex items-center gap-20 rounded-panel border border-stroke-soft bg-linear-to-br from-accent/14 via-surface to-purple/16 px-24 py-22">
        <img src="/logo.svg" alt="" className="size-72" />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-10">
            <span className="font-display text-title leading-tight font-bold">Rift</span>
            <span>
              <BetaBadge />
            </span>
          </div>
          <div className="tabular mt-3 text-mid">Version {version}</div>
          {beta && <p className="mt-6 text-small text-dim">Expect bugs and changes. Back up your settings and saves.</p>}
        </div>
      </div>
      {newer && (
        <Group title="Update">
          <NewVersion version={newer} />
        </Group>
      )}
      <Group title="On GitHub">
        <LinkRow title="What is new" note="Every release, with its changes." icon="external" onClick={open(`${PROJECT}/releases`)} />
        <LinkRow title="Report a problem" note="Say what went wrong, or ask for something." icon="external" onClick={open(`${PROJECT}/issues/new/choose`)} />
        <LinkRow title="Source code" note="Free under the MIT licence." icon="external" onClick={open(PROJECT)} />
      </Group>
    </>
  );
}
