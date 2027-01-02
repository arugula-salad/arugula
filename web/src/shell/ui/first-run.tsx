// First run v2 (Arugula #2448) on the daemon's own page: while the switch is
// on (`firstRunV2`, shared/first-run.ts), the first-start home (where today's
// run shows Your work, `firstStartHome`) is this screen, in the whole window:
// no rail, no sidebar, nowhere else to go. It's the first screen before
// there's an account, so only the daemon's page (`frame` "own") draws it, not
// a machine's page in the app's frame. While the switch is off, nothing here
// is drawn and today's run is as it was.
//
// Its first step is the account, made in the app (Arugula #2449): Continue
// with GitHub starts this machine's join, as Getting started's Sign in does,
// and hands its link to the app, which signs in in a sheet over this window
// (macOS) or a window of its own (crates/desktop/src/signin_window.rs).
// There, GitHub's sign-in makes the account if it's new, the machine is
// added, and the app is signed in; the sheet closes and this window goes
// on to the platform page, whose full-window chief of staff (#2451) gates
// on the same `firstRunV2()`.

import { useEffect, useState } from "preact/hooks";
import { EmptyState } from "../../shared/ui/block-states";
import { firstRunV2 } from "../../shared/first-run";
import { tauriInvoke } from "../../shared/desktop";
import { opPath } from "../ops";
import type { Client } from "../client";
import type { Frame } from "./app";
import { firstStartHome } from "./conversations";

/** Arugula cloud, when the daemon names no other. */
const CONTROL = "https://control.arugula.io";

/** Whether this page shows the new first run now: the switch is on, this is
 * the daemon's own page, and the machine is at its first-start home. */
export function firstRunV2Home(client: Client, frame: Frame): boolean {
  return firstRunV2() && frame === "own" && firstStartHome(client);
}

type Control = { url?: string; joined?: string; pending?: { approve: string }; error?: string };

async function control(): Promise<Control | null> {
  const r = await fetch(`${opPath("setup.get")}?part=control`).catch(() => null);
  return r?.ok ? (((await r.json().catch(() => null)) as { control?: Control } | null)?.control ?? null) : null;
}

/** What the app's sign-in window opens for: this machine's join link, or
 * its control once it's in. */
async function signInAt(): Promise<string> {
  const c = await control();
  if (c?.joined) return new URL(c.joined).origin;
  const r: Control = await fetch(opPath("setup.control"), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ url: c?.url || CONTROL }),
  })
    .then((r) => r.json())
    .catch((e) => ({ error: String(e) }));
  const link = r.pending?.approve ?? c?.pending?.approve;
  if (!link) throw new Error(r.error ?? "Arugula cloud didn't answer. Try again in a moment.");
  return link;
}

/** Continue with GitHub: the app's sign-in window, for this machine. */
async function continueWithGitHub() {
  const invoke = tauriInvoke();
  if (!invoke) throw new Error("Sign in from the Arugula app.");
  await invoke("first_run_signin", { url: await signInAt() });
}

/** The new first run's screen: make the account, in the app. */
export function FirstRunV2() {
  const [at, setAt] = useState<{ busy?: boolean; opened?: boolean; finishing?: boolean; error?: string }>({});
  // The app's sign-in is in, and it waits for this machine's join to land
  // before the window goes on (crates/desktop/src/signin_window.rs, Arugula #2450).
  useEffect(() => {
    const finishing = () => setAt({ busy: true, finishing: true });
    window.addEventListener("arugula:signin-finishing", finishing);
    return () => window.removeEventListener("arugula:signin-finishing", finishing);
  }, []);
  const go = () => {
    setAt({ busy: true });
    continueWithGitHub().then(
      () => setAt({ opened: true }),
      (e: unknown) => setAt({ error: e instanceof Error ? e.message : String(e) }),
    );
  };
  return (
    // `.empty`: the whole window, centred, with nothing around it.
    <main class="empty" data-first-run-v2>
      <EmptyState
        where="page"
        title="Welcome to Arugula"
        why={
          at.finishing
            ? "Finishing sign-in…"
            : at.opened
            ? "Sign in with GitHub where it opened. It closes by itself when you're in."
            : "Continue with GitHub to make your account, or to sign in if you have one."
        }
        action={
          <button class="primary" data-first-run-github data-first-run-finishing={at.finishing ? "" : undefined} disabled={at.busy} onClick={go}>
            {at.opened ? "Open it again" : "Continue with GitHub"}
          </button>
        }
      >
        {at.error ? (
          <p class="control-error" data-first-run-error>
            {at.error}
          </p>
        ) : null}
      </EmptyState>
    </main>
  );
}
