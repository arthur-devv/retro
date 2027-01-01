// Your Rift account: the picture in the top bar, signing in, your profile and
// its settings. Nothing else in Rift asks for one.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { asUsername, initials, PROVIDERS, usernameProblem } from "./profile";
import type { Keeping, Profile, Provider, SignInWays } from "./bindings";
import { PillButton, Sheet } from "./controls";
import { day } from "./format";
import { Icon } from "./icons";
import * as ipc from "./ipc";
import { moveFocus } from "./keys";
import { Group, LinkRow, Row } from "./rows";
import { toast, useRift } from "./store";

const INPUT = "h-38 w-full rounded-button border border-stroke bg-surface-soft px-12 text-text placeholder:text-dim focus:border-accent";

/** Runs one thing at a time, and keeps what went wrong to show it. */
function useWork() {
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

const Problem = ({ children }: { children: ReactNode }) =>
  children ? (
    <p role="alert" className="mt-12 rounded-button border border-bad/40 bg-bad/10 px-12 py-9 text-small text-bad">
      {children}
    </p>
  ) : null;

const Busy = ({ children }: { children: ReactNode }) => (
  <p role="status" className="flex items-center gap-10 py-6 text-mid">
    <Icon name="refresh" className="size-17 animate-spin text-accent" />
    {children}
  </p>
);

// ── who someone is ──────────────────────────────────────────────────

/** `className` has the size, also of the letters. */
export function Avatar({ profile, className }: { profile: Profile; className: string }) {
  const [broken, setBroken] = useState("");
  const shown = profile.picture && profile.picture !== broken;
  return (
    <span className={`grid shrink-0 place-items-center overflow-hidden rounded-full bg-linear-to-br from-accent to-purple font-display leading-none font-bold text-ground-deep ${className}`}>
      {shown ? (
        <img src={ipc.picture("avatar", profile.picture)} alt="" draggable={false} onError={() => setBroken(profile.picture)} className="size-full object-cover" />
      ) : (
        initials(profile.displayName)
      )}
    </span>
  );
}

const Official = () => (
  <span className="inline-flex shrink-0 items-center gap-4 rounded-full border border-accent/50 bg-accent/14 px-8 py-2 align-middle text-micro font-bold text-accent">
    <Icon name="verified" className="size-13" />
    Official
  </span>
);

function Who({ profile }: { profile: Profile }) {
  return (
    <div className="min-w-0 flex-1">
      <div className="flex flex-wrap items-center gap-x-10 gap-y-4">
        <span className="min-w-0 truncate font-display text-title leading-tight font-bold text-text">{profile.displayName}</span>
        {profile.official && <Official />}
      </div>
      <div className="mt-3 truncate text-mid">@{profile.username}</div>
      {profile.bio && <p className="mt-8 leading-[1.45] wrap-break-word text-text">{profile.bio}</p>}
      <div className="mt-8 flex items-center gap-6 text-small text-dim">
        <Icon name="calendar" className="size-14" />
        Joined {day(profile.created)}
      </div>
    </div>
  );
}

/** At the right end of the top bar. */
export function AccountButton({ onClick }: { onClick: () => void }) {
  const { stage, profile } = useRift((s) => s.account);
  const label = profile ? profile.displayName : stage === "new" ? "Finish your profile" : stage === "loading" ? "Your account" : "Sign in";
  return (
    <button
      aria-label={label}
      onClick={onClick}
      className={`group relative grid size-38 shrink-0 place-items-center rounded-full border transition duration-150 active:scale-94 ${
        profile ? "border-stroke hover:border-accent" : "border-stroke bg-surface-soft text-mid hover:bg-surface-press hover:text-text"
      }`}
    >
      {profile ? <Avatar profile={profile} className="size-32 text-body" /> : <Icon name="person" className="size-18" />}
      {stage === "new" && <i className="absolute top-0 right-0 size-9 rounded-full border-2 border-surface bg-gold" />}
      <span className="pointer-events-none absolute top-[calc(100%+var(--spacing)*8)] right-0 z-40 max-w-240 truncate rounded-[calc(var(--spacing)*8)] bg-surface-up px-9 py-5 text-small whitespace-nowrap text-text opacity-0 transition-opacity group-hover:opacity-100 group-hover:delay-450">
        {label}
      </span>
    </button>
  );
}

// ── signing in ──────────────────────────────────────────────────────

const LOGOS: Record<Provider, ReactNode> = {
  google: (
    <>
      <path fill="#4285f4" d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92a5.06 5.06 0 0 1-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z" />
      <path fill="#34a853" d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z" />
      <path fill="#fbbc05" d="M5.84 14.09a6.6 6.6 0 0 1 0-4.18V7.07H2.18a11 11 0 0 0 0 9.86z" />
      <path fill="#ea4335" d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z" />
    </>
  ),
  github: (
    <path
      fill="currentColor"
      d="M12 .5C5.37.5 0 5.78 0 12.292c0 5.211 3.438 9.63 8.205 11.188.6.111.82-.254.82-.567 0-.28-.01-1.022-.015-2.005-3.338.711-4.042-1.582-4.042-1.582-.546-1.361-1.335-1.725-1.335-1.725-1.087-.731.084-.716.084-.716 1.205.082 1.838 1.215 1.838 1.215 1.07 1.803 2.809 1.282 3.495.981.108-.763.417-1.282.76-1.577-2.665-.295-5.466-1.309-5.466-5.827 0-1.287.465-2.339 1.235-3.164-.135-.298-.54-1.497.105-3.121 0 0 1.005-.316 3.3 1.209.96-.262 1.98-.392 3-.398 1.02.006 2.04.136 3 .398 2.28-1.525 3.285-1.209 3.285-1.209.645 1.624.24 2.823.12 3.121.765.825 1.23 1.877 1.23 3.164 0 4.53-2.805 5.527-5.475 5.817.42.354.81 1.077.81 2.182 0 1.578-.015 2.846-.015 3.229 0 .309.21.678.825.56C20.565 21.917 24 17.495 24 12.292 24 5.78 18.627.5 12 .5z"
    />
  ),
};

function WayButton({ provider, onClick }: { provider: Provider; onClick: () => void }) {
  return (
    <button
      type="button"
      data-nav
      onClick={onClick}
      className="flex h-44 w-full items-center justify-center gap-11 rounded-button border border-stroke bg-surface-soft text-medium font-semibold text-text transition duration-150 hover:border-accent hover:bg-surface-up focus:border-accent active:scale-98"
    >
      <svg viewBox="0 0 24 24" className="size-18" aria-hidden>
        {LOGOS[provider]}
      </svg>
      Continue with {PROVIDERS[provider]}
    </button>
  );
}

/** From choosing how to sign in to having a profile. */
export function SignInSheet({ onClose }: { onClose: () => void }) {
  const account = useRift((s) => s.account);
  const [ways, setWays] = useState<SignInWays | null>(null);
  const [email, setEmail] = useState("");
  /** A code was sent to it. */
  const [sent, setSent] = useState("");
  /** You had no profile when this was open. */
  const [fresh, setFresh] = useState(false);
  const { busy, error, run, setError } = useWork();

  const look = useCallback(() => void run("ways", async () => setWays(await ipc.signInWays())), [run]);
  useEffect(look, [look]);
  // Until now there was only "Not now" to select.
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => void (ways && moveFocus(list.current, 1)), [ways]);

  // Someone who was here before is done as soon as their profile is there.
  const { stage, profile } = account;
  useEffect(() => {
    if (stage === "new") setFresh(true);
    if (stage !== "in" || fresh) return;
    toast(`Welcome back, ${profile!.displayName}`);
    onClose();
  }, [stage, fresh, profile, onClose]);

  const close = () => {
    if (stage === "waiting") void ipc.cancelSignIn();
    onClose();
  };

  if (fresh && profile) return <Made profile={profile} onClose={onClose} />;
  if (stage === "new") {
    return (
      <ProfileSheet title="Choose your username" onClose={onClose} action="Create profile">
        <p>You are signed in{account.email && ` as ${account.email}`}. This is how others will see you. Your email address is never shown.</p>
      </ProfileSheet>
    );
  }
  if (stage === "loading") {
    return (
      <Sheet title="Signing in" onClose={onClose} actions={<LoadingActions onClose={onClose} />}>
        {account.problem ? <Problem>{account.problem}</Problem> : <Busy>Getting your profile…</Busy>}
      </Sheet>
    );
  }
  if (stage === "waiting") {
    return (
      <Sheet
        title="Continue in your browser"
        onClose={close}
        actions={
          <>
            <PillButton onClick={() => void ipc.cancelSignIn()}>Cancel</PillButton>
            <PillButton onClick={() => ipc.copyText(account.page).then(() => toast("Copied. Open it in a browser on this computer."), (why) => toast(String(why)))}>
              Copy the address
            </PillButton>
          </>
        }
      >
        <Busy>Waiting for you to sign in…</Busy>
        <p className="mt-6">Rift goes on by itself when you are done. If no browser opened, copy the address and open it yourself.</p>
      </Sheet>
    );
  }
  if (sent) return <CodeSheet email={sent} onBack={() => setSent("")} onClose={onClose} />;

  const send = () =>
    run("email", async () => {
      await ipc.sendSignInCode(email);
      setSent(email.trim());
    });
  const nothing = ways && !ways.google && !ways.github && !ways.email;
  return (
    <Sheet title="Sign in to Rift" onClose={close} actions={<PillButton onClick={close}>Not now</PillButton>}>
      <p>
        An account gives you a public profile, and later a place for your ratings and reviews. Rift works the same without one. If
        you have no account yet, this makes one.
      </p>
      {ways && (
        <div ref={list} className="mt-18 flex flex-col gap-10">
          {(["google", "github"] as const)
            .filter((provider) => ways[provider])
            .map((provider) => (
              <WayButton key={provider} provider={provider} onClick={() => void run("browser", () => ipc.signIn(provider))} />
            ))}
          {ways.email && (
            <>
              {(ways.google || ways.github) && (
                <div className="my-2 flex items-center gap-12 text-small text-dim before:h-1 before:flex-1 before:bg-stroke-soft after:h-1 after:flex-1 after:bg-stroke-soft">
                  or with your email address
                </div>
              )}
              <div className="flex items-center gap-9">
                <input
                  data-nav
                  aria-label="Email address"
                  placeholder="you@example.com"
                  inputMode="email"
                  autoComplete="email"
                  spellCheck={false}
                  maxLength={254}
                  value={email}
                  onChange={(event) => (setEmail(event.target.value), setError(""))}
                  onKeyDown={(event) => event.key === "Enter" && email && !busy && void send()}
                  className={INPUT}
                />
                <PillButton primary={!!email} disabled={!email || !!busy} onClick={() => void send()}>
                  {busy === "email" ? "Sending…" : "Send a code"}
                </PillButton>
              </div>
              <p className="text-small text-dim">No password needed. Rift sends you a code to type here.</p>
            </>
          )}
        </div>
      )}
      {nothing && <p className="mt-12 text-gold">Signing in is switched off for now.</p>}
      {busy === "ways" && <Busy>Looking how you can sign in…</Busy>}
      <Problem>{error}</Problem>
      {error && !ways && (
        <div className="mt-12">
          <PillButton onClick={look}>Try again</PillButton>
        </div>
      )}
    </Sheet>
  );
}

