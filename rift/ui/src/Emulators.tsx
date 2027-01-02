import { useEffect, useState, type ReactNode } from "react";
import type { EmulatorView, Plan, Source, Wish } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { plural } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { EmulatorIcon, EmulatorState, ProgressLine } from "./marks";
import { Facts, Line, Section, SplitPage, SplitRow } from "./Split";
import { toast, useRift } from "./store";

const complain = (why: unknown) => toast(String(why));

/** Changes emulators. Where a plan has to be agreed to, the sheet asks first. */
export function useChange(): [act: (wish: Wish, of?: string, source?: Source | null) => Promise<void>, question: ReactNode] {
  const [plan, setPlan] = useState<Plan | null>(null);
  const act = async (wish: Wish, of = "", source: Source | null = null) => {
    const plan = await ipc.planEmulators(wish, of, source);
    if (plan.confirm) setPlan(plan);
    else ipc.changeEmulators(plan);
  };
  const question = plan && (
    <Sheet
      title={plan.title}
      onClose={() => setPlan(null)}
      actions={
        <>
          {plan.button && (
            <PillButton
              primary
              onClick={() => {
                setPlan(null);
                ipc.changeEmulators(plan);
              }}
            >
              {plan.button}
            </PillButton>
          )}
          <PillButton onClick={() => setPlan(null)}>{plan.button ? "Cancel" : "Close"}</PillButton>
        </>
      }
    >
      <p className="whitespace-pre-line">{plan.body}</p>
    </Sheet>
  );
  return [act, question];
}

/** Every emulator Rift knows, and all about the selected one. */
export function EmulatorsPage({ startAt, onClose }: { startAt: string; onClose: () => void }) {
  const all = useRift((s) => s.emulators);
  const { items } = all;
  const [id, setId] = useState(startAt || items[0]?.id);
  const current = items.find((e) => e.id === id) ?? items[0];
  const [act, question] = useChange();

  useEffect(() => void ipc.refreshEmulators(), []);

  const facts = [
    `${all.installed} of ${items.length} installed`,
    all.requiredMissing > 0 && `${all.requiredMissing} needed by your library`,
    all.updates > 0 && plural(all.updates, "update", "updates"),
  ];
  return (
    <>
      <SplitPage
        title="Emulators"
        facts={facts}
        tools={
          <>
        {all.requiredMissing > 0 && (
          <PillButton primary onClick={() => act("allRequired")}>
            Install {all.requiredMissing} your library needs
          </PillButton>
        )}
        {all.installed < items.length && <PillButton onClick={() => act("allMissing")}>Install all missing</PillButton>}
        {all.updates > 0 && <PillButton onClick={() => act("allUpdates")}>Update all {all.updates}</PillButton>}
        <PillButton onClick={ipc.checkForUpdates}>{all.checking ? "Checking…" : "Check for updates"}</PillButton>
        <PillButton onClick={() => ipc.setAutoCheck(!all.autoCheck)}>Check daily: {all.autoCheck ? "on" : "off"}</PillButton>
        <PillButton onClick={() => ipc.setFullscreen(!all.fullscreen)}>
          Play fullscreen: {all.fullscreen ? "on" : "off"}
        </PillButton>
          </>
        }
        rows={items.map((e) => (
          <Row key={e.id} emulator={e} current={e === current} onSelect={() => setId(e.id)} />
        ))}
        selected={current?.id ?? ""}
        onClose={onClose}
      >
        {current && <Details key={current.id} emulator={current} act={act} />}
      </SplitPage>
      {question}
    </>
  );
}

