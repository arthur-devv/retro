import { useEffect, useRef, useState, type ReactNode } from "react";
import type { EmulatorView, Plan, Report } from "./bindings";
import { PillButton, Sheet } from "./controls";
import * as ipc from "./ipc";
import { useKeys } from "./keys";
import { EmulatorState, ProgressLine } from "./marks";
import { useGlide } from "./scroll";
import { dismissProblem, dismissToast, toast, useGame, useRift } from "./store";

export function Toast() {
  const toast = useRift((s) => s.toast);
  useEffect(() => {
    if (!toast) return;
    // Long enough to read: a launch problem can be two sentences.
    const timer = setTimeout(dismissToast, 2000 + toast.text.length * 40);
    return () => clearTimeout(timer);
  }, [toast]);
  if (!toast) return null;
  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-20 z-60 flex justify-center px-12">
      <div
        key={toast.id}
        role="status"
        className="max-w-720 animate-pop rounded-[calc(var(--spacing)*17)] bg-surface-up px-15 py-9 text-center text-small whitespace-pre-line shadow-[0_6px_20px_#0009]"
      >
        {toast.text}
      </div>
    </div>
  );
}

/** What a game needs before it can start, and a way to get it. */
export function LaunchProblem({ onEmulators }: { onEmulators: (id: string) => void }) {
  const problem = useRift((s) => s.problem);
  const game = useGame(problem?.game ?? null);
  const emulator = useRift((s) => s.emulators.items.find((e) => e.id === problem?.emulator));
  if (problem?.report) return <Failure title={game?.title} message={problem.problem.message} report={problem.report} />;
  if (!problem || !game || !emulator) return null;
  const { kind, message } = problem.problem;
  const again = (anyway: boolean) => {
    dismissProblem();
    ipc.launch(game.id, problem.option, anyway);
  };
  const later = <PillButton onClick={dismissProblem}>Not now</PillButton>;
  const more = (
    <PillButton
      onClick={() => {
        dismissProblem();
        onEmulators(emulator.id);
      }}
    >
      Open Emulators
    </PillButton>
  );
  const anyway = <PillButton onClick={() => again(true)}>Play anyway</PillButton>;

  switch (kind) {
    case "failed":
      return null; // said in a toast
    case "notInstalled":
      return <InstallPrompt game={game.title} emulator={emulator} more={more} onPlay={() => again(false)} />;
    case "missingFirmware":
      return (
        <Problem title={`${emulator.name} needs firmware`} actions={<>{more}{anyway}{later}</>}>
          {message} Rift cannot download them. Import your own copy under Emulators.
        </Problem>
      );
    case "savesNotBackedUp":
      return (
        <Problem title="Your saves are not backed up" actions={<>{later}{anyway}</>}>
          {message} You can play without a new backup.
        </Problem>
      );
    case "missingLicence":
      return (
        <Problem
          title={`${game.title} needs its licence`}
          actions={
            <>
              <PillButton onClick={() => ipc.openEmulator(emulator.id)}>Open {emulator.name}</PillButton>
              {anyway}
              {later}
            </>
          }
        >
          {message}
        </Problem>
      );
    case "needsInstall":
      return (
        <Problem
          title={`${game.title} has to be installed first`}
          actions={
            <>
              <PillButton primary onClick={() => ipc.installPackage(game.id)}>
                {emulator.installsPackages ? "Install in" : "Open"} {emulator.name}
              </PillButton>
              <PillButton onClick={() => again(false)}>Play</PillButton>
              {later}
            </>
          }
        >
          {message}
        </Problem>
      );
  }
}