function CodeSheet({ email, onBack, onClose }: { email: string; onBack: () => void; onClose: () => void }) {
  const [code, setCode] = useState("");
  // The server sends one a minute.
  const [wait, setWait] = useState(60);
  const { busy, error, run, setError } = useWork();
  useEffect(() => {
    if (!wait) return;
    const timer = setTimeout(() => setWait(wait - 1), 1000);
    return () => clearTimeout(timer);
  }, [wait]);
  const ready = code.length >= 6 && !busy;
  const enter = () => void run("code", () => ipc.enterSignInCode(email, code));
  const again = () =>
    void run("again", async () => {
      await ipc.sendSignInCode(email);
      setWait(60);
      toast(`A new code is on its way to ${email}`);
    });
  return (
    <Sheet
      title="Enter your code"
      onClose={onClose}
      actions={
        <>
          <PillButton primary disabled={!ready} onClick={enter}>
            {busy === "code" ? "Signing in…" : "Sign in"}
          </PillButton>
          <PillButton disabled={wait > 0 || !!busy} onClick={again}>
            {busy === "again" ? "Sending…" : wait ? `Send again in ${wait} s` : "Send again"}
          </PillButton>
          <PillButton disabled={!!busy} onClick={onBack}>
            Other address
          </PillButton>
        </>
      }
    >
      <p>
        A code is on its way to <b className="text-text">{email}</b>. It can take a minute, and may be in your spam folder.
      </p>
      <input
        data-nav
        aria-label="Code from the email"
        placeholder="12345678"
        inputMode="numeric"
        autoComplete="one-time-code"
        maxLength={12}
        value={code}
        onChange={(event) => (setCode(event.target.value.replace(/\D/g, "").slice(0, 10)), setError(""))}
        onKeyDown={(event) => event.key === "Enter" && ready && enter()}
        className={`${INPUT} tabular mt-16 text-center text-large! tracking-[0.3em]`}
      />
      <Problem>{error}</Problem>
    </Sheet>
  );
}

