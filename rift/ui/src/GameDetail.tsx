import { bestNative } from "./choices";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { Game, GameDetails, PlayOption, PortView, ProjectRow } from "./bindings";
import { Menu } from "./controls";
import { lastPlayed, measured, parseDuration, playTime, plural, released, STATUS_LABELS, STATUSES } from "./format";
import { useSize } from "./Tiles";
import { SectionTitle } from "./Home";
import { Icon, type IconName } from "./icons";
import * as ipc from "./ipc";
import { boxOf, controlsIn, nearest } from "./across";
import { byKeys, byPad } from "./hands";
import { useHints } from "./Hints";
import { isAccept, isCancel, useKeys } from "./keys";
import { Lightbox } from "./Lightbox";
import { ConsoleMark, statusTint, StatusMark } from "./marks";
import { AddNative } from "./AddNative";
import { CoverPicker } from "./CoverPicker";
import { Poster } from "./Poster";
import { OwnSheet } from "./Own";
import { SavesSheet } from "./Saves";
import { useGlide } from "./scroll";
import { useDownloads } from "./Discover";
import { BestNative, Ways } from "./Ways";
import { openField } from "./typing";
import { ALL_PROJECTS, toast, useProjects, useRift } from "./store";

const RATINGS: Record<string, { label: string; level: number; tint: string }> = {
  perfect: { label: "Perfect", level: 5, tint: "text-good" },
  great: { label: "Great", level: 4, tint: "text-good" },
  playable: { label: "Playable", level: 3, tint: "text-accent" },
  issues: { label: "Has problems", level: 2, tint: "text-gold" },
  broken: { label: "Does not run", level: 1, tint: "text-bad" },
};