/** What a program said before it failed. Nothing of it is kept or sent. */
function Failure({ title, message, report }: { title?: string; message: string; report: Report }) {
  const view = useRef<HTMLDivElement>(null);
  const glide = useGlide(view, () => 60);
  // The reason is most often in the last lines.
  useEffect(() => glide.jump(1e9), [glide, report]);
  useKeys(({ key }) => {
    const page = (view.current?.clientHeight ?? 0) * 0.85;
    const step = { ArrowUp: -60, ArrowDown: 60, PageUp: -page, PageDown: page }[key];
    if (step) glide.to(glide.target() + step);
    return !!step;
  });
  const copy = () => {
    const details = [title, message, `Command: ${report.command}`, `Output:\n${report.output || "none"}`];
    ipc
      .copyText(details.filter(Boolean).join("\n\n"))
      .then(() => toast("Copied. It can contain the names of your folders, so read it before you share it."))
      .catch(() => toast("Could not copy the details"));
  };
  return (
    <Sheet
      title={title ? `${title} closed with an error` : "Closed with an error"}
      onClose={dismissProblem}
      wide
      actions={
        <>
          <PillButton primary onClick={dismissProblem}>
            Close
          </PillButton>
          <PillButton onClick={copy}>Copy details</PillButton>
        </>
      }
    >
      <p className="whitespace-pre-line text-text">{message}</p>
      <div className="mt-14 mb-6 text-micro font-bold tracking-[0.09em] text-dim uppercase">
        {report.output ? "The end of its output" : "It wrote nothing. This is how it was started"}
      </div>
      <div ref={view} className="max-h-[42vh] overflow-y-auto rounded-button border border-stroke-soft bg-ground-deep px-13 py-10">
        <pre className="font-mono text-micro leading-[1.5] break-words whitespace-pre-wrap select-text">{report.output || report.command}</pre>
      </div>
    </Sheet>
  );
}

function Problem({ title, actions, children }: { title: string; actions: ReactNode; children: ReactNode }) {
  return (
    <Sheet title={title} onClose={dismissProblem} actions={actions}>
      <p className="whitespace-pre-line">{children}</p>
    </Sheet>
  );
}

/** Stays open while the emulator is installed, and then offers the game. */
function InstallPrompt(props: { game: string; emulator: EmulatorView; more: ReactNode; onPlay: () => void }) {
  const { emulator } = props;
  const { id, name, status } = emulator;
  const [plan, setPlan] = useState<Plan | null>(null);
  useEffect(() => {
    let current = true;
    if (status === "missing") ipc.planEmulators("install", id).then((next) => current && setPlan(next));
    return () => {
      current = false;
    };
  }, [id, status]);
  const later = <PillButton onClick={dismissProblem}>Not now</PillButton>;

  if (emulator.installed && !emulator.busy) {
    return (
      <Problem title={`${name} is installed`} actions={<><PillButton primary onClick={props.onPlay}>Play</PillButton>{later}</>}>
        Ready to play.
      </Problem>
    );
  }
  const title = `${name} plays ${props.game}`;
  if (emulator.busy) {
    return (
      <Sheet
        title={title}
        onClose={dismissProblem}
        actions={
          <>
            <PillButton onClick={dismissProblem}>Continue in background</PillButton>
            {emulator.canCancel && <PillButton onClick={() => ipc.cancelEmulator(id)}>Cancel</PillButton>}
          </>
        }
      >
        <p className="tabular">{emulator.detail}</p>
        <div className="mt-14 mb-9">
          <EmulatorState emulator={emulator} />
        </div>
        <ProgressLine value={emulator.progress} />
      </Sheet>
    );
  }
  if (status === "unsupported") {
    return <Problem title={title} actions={<>{props.more}{later}</>}>{emulator.detail}</Problem>;
  }
  const failed = status === "failed";
  return (
    <Problem
      title={title}
      actions={
        <>
          <PillButton primary onClick={() => (failed ? ipc.retryEmulator(id) : plan && ipc.changeEmulators(plan))}>
            {failed ? "Retry" : "Install"}
          </PillButton>
          {props.more}
          {later}
        </>
      }
    >
      {failed ? emulator.detail : `It is not installed yet.\n\n${plan?.body ?? ""}`}
    </Problem>
  );
}

export function StopPrompt({ onClose }: { onClose: () => void }) {
  const running = useRift((s) => s.running);
  const game = useGame(running?.game ?? null);
  useEffect(() => {
    if (!running) onClose();
  }, [running, onClose]);
  if (!running) return null;
  const title = game?.title ?? running.name;
  return (
    <Sheet
      title={running.stopping ? `${title} is still closing` : `Close ${title}?`}
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={onClose}>
            {running.stopping ? "Wait" : "Keep playing"}
          </PillButton>
          <PillButton
            onClick={() => {
              ipc.stop();
              onClose();
            }}
          >
            {running.stopping ? "Force close" : "Close game"}
          </PillButton>
        </>
      }
    >
      {running.stopping
        ? `If ${running.name} has stopped responding, you can force it to close. Anything not saved is lost.`
        : "Save in the game first. Anything not saved may be lost."}
    </Sheet>
  );
}