/** When you are signed in but your profile did not come. */
function LoadingActions({ onClose }: { onClose?: () => void }) {
  const problem = useRift((s) => s.account.problem);
  const { busy, run } = useWork();
  return (
    <>
      {problem && (
        <PillButton primary disabled={!!busy} onClick={() => void run("reload", ipc.reloadAccount)}>
          {busy === "reload" ? "Trying…" : "Try again"}
        </PillButton>
      )}
      <PillButton disabled={!!busy} onClick={() => void run("out", ipc.signOut)}>
        {busy === "out" ? "Signing out…" : "Sign out"}
      </PillButton>
      {onClose && <PillButton onClick={onClose}>Close</PillButton>}
    </>
  );
}

function Made({ profile, onClose }: { profile: Profile; onClose: () => void }) {
  const { busy, error, run } = useWork();
  return (
    <Sheet
      title="You are all set"
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={onClose}>
            Done
          </PillButton>
          <PillButton disabled={!!busy} onClick={() => void run("picture", ipc.chooseProfilePicture)}>
            {busy ? "Adding…" : profile.picture ? "Change the picture…" : "Add a picture…"}
          </PillButton>
        </>
      }
    >
      <div className="flex items-center gap-18">
        <Avatar profile={profile} className="size-76 text-title" />
        <Who profile={profile} />
      </div>
      <p className="mt-16">You find your account at the top right, and in the settings.</p>
      <Problem>{error}</Problem>
    </Sheet>
  );
}

