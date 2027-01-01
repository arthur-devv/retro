// What a panel needs while it waits for a server: one thing at a time, and
// what went wrong.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Icon } from "./icons";
import { toast } from "./store";

export const INPUT = "h-38 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text placeholder:text-dim focus:border-accent";

/** Runs one thing at a time, and keeps what went wrong to show it. */
export function useWork() {
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => void (here.current = false);
  }, []);
  const run = useCallback(async (name: string, work: () => Promise<unknown>) => {
    setBusy(name);
    setError("");
    try {
      await work();
    } catch (why) {
      // Closed meanwhile, so it is said elsewhere.
      if (here.current) setError(String(why));
      else toast(String(why));
    }
    if (here.current) setBusy("");
  }, []);
  return { busy, error, run, setError };
}

export const Problem = ({ children }: { children: ReactNode }) =>
  children ? (
    <p role="alert" className="mt-12 rounded-button border border-bad/40 bg-bad/10 px-12 py-9 text-small text-bad">
      {children}
    </p>
  ) : null;

export const Busy = ({ children }: { children: ReactNode }) => (
  <p role="status" className="flex items-center gap-10 py-6 text-mid">
    <Icon name="refresh" className="size-17 animate-spin text-accent" />
    {children}
  </p>
);