function Row({ emulator, current, onSelect }: { emulator: EmulatorView; current: boolean; onSelect: () => void }) {
  return (
    <SplitRow current={current} onSelect={onSelect}>
      <EmulatorIcon emulator={emulator} className="size-34" />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-medium leading-tight font-semibold">{emulator.name}</span>
        <span className="mt-2 block truncate text-small text-dim">{emulator.consoles}</span>
      </span>
      <span className="tabular w-118 truncate text-right text-small text-dim">{emulator.installedVersion}</span>
      <span className="w-128">
        <EmulatorState emulator={emulator} />
        {emulator.progress !== null && <ProgressLine value={emulator.progress} className="mt-5" />}
      </span>
    </SplitRow>
  );
}

function Details(props: { emulator: EmulatorView; act: (wish: Wish, id: string, source?: Source | null) => void }) {
  const { emulator: e, act } = props;
  const [chosen, setChosen] = useState<Source | null>(null);
  const choices = !e.installed && !e.busy ? e.sources : [];
  const facts: [string, string][] = [
    ["Plays", e.consoles],
    ["Installed", e.installedVersion || "No"],
    ["Latest", e.latestVersion || "Not checked"],
    ["Source", e.source],
    ["Firmware", e.firmwareStatus],
  ];
  return (
    <div className="flex flex-col gap-16 pt-6 pb-24">
      <div className="flex items-center gap-14">
        <EmulatorIcon emulator={e} className="size-52" />
        <div className="min-w-0">
          <h2 className="truncate font-display text-title leading-tight font-bold">{e.name}</h2>
          <div className="mt-5">
            <EmulatorState emulator={e} />
          </div>
        </div>
      </div>

      {e.detail && <p className={`tabular whitespace-pre-line ${e.status === "failed" ? "text-bad" : "text-mid"}`}>{e.detail}</p>}
      {e.progress !== null && <ProgressLine value={e.progress} />}

      <div data-row className="flex flex-wrap gap-8">
        {e.canCancel && <PillButton onClick={() => ipc.cancelEmulator(e.id)}>Cancel</PillButton>}
        {e.status === "failed" && (
          <PillButton primary onClick={() => ipc.retryEmulator(e.id)}>
            Retry
          </PillButton>
        )}
        {e.status === "missing" && (
          <PillButton primary onClick={() => act("install", e.id, chosen)}>
            Install
          </PillButton>
        )}
        {e.status === "updateAvailable" && (
          <PillButton primary onClick={() => act("update", e.id)}>
            Update
          </PillButton>
        )}
        {e.installed && !e.busy && <PillButton onClick={() => ipc.openEmulator(e.id)}>Open {e.name}</PillButton>}
        <PillButton onClick={() => ipc.openEmulatorWebsite(e.id).catch(complain)}>Website</PillButton>
        {e.canUninstall && !e.busy && <PillButton onClick={() => act("uninstall", e.id)}>Uninstall</PillButton>}
      </div>

      <Facts facts={facts} />

      <Section title="Install from">
        {choices.map((s) => (
          <Line
            key={s.source}
            text={s.label}
            note={s.package}
            state={(chosen ?? choices[0]?.source) === s.source && <Icon name="check" className="size-15 text-accent" />}
            onClick={() => setChosen(s.source)}
          />
        ))}
      </Section>
      <Section title="Firmware">
        {e.firmware.map((f, i) => (
          <Line
            key={f.name}
            text={f.name}
            note={f.help}
            state={f.present ? "Found" : f.canImport ? "Import…" : f.required ? "Needed" : "Optional"}
            onClick={() => f.canImport && !e.busy && ipc.importFirmware(e.id, i)}
          />
        ))}
      </Section>
      <Section title="Files">
        {e.folders.map((f, i) => (
          <Line
            key={f.label + f.note}
            text={f.label}
            note={f.note}
            state={f.fixed && "Open"}
            onClick={() => f.fixed && ipc.openEmulatorFolder(e.id, i).catch(complain)}
          />
        ))}
      </Section>

      <p className="text-small leading-[1.5] whitespace-pre-line text-dim">
        {[e.limitations, e.evidence].filter(Boolean).join("\n\n")}
      </p>
    </div>
  );
}
