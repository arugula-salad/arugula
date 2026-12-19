// The phone offer's Sign in (hints/phone, the onboarding prototype's tab
// 4b): the one-click cloud join Getting started does (#2626), in a tab of
// its own where they click Add, and this page carries on by itself: once
// the daemon says joined, a QR code for the app, to open it on the phone.
// Asked for at the machine, it's the owner's yes to typing from the phone:
// once joined to their own account, it turns remote typing on (Arugula
// #2320), which the daemon takes only from someone at the machine, and the
// card says so. A team's machine, or a page that isn't at the machine,
// stays as it was: the phone watches, and the card says how to type.

import { opPath } from "../ops";
import type { Client } from "../client";
import { Modal } from "../../shared/ui/modal";
import { useSubscribe } from "../../shared/ui/hooks";
import { Qr } from "./welcome";
import { refreshControlState } from "./control-state";
import { desktopApp } from "../../shared/desktop";
import { markSeen } from "../../shared/seen";

/** Arugula cloud, and the app a phone opens for it. */
const CONTROL = "https://control.arugula.io";
const APP = "https://app.arugula.io";
const POLL_MS = 2000;

type Step = { at: "signing"; approve?: string; error?: string } | { at: "phone"; url: string; team: boolean; typing: boolean };

let step: Step | null = null;
let polling = 0;
// The top bar's Sign in (Arugula #2076) wants the join, not the phone.
let forPhone = true;
const listeners = new Set<() => void>();
const set = (s: Step | null) => {
  step = s;
  listeners.forEach((fn) => fn());
};
const subscribe = (fn: () => void) => (listeners.add(fn), () => void listeners.delete(fn));

type Control = { url?: string; joined?: string; team?: string; pending?: { approve: string }; error?: string };

async function control(): Promise<Control | null> {
  const r = await fetch(`${opPath("setup.get")}?part=control`).catch(() => null);
  return r?.ok ? (((await r.json().catch(() => null)) as { control?: Control } | null)?.control ?? null) : null;
}

/** Turns typing through Arugula cloud on, as the machine's owner said by
 * asking for the phone here: refused (false) unless this page is at the
 * machine. */
async function typeFromPhone(): Promise<boolean> {
  const r = await fetch(opPath("setup.control"), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ remote_input: true }),
  }).catch(() => null);
  return !!r?.ok;
}

async function joined(c: Control) {
  clearInterval(polling);
  refreshControlState();
  if (!forPhone) return set(null);
  const url = !c.url || c.url === CONTROL ? APP : new URL(c.joined ?? c.url).origin;
  const team = !!c.team;
  const typing = !team && (await typeFromPhone());
  // The phone's QR code, shown: signed in now, phone-joined's toast would
  // only offer it again (Arugula #2403).
  markSeen("phone-joined");
  set({ at: "phone", url, team, typing });
}

/** Sign in: join this machine, in a tab where they click Add. The tab is
 * opened now, in the click, so no popup blocker stops it; the desktop app
 * has none, and opens a window only for a page it's given (its
 * `on_new_window`), so there it opens once the join answers. `phone`: once
 * joined, the phone's QR code; else (the top bar's Sign in) it's done.
 * `signup` (the top bar's Sign up, Arugula #2158): the same join, with
 * `?signup` on the cloud's link, so its page starts with making an
 * account. A query, not the hash: the hash is the join code's alone. */
export async function signInForPhone({ phone = true, signup = false }: { phone?: boolean; signup?: boolean } = {}) {
  clearInterval(polling);
  forPhone = phone;
  const app = !!desktopApp();
  const tab = app ? null : window.open("", "_blank");
  if (tab) tab.opener = null;
  set({ at: "signing" });
  const c = await control();
  if (c?.joined) {
    tab?.close();
    return joined(c);
  }
  const r: Control = await fetch(opPath("setup.control"), {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ url: c?.url || CONTROL }),
  })
    .then((r) => r.json())
    .catch((e) => ({ error: String(e) }));
  const link = r.pending?.approve ?? c?.pending?.approve;
  const approve = link && signup ? signupLink(link) : link;
  if (!approve) {
    tab?.close();
    return set({ at: "signing", error: r.error ?? "Arugula cloud didn't answer. Try again in a moment." });
  }
  if (tab) tab.location.href = approve;
  else if (app) window.open(approve, "_blank", "noopener");
  set({ at: "signing", approve });
  polling = window.setInterval(async () => {
    const now = await control();
    if (now?.joined) joined(now);
  }, POLL_MS);
}

/** The cloud's join link, asking its page for a new account first. */
export function signupLink(approve: string): string {
  try {
    const u = new URL(approve);
    u.search = "signup";
    return u.href;
  } catch {
    return approve;
  }
}

/** The phone's QR code for a machine joined already (hints/phone-joined).
 * Control's page is the app the phone opens; the daemon's own page asks
 * its daemon where it's joined. */
export async function showPhone(client: Client) {
  clearInterval(polling);
  forPhone = true;
  if (client.e2e) return set({ at: "phone", url: location.origin, team: false, typing: false });
  const c = await control();
  if (c?.joined) joined(c);
}

function close() {
  clearInterval(polling);
  set(null);
}

/** Draws the sign-in and the phone's QR code while one is under way. Once,
 * beside the hint toast. */
export function PhoneOfferLayer() {
  useSubscribe(subscribe);
  const s = step;
  if (!s) return null;
  if (s.at === "signing")
    return (
      <Modal title="Signing in" close={close} root={{ "data-phone-signin": "" }} class="phone-offer">
        {s.error ? (
          <p data-phone-error>{s.error}</p>
        ) : (
          <p class="start-dim">
            <span class="start-pulse" /> Finish in your browser. This page carries on by itself.
          </p>
        )}
        {s.approve && (
          <p class="start-dim">
            No tab opened?{" "}
            <a href={s.approve} target="_blank" rel="noreferrer" data-phone-approve>
              Open Arugula cloud
            </a>
          </p>
        )}
      </Modal>
    );
  return (
    <Modal
      title="Open Arugula on your phone"
      close={close}
      root={{ "data-phone-qr": "" }}
      class="phone-offer"
      buttons={
        <button class="primary" onClick={close} data-phone-done>
          Done
        </button>
      }
    >
      <p class="start-dim">
        {s.team ? (
          "Scan this, then sign in with the same account. This pane is there to watch, and your phone tells you when the next one waits."
        ) : s.typing ? (
          <>
            Scan this, then sign in with the same account. This turned on typing from your phone: you can answer this pane's prompt there, and
            your phone tells you when the next one waits. <code>arugulad sharing remote-input off</code> here turns it off.
          </>
        ) : (
          <>
            Scan this, then sign in with the same account. This pane and its prompt are there to watch, and your phone tells you when the next one
            waits. To answer and type from it, turn typing on at the machine: <code>arugulad sharing remote-input on</code>. Settings › Machines shows
            which way it is.
          </>
        )}
      </p>
      <Qr text={s.url} />
      <p class="phone-offer-url">{new URL(s.url).host}</p>
    </Modal>
  );
}