// ── the profile ─────────────────────────────────────────────────────

type NameState = "" | "checking" | "free" | "taken" | "reserved" | "invalid";

/** Whether a username can be had, asked when you stop typing. */
function useNameState(name: string, own: string): NameState {
  const [known, setKnown] = useState<{ name: string; state: NameState }>({ name: "", state: "" });
  const ask = name !== own && !usernameProblem(name);
  useEffect(() => {
    if (!ask) return;
    let current = true;
    const timer = setTimeout(() => {
      ipc.usernameState(name).then(
        (state) => current && setKnown({ name, state }),
        // Saving says what is wrong.
        () => current && setKnown({ name, state: "" }),
      );
    }, 400);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [name, ask]);
  if (!ask) return "";
  return known.name === name ? known.state : "checking";
}

function Field({ label, note, tone = "text-dim", children }: { label: string; note: ReactNode; tone?: string; children: ReactNode }) {
  return (
    <label className="mt-14 block">
      <span className="mb-6 block text-small font-semibold text-text">{label}</span>
      {children}
      <span aria-live="polite" className={`mt-5 block text-small ${tone}`}>
        {note}
      </span>
    </label>
  );
}

function ProfileSheet(props: { title: string; action: string; onClose: () => void; onSaved?: () => void; children?: ReactNode }) {
  const profile = useRift((s) => s.account.profile);
  const [username, setUsername] = useState(profile?.username ?? "");
  const [name, setName] = useState(profile?.displayName ?? "");
  const [bio, setBio] = useState(profile?.bio ?? "");
  const { busy, error, run, setError } = useWork();
  const state = useNameState(username, profile?.username ?? "");
  const problem = username ? usernameProblem(username) : "";
  const taken = { taken: "This is taken, or looks like a name that is.", reserved: "This is reserved for Rift.", invalid: "This cannot be a username." };
  const wrong = problem || (state in taken ? taken[state as keyof typeof taken] : "");
  const changed = !profile || username !== profile.username || name.trim() !== profile.displayName || bio.trim() !== profile.bio;
  const ready = !!username && !wrong && state !== "checking" && changed && !busy;
  const save = () =>
    run("save", async () => {
      await ipc.saveProfile(username, name.trim() || username, bio);
      props.onSaved?.();
    });
  const enter = (event: React.KeyboardEvent) => event.key === "Enter" && ready && void save();
  return (
    <Sheet
      title={props.title}
      onClose={props.onClose}
      actions={
        <>
          <PillButton primary disabled={!ready} onClick={() => void save()}>
            {busy ? "Saving…" : props.action}
          </PillButton>
          <PillButton onClick={props.onClose}>{profile ? "Cancel" : "Later"}</PillButton>
        </>
      }
    >
      {props.children}
      <Field
        label="Username"
        tone={wrong ? "text-bad" : state === "free" ? "text-good" : undefined}
        note={wrong || (state === "checking" ? "Looking if it is free…" : state === "free" ? `@${username} is free` : "3 to 20 letters, digits and underscores. Everyone has their own.")}
      >
        <input
          data-nav
          aria-label="Username"
          autoComplete="off"
          spellCheck={false}
          maxLength={20}
          value={username}
          onChange={(event) => (setUsername(asUsername(event.target.value)), setError(""))}
          onKeyDown={enter}
          className={INPUT}
        />
      </Field>
      <Field label="Display name" note="Shown in large letters. Your username, if you leave it empty.">
        <input
          data-nav
          aria-label="Display name"
          autoComplete="off"
          maxLength={40}
          value={name}
          placeholder={username}
          onChange={(event) => (setName(event.target.value), setError(""))}
          onKeyDown={enter}
          className={INPUT}
        />
      </Field>
      <Field label="About you" note={`If you like. ${bio.length} of 200 characters.`}>
        <input
          data-nav
          aria-label="About you"
          autoComplete="off"
          maxLength={200}
          value={bio}
          onChange={(event) => (setBio(event.target.value), setError(""))}
          onKeyDown={enter}
          className={INPUT}
        />
      </Field>
      <Problem>{error}</Problem>
    </Sheet>
  );
}

/** Someone as everyone sees them, also without an account. */
export function PublicProfile({ username, onClose }: { username: string; onClose: () => void }) {
  const [profile, setProfile] = useState<Profile | null | undefined>();
  const { busy, error, run } = useWork();
  const load = useCallback(() => void run("load", async () => setProfile(await ipc.findProfile(username))), [run, username]);
  useEffect(load, [load]);
  return (
    <Sheet
      wide
      title="Public profile"
      onClose={onClose}
      actions={
        <>
          {error && <PillButton primary onClick={load}>Try again</PillButton>}
          <PillButton onClick={onClose}>Close</PillButton>
        </>
      }
    >
      {busy && <Busy>Getting the profile…</Busy>}
      <Problem>{error}</Problem>
      {profile === null && <p>Nobody has the username @{username}.</p>}
      {profile && (
        <>
          <div className="flex items-start gap-20 rounded-panel bg-linear-to-br from-accent/14 to-purple/16 p-20">
            <Avatar profile={profile} className="size-92 text-title" />
            <Who profile={profile} />
          </div>
          <h3 className="mt-20 mb-8 text-micro font-bold tracking-[0.1em] text-dim uppercase">Ratings and reviews</h3>
          <p className="rounded-panel border border-dashed border-stroke px-18 py-20 text-center text-dim">
            No published reviews yet. They will be here once Rift can share them.
          </p>
        </>
      )}
    </Sheet>
  );
}

// ── in the settings ─────────────────────────────────────────────────

const KEPT: Record<Keeping, string> = {
  system: "Your sign-in is kept in the password store of this computer, and renewed by itself.",
  file: "This computer has no password store that answers, so your sign-in is in a file only you can read. It is renewed by itself.",
  memory: "Rift could not save your sign-in. You are signed out when you close it.",
};

export function AccountPane() {
  const { stage, problem } = useRift((s) => s.account);
  const [signing, setSigning] = useState(false);
  const close = useCallback(() => setSigning(false), []);
  // What you changed on another computer.
  useEffect(() => void ipc.reloadAccount().catch(() => {}), []);
  return (
    <>
      {stage === "off" && (
        <Banner title="Accounts are not set up in this version" text="Everything else in Rift works as always. Accounts come with a later release." />
      )}
      {(stage === "out" || stage === "waiting") && (
        <Banner title="You are not signed in" text="Rift needs no account to find, install and play games. With one you have a public profile, and later a place for your ratings and reviews.">
          <PillButton primary onClick={() => setSigning(true)}>
            Sign in or register
          </PillButton>
        </Banner>
      )}
      {stage === "loading" && (
        <Banner title={problem ? "Your profile did not load" : "Getting your profile…"} text={problem || "This takes a moment."}>
          <LoadingActions />
        </Banner>
      )}
      {stage === "new" && (
        <Banner title="One step left" text="You are signed in, but have no username yet.">
          <PillButton primary onClick={() => setSigning(true)}>
            Choose a username
          </PillButton>
        </Banner>
      )}
      {stage === "in" && <YourProfile />}
      {(stage === "in" || stage === "new") && <SignedIn />}
      {signing && <SignInSheet onClose={close} />}
    </>
  );
}

function Banner({ title, text, children }: { title: string; text: string; children?: ReactNode }) {
  return (
    <div className="flex items-start gap-20 rounded-panel border border-stroke-soft bg-linear-to-br from-accent/14 via-surface to-purple/16 px-24 py-22">
      <span className="grid size-64 shrink-0 place-items-center rounded-full bg-linear-to-br from-accent to-purple text-ground-deep">
        <Icon name="person" className="size-34" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="font-display text-large leading-tight font-bold">{title}</div>
        <p className="mt-6 leading-[1.5] text-mid">{text}</p>
        {children && (
          <div data-row className="mt-14 flex flex-wrap gap-8">
            {children}
          </div>
        )}
      </div>
    </div>
  );
}

function YourProfile() {
  const { profile, problem } = useRift((s) => s.account);
  const [sheet, setSheet] = useState<"" | "edit" | "public">("");
  const { busy, error, run } = useWork();
  const close = useCallback(() => setSheet(""), []);
  if (!profile) return null;
  return (
    <>
      <div className="rounded-panel border border-stroke-soft bg-linear-to-br from-accent/14 via-surface to-purple/16 px-24 py-22">
        <div className="flex items-start gap-20">
          <Avatar profile={profile} className="size-92 text-title" />
          <Who profile={profile} />
        </div>
        <div data-row className="mt-16 flex flex-wrap gap-8">
          <PillButton primary onClick={() => setSheet("edit")}>
            Edit profile
          </PillButton>
          <PillButton
            disabled={!!busy}
            onClick={() => void run("picture", async () => (await ipc.chooseProfilePicture()) && toast("This is your picture now"))}
          >
            {busy === "picture" ? "Uploading…" : profile.picture ? "Change picture…" : "Add a picture…"}
          </PillButton>
          {profile.picture && (
            <PillButton disabled={!!busy} onClick={() => void run("remove", ipc.removeProfilePicture)}>
              {busy === "remove" ? "Removing…" : "Remove picture"}
            </PillButton>
          )}
        </div>
        <Problem>{error}</Problem>
      </div>
      <Group title="Profile">
        {problem && (
          <Row title="This may not be up to date" note={problem}>
            <PillButton disabled={!!busy} onClick={() => void run("reload", ipc.reloadAccount)}>
              {busy === "reload" ? "Trying…" : "Try again"}
            </PillButton>
          </Row>
        )}
        <LinkRow title="View public profile" note="What everyone sees: your name, picture, text and when you joined." onClick={() => setSheet("public")} />
      </Group>
      {sheet === "edit" && (
        <ProfileSheet
          title="Edit profile"
          action="Save"
          onClose={close}
          onSaved={() => {
            toast("Profile saved");
            close();
          }}
        />
      )}
      {sheet === "public" && <PublicProfile username={profile.username} onClose={close} />}
    </>
  );
}

function SignedIn() {
  const { email, provider, keeping } = useRift((s) => s.account);
  const [deleting, setDeleting] = useState(false);
  const { busy, run } = useWork();
  const close = useCallback(() => setDeleting(false), []);
  return (
    <>
      <Group title="Signing in">
        <Row title={email || "No email address"} note={`Only you see this. Signed in ${provider === "email" ? "by email" : `with ${PROVIDERS[provider] ?? "your account"}`}.`} />
        <Row title="On this computer" note={KEPT[keeping]}>
          <PillButton disabled={!!busy} onClick={() => void run("out", async () => (await ipc.signOut(), toast("You are signed out")))}>
            {busy ? "Signing out…" : "Sign out"}
          </PillButton>
        </Row>
      </Group>
      <Group title="Leaving">
        <Row title="Delete account" note="Removes your profile, picture and sign-in from Rift’s server for good. Your games, saves and progress stay on this computer.">
          <PillButton onClick={() => setDeleting(true)}>Delete account…</PillButton>
        </Row>
      </Group>
      {deleting && <DeleteSheet onClose={close} />}
    </>
  );
}

function DeleteSheet({ onClose }: { onClose: () => void }) {
  const username = useRift((s) => s.account.profile?.username ?? "");
  // It is gone from the store before this closes.
  const [name] = useState(username);
  const [typed, setTyped] = useState("");
  const { busy, error, run, setError } = useWork();
  const sure = typed.trim().replace(/^@/, "") === name && !busy;
  const go = () =>
    void run("delete", async () => {
      await ipc.deleteAccount(name);
      toast("Your account was deleted");
      onClose();
    });
  return (
    <Sheet
      title="Delete your account?"
      onClose={onClose}
      actions={
        <>
          <PillButton primary onClick={onClose}>
            Keep it
          </PillButton>
          <PillButton disabled={!sure} onClick={go}>
            {busy ? "Deleting…" : "Delete for good"}
          </PillButton>
        </>
      }
    >
      <p>
        Your profile, picture and sign-in are removed from Rift’s server. This cannot be undone, and someone else can take your
        username. Your games, saves and progress stay on this computer.
      </p>
      {name && (
        <label className="mt-14 block">
          <span className="mb-6 block text-small">
            Type <b className="text-text">{name}</b> to be sure.
          </span>
          <input
            data-nav
            aria-label={`Type ${name} to be sure`}
            autoComplete="off"
            spellCheck={false}
            maxLength={21}
            value={typed}
            onChange={(event) => (setTyped(event.target.value), setError(""))}
            onKeyDown={(event) => event.key === "Enter" && sure && go()}
            className={INPUT}
          />
        </label>
      )}
      <Problem>{error}</Problem>
    </Sheet>
  );
}