/** Ask again whenever the game changes: Rust decides what can be played. */
function useDetails(id: string): [GameDetails | null, () => void] {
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

export function GameDetail(props: { game: Game; active: boolean; onNative: (port: string, game: string) => void; onProject: (project: ProjectRow, game: string) => void; onDiscover: (game: string) => void; onClose: () => void; onStop: () => void }) {
  const { game, onNative, onClose, onStop } = props;
  const view = useRef<HTMLDivElement>(null);
  const { width, unit } = useSize(view);
  const glide = useGlide(view, () => (view.current?.clientHeight ?? 0) * 0.2);
  const [details, reload] = useDetails(game.id);
  const console = useRift((s) => s.consoles.find((c) => c.shortName === game.console));
  const running = useRift((s) => (s.running?.game === game.id ? s.running : null));
  const ports = useRift((s) => s.ports.items).filter((p) => p.games.includes(game.id));
  const found = useProjects(useMemo(() => ({ ...ALL_PROJECTS, game: game.id }), [game.id]));
  useDownloads((found?.items ?? []).slice(0, 10).map((p) => p.id));
  const best = details && found && bestNative(game.id, found.items, details.options);
  const [menu, setMenu] = useState(false);
  const [adding, setAdding] = useState(false);
  const [covering, setCovering] = useState(false);
  const [saving, setSaving] = useState(false);
  const [editing, setEditing] = useState(false);
  const [image, setImage] = useState(-1);

  const media = details
    ? [...(details.hasBox ? ["box"] : []), ...Array.from({ length: details.screenshots }, (_, i) => `shot/${i}`)]
    : [];
  const play = () => (running ? onStop() : void ipc.launch(game.id));
  const chooseDisc = (disc: number) => void ipc.setDisc(game.id, disc).then(reload, (why) => toast(String(why)));
  const prefer = (option: string) =>
    ipc.setPreferred(game.id, option).then(reload, (why) => toast(String(why)));

  /** What the arrow keys are on. Without it, Accept plays. */
  const [on, setOn] = useState<"" | "play" | "other">("");
  const last = useRef(-1);
  /** Arrow keys go to the nearest button, and scroll where the next one is far. */
  const move = (key: string) => {
    const page = view.current!;
    const frame = page.getBoundingClientRect();
    // Where things will be once the page has stopped moving.
    const moving = glide.target() - page.scrollTop;
    const controls = controlsIn(page);
    const boxes = controls.map((c) => {
      const { left, right, top, bottom } = boxOf(c);
      return { left, right, top: top - moving, bottom: bottom - moving };
    });
    const inside = (i: number) => !!boxes[i] && boxes[i].bottom > frame.top && boxes[i].top < frame.bottom;
    const down = key === "ArrowDown";
    const level = key === "ArrowLeft" || key === "ArrowRight";
    let from = controls.indexOf(document.activeElement as HTMLElement);
    if (!inside(from)) from = controls.findIndex((c) => "start" in c.dataset);
    const edge = { ...frame.toJSON(), top: down ? frame.top : frame.bottom, bottom: down ? frame.top : frame.bottom };
    const to = inside(from) ? nearest(boxes[from]!, boxes, key) : level ? boxes.findIndex((_, i) => inside(i)) : nearest(edge, boxes, key);
    const box = boxes[to];
    const reach = frame.height * 0.3;
    if (!box || box.top > frame.bottom + reach || box.bottom < frame.top - reach) {
      if (!level) glide.to(glide.target() + (down ? 1 : -1) * 120 * unit);
      return;
    }
    controls[to]!.focus({ preventScroll: true });
    // The pictures go sideways in a row of their own.
    controls[to]!.closest("[data-strip]") && controls[to]!.scrollIntoView({ block: "nearest", inline: "nearest" });
    const room = 70 * unit;
    const past = box.bottom + room - frame.bottom;
    const before = box.top - room - frame.top;
    if (before < 0 && !level) glide.to(glide.target() + before);
    else if (past > 0) glide.to(glide.target() + Math.min(past, Math.max(0, before)));
  };
  /** The selected button, when it can be seen. */
  const selected = () => {
    const at = document.activeElement;
    if (!byKeys() || !(at instanceof HTMLElement) || !view.current || !controlsIn(view.current).includes(at)) return null;
    const box = boxOf(at);
    return box.bottom > 0 && box.top < view.current.clientHeight ? at : null;
  };
  // A menu or a dialog that closes gives the focus back to where it was.
  useEffect(() => {
    if (!byKeys() || menu || last.current < 0 || document.activeElement !== document.body || document.querySelector("[role=dialog]")) return;
    view.current && controlsIn(view.current)[last.current]?.focus({ preventScroll: true });
  });
  useHints([
    ["Enter", on === "other" ? "Select" : running ? "Close game" : "Play"],
    ["Escape", "Back"],
    ["f", "Favourite"],
    ["t", "Play with"],
    ["s", "Status"],
    [["PageUp", "PageDown"], "Scroll"],
  ]);

  useKeys(({ key, repeat }) => {
    if (key.startsWith("Arrow")) move(key);
    else if (key === "PageUp" || key === "PageDown") glide.to(glide.target() + (view.current?.clientHeight ?? 0) * (key === "PageUp" ? -0.7 : 0.7));
    else if (repeat) return true;
    else if (isCancel(key)) onClose();
    else if (isAccept(key)) {
      const at = selected();
      at ? at.click() : play();
    }
    else if (key === "s") ipc.setStatus(game.id, STATUSES[(STATUSES.indexOf(game.status) + 1) % STATUSES.length]!);
    else if (key === "f") ipc.setFavorite(game.id, !game.favorite);
    else if (key === "t") setMenu(true);
    else if (key === "c") setCovering(true);
    // Nothing behind this page hears a key.
    return true;
  }, props.active);

  const art = Math.min(Math.round(Math.sqrt((300 * unit) ** 2 * (1.4 / 1.5))), (width - 48 * unit) * 0.34);
  return (
    <div
      ref={view}
      data-ring
      onFocus={(event) => {
        const at = controlsIn(event.currentTarget).indexOf(event.target);
        if (at < 0) return;
        last.current = at;
        setOn("start" in event.target.dataset ? "play" : "other");
      }}
      onBlur={() => setOn("")}
      onPointerDown={() => (last.current = -1)}
      className="absolute inset-0 z-20 overflow-x-hidden overflow-y-auto bg-ground"
    >
      {game.cover && (
        <div className="pointer-events-none absolute inset-x-0 top-0 h-[min(62vh,calc(var(--spacing)*620))] animate-fade">
          <img src={ipc.picture("backdrop", game.id, game.cover)} alt="" className="size-full opacity-42" />
          <div className="absolute inset-0 bg-linear-to-b from-ground/0 via-ground/45 to-ground" />
        </div>
      )}
      <header className="relative flex h-64 items-center px-20">
        <button onClick={onClose} className="flex h-34 items-center gap-8 rounded-button px-8 font-medium text-mid hover:text-text">
          <Icon name="back" />
          Back
        </button>
        <div className="flex-1" />
        {console && (
          <div className="flex items-center gap-10 font-medium text-mid">
            {console.name}
            <ConsoleMark console={console} className="size-32" />
          </div>
        )}
      </header>

      {width > 0 && (
        <div key={game.id} className="relative flex animate-rise flex-col gap-36 px-24 pb-56">
          <div className="flex items-start gap-32">
            <div
              data-area
              className="group relative shrink-0 rounded-[4.5%/3%] shadow-[0_0_36px_#0009]"
              style={{ width: art }}
              onContextMenu={(event) => {
                event.preventDefault();
                setCovering(true);
              }}
            >
              <Poster game={game} width={art} />
              <button
                data-nav
                onClick={() => setCovering(true)}
                className="absolute inset-x-10 bottom-10 h-32 rounded-button bg-ground-deep/82 text-small opacity-0 transition-opacity group-hover:opacity-100 hover:text-accent"
              >
                Change cover
              </button>
            </div>
            <div className="min-w-0 flex-1">
              <Title game={game} logo={details?.hasLogo ?? false} />

              <div className="relative mt-22 flex items-center gap-10">
                <PlayButton running={!!running} stopping={running?.stopping ?? false} onClick={play} />
                {details && (
                  <Method details={details} open={menu} onOpen={setMenu} onPick={prefer} onAdd={() => setAdding(true)} onRemoved={reload} ports={ports} onPort={(port) => onNative(port, game.id)} found={found?.total ?? 0} onDiscover={() => props.onDiscover(game.id)} onSaves={() => setSaving(true)} own={game.own} onEdit={() => setEditing(true)} onDisc={chooseDisc} />
                )}
                <button
                  data-nav
                  aria-label={game.favorite ? "Remove from favourites" : "Add to favourites"}
                  aria-pressed={game.favorite}
                  onClick={() => ipc.setFavorite(game.id, !game.favorite)}
                  className={`grid size-42 place-items-center rounded-button border border-stroke bg-surface-soft transition-colors hover:bg-surface-up ${game.favorite ? "text-gold" : "text-mid hover:text-text"}`}
                >
                  <Icon name={game.favorite ? "starred" : "star"} />
                </button>
                {details?.emulator && (
                  <button
                    data-nav
                    onClick={() => setSaving(true)}
                    className="h-42 rounded-button border border-stroke bg-surface-soft px-14 text-small text-mid transition-colors hover:bg-surface-up hover:text-text"
                  >
                    Saves
                  </button>
                )}
                {game.own && (
                  <button
                    data-nav
                    onClick={() => setEditing(true)}
                    className="h-42 rounded-button border border-stroke bg-surface-soft px-14 text-small text-mid transition-colors hover:bg-surface-up hover:text-text"
                  >
                    Edit
                  </button>
                )}
              </div>
              {details && !running && <Problem option={details.options.find((o) => o.key === details.preferred)} />}

              {details && details.discs.length > 1 && (
                <div className="mt-14 flex flex-wrap items-center gap-6" role="radiogroup" aria-label="Disc">
                  {details.discs.map((label, disc) => (
                    <button
                      key={label}
                      data-nav
                      role="radio"
                      aria-checked={disc === details.disc}
                      onClick={() => chooseDisc(disc)}
                      className={`h-30 rounded-full border px-12 text-small transition-colors ${disc === details.disc ? "border-accent bg-accent/16 font-semibold" : "border-stroke text-mid hover:bg-surface-up"}`}
                    >
                      {label}
                    </button>
                  ))}
                  <span className="ml-6 text-small text-dim">Play starts this disc</span>
                </div>
              )}

              {best && <BestNative game={game.id} project={best} onOpen={() => props.onProject(best, game.id)} />}

              <div className="mt-14 flex flex-wrap gap-6" role="radiogroup" aria-label="Status">
                {STATUSES.map((status) => {
                  const on = game.status === status;
                  return (
                    <button
                      key={status}
                      data-nav
                      role="radio"
                      aria-checked={on}
                      onClick={() => ipc.setStatus(game.id, status)}
                      className={`relative flex h-34 items-center gap-8 rounded-full border px-12 text-small transition-colors ${on ? `border-current ${statusTint(status)}` : "border-stroke text-mid hover:bg-surface-up"}`}
                    >
                      {on && <span className="absolute inset-0 rounded-full bg-current opacity-16" />}
                      <StatusMark status={status} />
                      <span className={on ? "text-text" : ""}>{STATUS_LABELS[status]}</span>
                    </button>
                  );
                })}
              </div>

              <Figures game={game} details={details} />
              <Performance details={details} running={!!running} />
              {details && (
                <Ways
                  game={game.id}
                  details={details}
                  ports={ports}
                  projects={found?.items ?? []}
                  onPrefer={prefer}
                  onPort={(port) => onNative(port, game.id)}
                  onProject={(project) => props.onProject(project, game.id)}
                  onAll={() => props.onDiscover(game.id)}
                />
              )}
              {details && <About game={game} details={details} console={console?.name ?? ""} wide={width - art > 640 * unit} />}
            </div>
          </div>

          {media.length > 0 && (
            <section>
              <SectionTitle title="Media" note={plural(media.length, "image", "images")} />
              <div data-strip className="scroll-hidden -mx-4 mt-8 flex gap-12 overflow-x-auto p-4">
                {media.map((kind, i) => (
                  <button
                    key={kind}
                    data-nav
                    onClick={() => setImage(i)}
                    className="group relative aspect-4/3 w-300 shrink-0 overflow-hidden rounded-[calc(var(--spacing)*4)] border border-stroke bg-surface transition-colors hover:border-accent"
                  >
                    <img src={ipc.picture(kind, game.id, game.cover)} alt="" loading="lazy" className="size-full object-contain transition-opacity group-hover:opacity-75" />
                    {kind === "box" && (
                      <span className="absolute bottom-10 left-10 flex h-24 items-center rounded-full bg-ground-deep/82 px-9 text-micro">Original box</span>
                    )}
                  </button>
                ))}
              </div>
            </section>
          )}
        </div>
      )}

      {image >= 0 && media[image] && (
        <Lightbox game={game} media={media} at={image} onMove={setImage} onClose={() => setImage(-1)} />
      )}
      {covering && <CoverPicker game={game} canReset={details?.ownCover ?? false} onClose={() => setCovering(false)} />}
      {editing && <OwnSheet game={game} onClose={() => setEditing(false)} onRemoved={onClose} />}
      {saving && <SavesSheet game={game} onClose={() => setSaving(false)} />}
      {adding && details && (
        <AddNative
          game={game}
          ports={ports.filter((p) => !p.guided)}
          onClose={() => setAdding(false)}
          onAdded={() => {
            setAdding(false);
            // You added it to play it. The menu switches back.
            ipc.details(game.id).then((next) => {
              const added = next?.options.at(-1);
              if (added?.version) prefer(added.key);
            });
          }}
        />
      )}
    </div>
  );
}

function Title({ game, logo }: { game: Game; logo: boolean }) {
  const [failed, setFailed] = useState(false);
  if (!logo || failed)
    return <h1 className="font-sans text-display leading-[1.08] font-bold tracking-[-0.022em]">{game.title}</h1>;
  return (
    <>
      <img
        src={ipc.picture("logo", game.id, game.cover)}
        alt=""
        onError={() => setFailed(true)}
        className="h-138 max-w-full object-contain object-left"
      />
      <h1 className="mt-6 truncate text-large font-semibold text-mid">{game.title}</h1>
    </>
  );
}

function PlayButton(props: { running: boolean; stopping: boolean; onClick: () => void }) {
  return (
    <button
      data-nav
      data-start
      onClick={props.onClick}
      className={`flex h-42 w-176 items-center justify-center gap-9 rounded-button bg-linear-to-r text-medium font-semibold text-white ring-2 ring-offset-1 ring-offset-transparent transition-[filter] hover:brightness-112 active:brightness-88 ${
        props.running ? "from-[#3a97ee] to-[#2459d2] ring-[#3a97ee]/55" : "from-[#45b52c] to-[#159a4c] ring-[#45b52c]/55"
      }`}
    >
      <Icon name={props.running ? "close" : "play"} />
      {!props.running ? "Play" : props.stopping ? "Closing…" : "Cancel"}
    </button>
  );
}

const kind = (option: PlayOption) => (option.version ? "Native" : "Emulation");

/** Which way the game starts, and the other ways it can. */
function Method(props: {
  details: GameDetails;
  open: boolean;
  onOpen: (open: boolean) => void;
  onPick: (option: string) => void;
  onAdd: () => void;
  onRemoved: () => void;
  ports: PortView[];
  onPort: (port: string) => void;
  /** How many projects on GitHub play it. */
  found: number;
  onDiscover: () => void;
  onSaves: () => void;
  /** You added it: there is no game to find other versions of. */
  own: boolean;
  onEdit: () => void;
  onDisc: (disc: number) => void;
}) {
  const { details, open, onOpen, onPick, onAdd, onRemoved } = props;
  const chosen = details.options.find((o) => o.key === details.preferred) ?? details.options[0]!;
  const version = chosen.version;
  const linked = details.options.map((o) => o.version?.port);
  return (
    <div className="relative">
      <button
        data-nav
        aria-label="Play with"
        aria-expanded={open}
        onClick={() => onOpen(!open)}
        className={`flex h-42 max-w-320 items-center gap-10 rounded-button border bg-surface-soft pr-12 pl-14 text-left transition-colors hover:bg-surface-up ${open ? "border-accent" : "border-stroke"}`}
      >
        <span className="min-w-0">
          <span className="block text-micro leading-tight text-dim">{kind(chosen)}</span>
          <span className="block truncate leading-tight font-semibold">{chosen.name || "No emulator"}</span>
        </span>
        <Icon name="open" className={`size-15 text-mid transition-transform duration-200 ${open ? "rotate-180" : ""}`} />
      </button>
      {open && (
        <Menu
          title="Play with"
          className="left-0 w-352"
          value={chosen.key}
          onClose={() => onOpen(false)}
          choices={[
            ...details.options.map((o) => ({
              key: o.key,
              label: o.name || "No emulator",
              detail: o.problem || o.detail,
              note: kind(o),
            })),
            ...(details.discs.length > 1
              ? details.discs.flatMap((label, disc) =>
                  disc === details.disc ? [] : [{ key: `disc:${disc}`, label: `Change to ${label}`, mark: <Icon name="next" className="size-15 text-mid" /> }],
                )
              : []),
            ...(props.own ? [{ key: "edit", label: "Rename or remove…", mark: <Icon name="settings" className="size-15 text-mid" /> }] : []),
            ...props.ports
              .filter((p) => p.guided)
              .map((p) => ({
                key: `port:${p.id}`,
                label: linked.includes(p.id) ? `Manage ${p.name}…` : `Set up ${p.name}…`,
                detail: p.busy ? p.statusText : undefined,
                mark: <Icon name={linked.includes(p.id) ? "settings" : "add"} className="size-15 text-mid" />,
              })),
            ...(props.own ? [] : [{
              key: "discover",
              label: "Find native versions…",
              detail: props.found ? `${plural(props.found, "project", "projects")} on GitHub` : undefined,
              mark: <Icon name="search" className="size-15 text-mid" />,
            }]),
            { key: "add", label: props.own ? "Link another version…" : "Link one you installed…", mark: <Icon name="add" className="size-15 text-mid" /> },
            ...(details.emulator ? [{ key: "saves", label: "Saves and backups…", detail: `Of ${details.emulator}`, mark: <Icon name="download" className="size-15 text-mid" /> }] : []),
            ...(version && !version.port && !(props.own && details.options.length < 2) ? [{ key: "remove", label: `Unlink ${version.name}`, mark: <Icon name="close" className="size-15 text-mid" /> }] : []),
          ]}
          onPick={(key) => {
            onOpen(false);
            if (key.startsWith("port:")) props.onPort(key.slice(5));
            else if (key === "discover") props.onDiscover();
            else if (key === "saves") props.onSaves();
            else if (key === "edit") props.onEdit();
            else if (key.startsWith("disc:")) props.onDisc(Number(key.slice(5)));
            else if (key === "add") onAdd();
            else if (key === "remove") {
              ipc.removeNative(version!.id).then(
                () => {
                  onRemoved();
                  toast(`Unlinked ${version!.name}. Its files and saves are untouched.`);
                },
                (why) => toast(String(why)),
              );
            } else if (key !== chosen.key) onPick(key);
          }}
        />
      )}
    </div>
  );
}

function Problem({ option }: { option?: PlayOption }) {
  return option?.problem ? <p className="mt-10 max-w-640 text-small text-gold">{option.problem}</p> : null;
}

function Figures({ game, details }: { game: Game; details: GameDetails | null }) {
  const [editing, setEditing] = useState(false);
  const runs = details?.compatibility;
  const rating = runs ? RATINGS[runs.rating] : undefined;
  return (
    <dl className="mt-16 flex min-h-54 flex-wrap gap-x-34 gap-y-14">
      <Fact icon="clock" name="Play time">
        {playTime(game.playTime) || "—"}
      </Fact>
      <Fact icon="flag" name="Time to beat">
        {editing ? (
          <Duration game={game} onDone={() => setEditing(false)} />
        ) : (
          <button data-nav onClick={() => setEditing(true)} className="min-w-88 rounded-[calc(var(--spacing)*4)] text-left font-semibold hover:text-accent">
            {game.timeToBeat > 0 ? `${game.timeToBeatIsYours ? "" : "About "}${playTime(game.timeToBeat)}` : "—"}
          </button>
        )}
      </Fact>
      <Fact icon="calendar" name="Last played">
        {lastPlayed(game.lastPlayed) || "Never"}
      </Fact>
      {details && !game.own && (
        <Fact icon="games" name={details.emulator ? `Runs on ${details.emulator}` : "Emulation"}>
          <span className={`flex items-center gap-12 ${rating?.tint ?? "text-dim"}`}>
            {rating?.label ?? "Not rated"}
            {rating && (
              <span className="flex gap-3">
                {[1, 2, 3, 4, 5].map((n) => (
                  <span key={n} className={`h-5 w-12 rounded-full ${n <= rating.level ? "bg-current" : "bg-stroke"}`} />
                ))}
              </span>
            )}
          </span>
          {runs && <span className="block text-micro font-normal text-dim">{runs.estimate ? "Estimate for this console" : runs.source}</span>}
        </Fact>
      )}
    </dl>
  );
}

/** How it runs now, or how it ran the last time. */
function Performance({ details, running }: { details: GameDetails | null; running: boolean }) {
  const now = useRift((s) => s.performance);
  const last = details?.lastSession;
  if (running ? !now : !last) return null;
  return (
    <p className="tabular mt-12 text-small whitespace-pre-wrap text-dim">
      {running ? `Now  ·  ${measured(now!)}` : `Last session with ${last!.name}, ${playTime(last!.seconds)}  ·  ${measured(last!.performance)}`}
    </p>
  );
}

function Fact({ icon, name, children }: { icon: IconName; name: string; children: ReactNode }) {
  return (
    <div>
      <dt className="flex items-center gap-6 text-small text-dim">
        <Icon name={icon} className="size-14" />
        {name}
      </dt>
      <dd className="mt-5 text-medium leading-tight font-semibold">{children}</dd>
    </div>
  );
}

function Duration({ game, onDone }: { game: Game; onDone: () => void }) {
  const cancelled = useRef(false);
  const field = useRef<HTMLInputElement>(null);
  // With a controller there is nothing else to do with it.
  useEffect(() => void (byPad() && openField(field.current!)), []);
  return (
    <input
      ref={field}
      autoFocus
      aria-label="Time to beat"
      placeholder="8h 30m"
      defaultValue={game.timeToBeat > 0 ? `${(game.timeToBeat / 3600).toFixed(1).replace(/\.0$/, "")}h` : ""}
      onFocus={(event) => event.target.select()}
      onKeyDown={(event) => {
        if (event.key === "Enter") event.currentTarget.blur();
        if (event.key === "Escape") cancelled.current = true;
      }}
      onBlur={(event) => {
        const seconds = cancelled.current || event.target.value === event.target.defaultValue ? null : parseDuration(event.target.value);
        if (seconds !== null) ipc.setTimeToBeat(game.id, seconds);
        onDone();
      }}
      className="-my-3 h-24 w-88 rounded-[calc(var(--spacing)*6)] border border-accent bg-surface-soft px-7 text-small font-normal"
    />
  );
}

function About({ game, details, console, wide }: { game: Game; details: GameDetails; console: string; wide: boolean }) {
  const facts = [
    ["Released", released(details)],
    ["Console", game.own ? "" : console],
    ["Version", game.version],
    ["Developer", details.developer],
    ["Publisher", details.publisher],
    ["Genre", details.genre],
    ["Players", details.players > 1 ? String(details.players) : ""],
    ["Times played", game.playCount > 0 ? String(game.playCount) : ""],
  ].filter(([, value]) => value);
  if (!facts.length && !details.description) return null;
  return (
    <div className="mt-24 rounded-panel border border-stroke-soft bg-surface-soft p-20">
      {details.description && <p className="mb-16 max-w-640 leading-[1.5] whitespace-pre-line text-mid select-text">{details.description}</p>}
      <dl className={`grid gap-x-26 ${wide ? "grid-cols-2" : ""}`}>
        {facts.map(([name, value]) => (
          <div key={name} className="flex h-32 items-center gap-8 border-t border-stroke-soft">
            <dt className="w-96 shrink-0 text-micro tracking-[0.07em] text-dim">{name}</dt>
            <dd className="truncate" title={value}>
              {value}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

