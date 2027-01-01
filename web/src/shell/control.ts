// The page served by Arugula control (M17): who you are, this browser's
// place in your account, and the daemons you can reach.
//
// Signing in is the whole flow (aru-141, #1004): a signed-in browser
// reaches its machines with machine tokens control signs, and what it
// changes (teams, moves, joins, removals) goes on control's word. A
// passkey confirms what needs one (owners, run grants, deploys). Browsers'
// device keys are gone (#1007).

import { hex, JOIN_SECRET, joinCode, oneClickMac, normalizeCode, splitJoinCode, type Cert } from "./e2e/cert.ts";
import { forgetDeviceKeys, saveWorkerDirectory, type WorkerDaemon } from "./worker-directory.ts";
import { newKeyPair } from "./e2e/noise.ts";
import { controlBlockGrants, controlTokens, gatedTokens, tokenEntry, type BlockGrants, type MachineTokens } from "./e2e/machine-token.ts";
import type { Delegation, DelegationRevoke, HostedProof } from "./e2e/hosted.ts";
import { directUrls } from "../shared/hosted.ts";
import { expiresIn, grantBody, grantRevokeBody, newGrant, newGrantRevoke, passkeyChallenge, type GrantRevoke, type PasskeyAssertion, type ProjectGrant } from "./e2e/run-grant.ts";
import type { E2ETarget } from "./client";
import type { LabsFlags } from "../shared/ui/labs-flags";
import { desktopApp, ownMachine } from "../shared/desktop";
import { platformFetch, refusalOf } from "../shared/maintenance";
import { automated, counting, startCounting, stopCounting, type PageCounts } from "../shared/telemetry";
import type { PushPrefs } from "./push";
import type { PushStanding } from "./push-health";
import {
  inviteKey,
  redeemInvite,
  askBody,
  askOk,
  changesOwners,
  ownerChallenge,
  NO_ROOT,
  word,
  type AskInvite,
  type Invite,
  type Roster,
  type TeamPin,
  type TeamRole,
} from "./e2e/team.ts";
import { makeInvite, nextRoster, type MadeInvite, type PresignedInvite } from "../shared/team-roster.ts";
import { movesInto } from "../shared/team-adds.ts";
import { whileVisible } from "../shared/while-visible.ts";

export interface ControlInfo {
  control: true;
  cloud?: boolean;
  url: string;
  github: boolean;
  /** WebAuthn works here (control has a domain name, not an IP). */
  passkeys: boolean;
  /** Control's VAPID public key (M21). */
  vapid: string;
  /** Where control is now, when it answers at more than one URL (#507). */
  primary?: string;
  /** Blocks get origins of their own, `https://b-<site_key>.<this>` (M50);
   * absent when control doesn't serve blocks. */
  block_domain?: string;
  /** Where a Doc's prototypes run (#506), `https://proto.<block_domain>`;
   * absent without a block domain. */
  proto?: string;
  /** The platform page's origin (M151), `https://app.arugula.io`: chat and
   * hosted workspaces are there. Null or absent when control has none. */
  platform?: string | null;
}

/** On a URL control is moving away from (#507): where it is now, with the
 * same page there, for a note in the page's layout (ui/moving-note.tsx).
 * This site keeps working for now: its passkeys and approved browsers are
 * its own, so the new one is signed in and approved from here. */
export let movingTo: URL | null = null;

export function showMoving(info: ControlInfo): void {
  if (!info.primary || info.primary === info.url) return;
  movingTo = new URL(location.pathname + location.search + location.hash, info.primary);
}

export interface DirDaemon {
  id: string;
  name: string;
  urls: string[];
  online: boolean;
  last_seen: number | null;
  /** Its keys, as control's directory gives them (aru-141): checked by
   * nothing but control. */
  cert: Cert;
  /** Someone else's (M19): its owner account and their login, and the
   * team it belongs to, if any. */
  account?: string;
  owner_name?: string;
  team?: string | null;
  /** In a team, joined on control's word (Arugula #1182): whether it's
   * the team's (a shared or work machine) rather than its owner's, also
   * used for the team. Absent where that isn't asked (no team, or a
   * machine that pinned a root, or an older control). */
  team_box?: boolean;
  /** M178: a hosted machine, accepted for this project only (labelled
   * "Hosted: the operator can read" wherever it's shown). */
  hosted?: { project: string; workspace: string; role: TeamRole };
}

/** A machine as the directory lists it; a hosted machine (M178) with its
 * certificate and its project's delegation. Control may still send the
 * certificates of the account it's in (`chain`, from before aru-141):
 * nothing reads them. */
export interface ForeignEntry extends Omit<DirDaemon, "cert" | "hosted"> {
  chain?: unknown;
  hosted?: HostedProof;
  /** #994: its Noise key, hex, for every machine the account reaches: what
   * a channel with a machine token opens to (aru-141). */
  noise?: string;
}

export interface JoinRequest {
  code: string;
  cert: Cert;
  urls: string[];
  team: { team: string; name: string } | null;
  /** What the machine said it understands (#760: `join-secret`, its link
   * carries a secret). An older control leaves it out. */
  features?: string;
}

/** The machine made a join secret (#760): the approval answers it with a
 * MAC, from the whole code, and nothing is compared. */
export const takesSecret = (j: JoinRequest) => (j.features ?? "").split(",").includes(JOIN_SECRET);

export interface Team {
  team: string;
  pin: TeamPin;
  /** Control's word (aru-141). */
  locked: boolean;
  roster: Roster;
  role: TeamRole | null;
  /** Who used an invite link and waits for an owner (owners only). Only
   * those whose link's one-time key vouches for them (#762). */
  requests: { account: string; root: string; name: string; role: TeamRole; created: number; invite: AskInvite; proof: string }[];
  /** Members' names as they set them, by account (#208): the roster's
   * one-word form ("Sam-Stranger") is only what's signed. */
  names?: Record<string, string>;
}

/** A one-click invite link control still holds (#134). */
export type { PresignedInvite };

/** What a browser from before #1007 kept in its storage: the roots and
 * team founders it pinned (#763), the rosters, certificates and lock it
 * checked, and the delegations it heard ended. Nothing reads them now:
 * `boot` deletes them. */
const DEVICE_ERA_KEYS = [
  "arugula.control.pins",
  "arugula.control.pin-meta",
  "arugula.control.rosters",
  "arugula.control.held-certs",
  "arugula.control.delegations-ended",
  "arugula.control.root-changes",
  "arugula.control.roster-late",
  "arugula.machine-tokens",
];

/** Served by control? (A daemon answers 404.) */
export async function detectControl(): Promise<ControlInfo | null> {
  try {
    const res = await fetch("/control.json", { cache: "no-store" });
    if (!res.ok) return null;
    const j = (await res.json()) as Partial<ControlInfo>;
    return j.control ? (j as ControlInfo) : null;
  } catch {
    return null;
  }
}

class HttpError extends Error {
  status: number;
  body: Record<string, unknown>;
  constructor(status: number, message: string, body: Record<string, unknown> = {}) {
    super(message);
    this.status = status;
    this.body = body;
  }
}

/** An approval control refused (#327): its reason code, and what to do. */
export class RefusedError extends Error {
  reason: string;
  constructor(reason: string, message: string) {
    super(message);
    this.reason = reason;
  }
}

/** `GET /api/flags` on control (#347): shared with the app's Settings (Arugula #1118). */
export type { LabsFlags } from "../shared/ui/labs-flags";

export async function api<T>(path: string, body?: unknown, send: (path: string, init: RequestInit) => Promise<Response> = fetch): Promise<T> {
  const res = await send(path, {
    method: body === undefined ? "GET" : "POST",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const j = (await res.json().catch(() => ({}))) as T & { error?: string };
  if (!res.ok) throw new HttpError(res.status, refusalOf(res.status, j as { error?: string; reason?: string }, `HTTP ${res.status}`), j as Record<string, unknown>);
  return j;
}

/** M104: the account's answer for this page (control-wire's
 * `telemetry::PageConsent`). */
export interface PageConsent {
  on: boolean | null;
  at: number | null;
  /** This control forwards reports: only then is the question asked. */
  ask: boolean;
}

/** This page's counts to control, under the signed-in account. As the
 * page goes away, a beacon, which the browser sends after it's gone (a
 * `keepalive` fetch if it won't take one). Control saying no (the account
 * turned it off elsewhere) stops the counting. */
async function sendPageCounts(c: PageCounts, leaving: boolean): Promise<boolean> {
  const body = JSON.stringify(c);
  if (leaving && navigator.sendBeacon?.("/api/telemetry/page", new Blob([body], { type: "application/json" }))) return true;
  const res = await fetch("/api/telemetry/page", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body,
    keepalive: leaving,
  });
  return res.status !== 403;
}

const DIR_KEY = "arugula.control.directory";

const b64u = (b: ArrayBuffer | Uint8Array) =>
  btoa(String.fromCharCode(...new Uint8Array(b instanceof Uint8Array ? b : new Uint8Array(b))))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
const unb64u = (s: string) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

/** Sign in with a passkey (any registered on this control). It signs in
 * and nothing more: since aru-141 (#1004) no browser takes device keys
 * from a passkey's PRF output (#764). */
export async function passkeySignIn(): Promise<void> {
  const o = await api<{ challenge: string; rpId: string; userVerification: UserVerificationRequirement; timeout: number }>("/auth/passkey/login", {});
  const cred = (await navigator.credentials.get({
    publicKey: { challenge: unb64u(o.challenge), rpId: o.rpId, userVerification: o.userVerification, timeout: o.timeout },
  })) as PublicKeyCredential | null;
  if (!cred) throw new Error("no passkey chosen");
  const r = cred.response as AuthenticatorAssertionResponse;
  await api("/auth/passkey/login/finish", {
    id: b64u(cred.rawId),
    clientDataJSON: b64u(r.clientDataJSON),
    authenticatorData: b64u(r.authenticatorData),
    signature: b64u(r.signature),
    prf: false,
  });
}

/** A passkey made for the account signed in, waiting for one the account
 * has to agree before control keeps it: confirmed with a click of its own
 * ([`passkeyConfirm`]), as a browser asks for a passkey only on one. */
export interface PasskeyToConfirm {
  finish: Record<string, unknown>;
  /** What keeps the new one, as control names it from its AAGUID (null
   * when it doesn't know), and when it was made: the prompt says (#471). */
  provider: string | null;
  made: number;
  options: { challenge: string; rpId: string; userVerification: UserVerificationRequirement; timeout: number; allowCredentials: { type: "public-key"; id: string }[] };
}

/** Where a GitHub sign-in comes back to, to add a passkey (an account with
 * none needs a GitHub sign-in from the last few minutes for that). */
export const ADD_PASSKEY_HASH = "#add-passkey";

/** Make a passkey: for the account signed in, or a new account called
 * `name` (#102: what teammates see). For an account with passkeys, the new
 * one waits for one of them to agree ([`PasskeyToConfirm`]). For one with
 * none and no GitHub sign-in from the last few minutes, the page goes
 * through GitHub's sign-in again first, and comes back to `#add-passkey`. */
/** `elsewhere`: keep the passkey on a phone (by QR code) or a security key,
 * not this device. A Mac keeps its own in iCloud Keychain, and without
 * iCloud the browser asks for an Apple Account instead (#2159). */
export async function passkeyRegister(name?: string, elsewhere = false): Promise<PasskeyToConfirm | null> {
  type Options = {
    challenge: string;
    rp: PublicKeyCredentialRpEntity;
    user: { id: string; name: string; displayName: string };
    pubKeyCredParams: PublicKeyCredentialParameters[];
    authenticatorSelection: AuthenticatorSelectionCriteria;
    attestation: AttestationConveyancePreference;
    timeout: number;
    step_up?: "passkey" | null;
    device_sig?: boolean;
  };
  let o: Options;
  try {
    o = await api<Options>("/auth/passkey/register", name === undefined ? {} : { name });
  } catch (e) {
    if (e instanceof HttpError && e.body.reason === "reauth") {
      location.assign(`/auth/github?reauth=true&next=${encodeURIComponent(location.pathname + ADD_PASSKEY_HASH)}`);
      return null;
    }
    throw e;
  }
  // `device_sig`: a control from before #2306 may still ask a device to
  // sign for a first passkey; no page has one to sign with now.
  const { step_up, device_sig: _deviceSig, ...opts } = o;
  const cred = (await navigator.credentials.create({
    publicKey: {
      ...opts,
      challenge: unb64u(o.challenge),
      user: { ...o.user, id: unb64u(o.user.id) },
      ...(elsewhere
        ? {
            authenticatorSelection: { ...opts.authenticatorSelection, authenticatorAttachment: "cross-platform" },
            // WebAuthn's hints (not in every browser yet): the phone first.
            hints: ["hybrid", "security-key"],
          }
        : {}),
    } as PublicKeyCredentialCreationOptions,
  })) as PublicKeyCredential | null;
  if (!cred) throw new Error("no passkey made");
  const r = cred.response as AuthenticatorAttestationResponse;
  const id = b64u(cred.rawId);
  const finish = {
    id,
    clientDataJSON: b64u(r.clientDataJSON),
    attestationObject: b64u(r.attestationObject),
  };
  if (step_up === "passkey") {
    // Its attestation too: the step-up signs the new passkey's event in
    // the account's passkey log (DK3), its key and AAGUID in it.
    const made = Date.now();
    const { provider = null, ...options } = await api<PasskeyToConfirm["options"] & { provider?: string | null }>("/auth/passkey/register/step-up", {
      id: finish.id,
      attestationObject: finish.attestationObject,
    });
    return { finish, provider, made, options };
  }
  await finishRegister(finish);
  return null;
}

/** Why a team's owners can't be changed here (DK7): it takes a passkey,
 * and the account has none. */
export const OWNERS_NEED_PASSKEY =
  "Making someone an owner, or removing one, takes your passkey, and this account has none yet. Add one under Sign-in and account (Add a passkey), then try again.";
/** Or this window can't ask for one (the Linux app window has no WebAuthn). */
export const OWNERS_NEED_WEBAUTHN = "This window can't ask for a passkey: change the team's owners from a browser or a phone.";

/** One of the account's passkeys agrees to the one made (`p`): control
 * keeps it then. Call it from a click. */
export async function passkeyConfirm(p: PasskeyToConfirm): Promise<void> {
  const step_up = await agreeWith(p.options);
  await finishRegister({ ...p.finish, step_up });
}

/** One of the account's passkeys `o` offers signs its challenge: the
 * assertion, as control takes it. */
export async function agreeWith(o: PasskeyToConfirm["options"]) {
  const got = (await navigator.credentials.get({
    publicKey: {
      challenge: unb64u(o.challenge),
      rpId: o.rpId,
      userVerification: o.userVerification,
      timeout: o.timeout,
      allowCredentials: o.allowCredentials.map((c) => ({ type: c.type, id: unb64u(c.id) })),
    },
  })) as PublicKeyCredential | null;
  if (!got) throw new Error("no passkey chosen");
  const a = got.response as AuthenticatorAssertionResponse;
  return {
    id: b64u(got.rawId),
    clientDataJSON: b64u(a.clientDataJSON),
    authenticatorData: b64u(a.authenticatorData),
    signature: b64u(a.signature),
  };
}

/** One of the account's passkeys, the person verified, over `challenge`
 * (SHA-256 of a platform action's bytes, aru-126: the standing grant for
 * runs and its revoke, DK6): its assertion, which is the action's
 * signature. Only the account's own passkeys are offered: a password
 * manager may keep others for this site. Call it from a click. */
export async function passkeyOver(challenge: Uint8Array<ArrayBuffer>): Promise<PasskeyAssertion> {
  const mine = await api<{ passkeys: { id: string }[] }>("/api/me/passkeys").then(
    (r) => r.passkeys.map((p) => ({ type: "public-key" as const, id: unb64u(p.id) })),
    () => [],
  );
  const got = (await navigator.credentials.get({
    publicKey: {
      challenge,
      ...(mine.length ? { allowCredentials: mine } : {}),
      // Control's passkeys are made for its page's host (no port).
      rpId: location.hostname,
      userVerification: "required",
      timeout: 5 * 60 * 1000,
    },
  })) as PublicKeyCredential | null;
  if (!got) throw new Error("no passkey chosen");
  const a = got.response as AuthenticatorAssertionResponse;
  return { id: b64u(got.rawId), clientDataJSON: b64u(a.clientDataJSON), authenticatorData: b64u(a.authenticatorData), signature: b64u(a.signature) };
}

/** What another of the account's passkeys signs to remove one (DK10,
 * #393): its removal in the account's passkey log, and the others to
 * choose from. Asked for as the dialog opens, so the click that confirms
 * goes straight to the passkey. */
export type PasskeyRemoval = PasskeyToConfirm["options"];

export const passkeyRemoval = (id: string) => api<PasskeyRemoval>(`/api/me/passkeys/${encodeURIComponent(id)}/remove/start`, {});

/** Another of the account's passkeys agrees, and control removes `id`
 * (a session alone can't). Call it from a click. */
export async function passkeyRemove(id: string, o: PasskeyRemoval): Promise<void> {
  const assertion = await agreeWith(o);
  await api(`/api/me/passkeys/${encodeURIComponent(id)}/remove`, { assertion });
}

async function finishRegister(body: Record<string, unknown>) {
  await api("/auth/passkey/register/finish", body);
}

/** What a signed-out page may know about an invite (#103): the team's
 * name and who made it. */
export async function previewInvite(i: LinkInvite): Promise<{ name: string; by: string } | null> {
  if (i.old) return null;
  const key = await inviteKey(i.code).then((k) => k.key, () => null);
  if (!key) return null;
  return api<{ name: string; by: string }>(i.presigned ? `/api/presigned/${i.team}/${key}/preview` : `/api/invites/${i.team}/${key}/preview`).catch(() => null);
}

/** A team invite in a link's fragment. Both kinds carry a one-time key's
 * seed (`code`), which control never sees: `#pinvite=<team>.<seed>` is
 * presigned, and `#askinvite=<team>.<seed>` asks an owner first (#762).
 * Pages from before don't know these, so they never send the seed to
 * control as a code. `#invite=<team>.<code>` is a link from before #762
 * (`old`), which no longer works. */
export interface LinkInvite {
  team: string;
  code: string;
  presigned: boolean;
  old: boolean;
}

export function inviteInHash(hash: string): LinkInvite | null {
  const m = /^#(p|ask)?invite=([0-9a-f]+)\.([0-9a-f]+)$/.exec(hash);
  return m ? { team: m[2], code: m[3], presigned: m[1] === "p", old: !m[1] } : null;
}

/** A link whose fragment holds an invite's seed. */
const seedInHash = (hash: string) => {
  const i = inviteInHash(hash);
  return !!i && !i.old;
};

const PENDING_INVITE = "arugula:presigned-invite";
/** How long a kept join link counts (a join lasts ten minutes). */
const KEPT_JOIN_MS = 15 * 60 * 1000;

/** Where signing in with GitHub comes back to: this page, but never with a
 * an invite's seed (#762) or a machine's join secret (#760), which control
 * mustn't see. The link waits in this tab's sessionStorage for
 * `restoreInvite`; a join comes back with its code alone meanwhile, so the
 * page still says what it's for. */
/** M152: the hub's `/signin/platform` sent someone without a session here
 * to sign in, with its query as `#platform-signin=` (base64url). Once
 * they're signed in, back to it: it sends the browser on to the platform
 * page with a one-time code. M228: the issuer's `/oauth/authorize` and
 * `/oauth/hud` do the same with `#issuer-signin=`, their path and query.
 * Whether the page is leaving. */
export function resumePlatformSignIn(): boolean {
  const m = /^#(platform|issuer)-signin=([A-Za-z0-9_-]{1,4096})$/.exec(location.hash);
  if (!m) return false;
  let to: string;
  try {
    const raw = atob(m[2].replace(/-/g, "+").replace(/_/g, "/"));
    if (m[1] === "platform") to = `/signin/platform?${new URLSearchParams(raw)}`;
    // M228: the hub's issuer sent a product's sign-in here, as the path
    // it came in on: only its own, never anywhere else (M237: a hud box's
    // review, waiting for its author on the hub's page).
    else if (/^\/oauth\/(authorize|hud|hud\/post)\?[^#\\]*$/.test(raw)) to = raw;
    else return false;
  } catch {
    return false;
  }
  history.replaceState(null, "", location.pathname + location.search);
  location.replace(to);
  return true;
}

/** "Sign in as someone else" on the platform page (Arugula #1872): its
 * `#platform-signin=` says `pick`, so signing in with GitHub asks which
 * account (`reauth=true`: GitHub's `prompt=select_account`) rather than
 * signing GitHub's own session straight back in. */
export function pickAccount(hash = location.hash): boolean {
  const m = /^#platform-signin=([A-Za-z0-9_-]{1,4096})$/.exec(hash);
  try {
    return !!m && new URLSearchParams(atob(m[1].replace(/-/g, "+").replace(/_/g, "/"))).get("pick") === "1";
  } catch {
    return false;
  }
}

export function signInNext(): string {
  const join = JOIN_HASH.exec(location.hash);
  const secret = join ? splitJoinCode(join[1])?.secret : null;
  if (!seedInHash(location.hash) && !secret) return location.pathname + location.hash;
  try {
    sessionStorage.setItem(PENDING_INVITE, JSON.stringify({ hash: location.hash, at: Date.now() }));
  } catch {
    // Without storage the link has to be opened again after signing in.
  }
  const app = join?.[3] && join[4] ? `&app=${join[3]}.${join[4]}` : "";
  return location.pathname + (join ? `#join=${joinInHash()}${app}` : "");
}

/** Back from signing in: the invite link with its seed (presigned or, since
 * #762, Ask me first), or the machine's whole join link, that `signInNext`
 * kept. */
export function restoreInvite() {
  try {
    const kept = sessionStorage.getItem(PENDING_INVITE);
    // Used or not, it's read once.
    sessionStorage.removeItem(PENDING_INVITE);
    const { hash, at } = JSON.parse(kept ?? "null") as { hash: string; at: number };
    if (typeof hash !== "string") return;
    // A join comes back as its code alone (`signInNext`), soon: then the
    // kept link has its secret. A link that brings its own secret wins,
    // and so does any link once the kept one is older than a join lasts
    // (a retried join has the same code and a new secret, #760).
    const fresh = Date.now() - at < KEPT_JOIN_MS;
    const join = joinInHash(hash) !== null && wholeJoinInHash() === joinInHash(hash) && fresh;
    if ((!location.hash && seedInHash(hash)) || join) history.replaceState(null, "", location.pathname + location.search + hash);
  } catch {
    // Nothing kept, or not in this shape.
  }
}

/** Arugula #2160: the join code this tab was asked to sign in for, and
 * when. Kept in sessionStorage, as a GitHub sign-in leaves the page and a
 * passkey's reloads it. */
const SIGNIN_JOIN = "arugula:join-signin";

/** Signed out with a machine's join on the page ("Sign in to add this
 * machine."): signing in from here is the person saying yes to it. */
function keepSignInJoin() {
  const code = joinInHash();
  if (!code) return;
  try {
    sessionStorage.setItem(SIGNIN_JOIN, JSON.stringify({ code, at: Date.now() }));
  } catch {
    // Without storage the join asks, as before.
  }
}

/** Whether this tab signed in for the join `code`, lately (Arugula #2160).
 * A link opened by a browser already signed in never counts: one someone
 * else sent you still asks before their machine is added. */
export function signedInForJoin(code: string): boolean {
  try {
    const kept = JSON.parse(sessionStorage.getItem(SIGNIN_JOIN) ?? "null") as { code: string; at: number } | null;
    return !!kept && kept.code === code && Date.now() - kept.at < KEPT_JOIN_MS;
  } catch {
    return false;
  }
}

/** The join it was kept for is done with, added or not. */
export function forgetSignInJoin() {
  try {
    sessionStorage.removeItem(SIGNIN_JOIN);
  } catch {
    // Nothing kept.
  }
}

/** Where the page is: aru-141 (#1004) took out every phase in which a
 * browser waits to be approved, or was turned down, lost its key or stopped
 * being trusted. */
export type Phase = "loading" | "signed-out" | "ready" | "error";

/** What the person reads when control refuses a join's Add (#327), by its
 * reason code: which check failed, and what to do next. `revoked` isn't
 * here: control's own words say it (#330), and a removed machine asks
 * again with a new key by itself. */
const REFUSED: Record<string, string> = {
  clock: "This device's clock is too far from Arugula cloud's for the Add to count. Check the clock, reload and try again.",
};

/** Where an allowed sign-in sends this page, if it may go there: the
 * app's or CLI's loopback port, or (#1247) a native app's callback with
 * this ticket and its grant and nothing else. Anything else throws. */
export function followed(redirect: string, id: string, kind?: AppLogin["kind"]): string {
  if (kind === "native") {
    const [to, query = ""] = redirect.split("?", 2);
    const q = new URLSearchParams(query);
    if (
      NATIVE_CALLBACKS.includes(to) &&
      [...q.keys()].join() === "ticket,grant" &&
      q.get("ticket") === id &&
      /^[0-9a-f]{64}$/.test(q.get("grant") ?? "")
    )
      return redirect;
    throw new Error("Arugula cloud sent the sign-in somewhere other than the Arugula app: not following it");
  }
  const url = new URL(redirect);
  if (url.protocol !== "http:" || url.hostname !== "127.0.0.1" || url.pathname !== "/arugula-signin")
    throw new Error("Arugula cloud sent the sign-in somewhere other than the app on this computer: not following it");
  return url.href;
}

/** A desktop app asking to sign in (`GET /api/app-login/{id}`). */
export interface AppLogin {
  name: string;
  allowed: boolean;
  from: string;
  same_network: boolean;
  /** Only from an app before #758: a code it shows too. */
  code?: string;
  /** Which one asks (#1018): the CLI's `arugula login`, the desktop
   * app, or (#1247) a native app on a phone, in its sign-in sheet. None
   * from a control before then. */
  kind?: "app" | "cli" | "native";
  /** First run v2 (Arugula #2449): control's word that this session signed
   * in with GitHub for this ticket, from the nonce only the app that asked
   * holds. Only then does the page allow it, and add `join` (the machine's
   * code the ticket named), without asking. None from a control before. */
  auto?: boolean;
  join?: string | null;
}

/** Where a native app hears its grant (#1247): its own scheme, which the
 * phone's sign-in sheet this page is in hands back to the app that opened
 * it. Control names one of these exactly. */
const NATIVE_CALLBACKS = ["arugula://signin"];

export { agentName } from "../shared/account";

/** The whole join code in `#join=CODE` or `#join=CODE.SECRET` (#760), as
 * it is there. A link a waiting browser handed on before #1004 may carry
 * its code too (`&device=LOOKUP.SECRET`, #761): nothing waits for it now,
 * so it's ignored. First run v2's sign-in (Arugula #2449) adds the
 * desktop app's ticket and nonce (`&app=TICKET.NONCE`, `appSignInInHash`). */
export const JOIN_HASH =
  /^#join=([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)?)(?:&device=([A-Za-z0-9-]+\.[A-Za-z0-9-]+))?(?:&app=([0-9a-f]{16,128})\.([0-9a-f]{64}))?$/;

/** A desktop app asking to sign in (`#app=TICKET`, M48), with First run
 * v2's nonce (`#app=TICKET.NONCE`, Arugula #2449). */
export const APP_HASH = /^#app=([0-9a-f]{16,128})(?:\.([0-9a-f]{64}))?$/;

/** First run v2's sign-in (Arugula #2449): the desktop app's ticket and the
 * nonce it keeps, on its join's link (`&app=`) or its ticket's
 * (`#app=TICKET.NONCE`). The page never takes them as a yes: it hands them
 * to `/auth/github`, and control says whether this session signed in for
 * that ticket (`AppLogin.auto`). */
export function appSignInInHash(hash: string = location.hash): { id: string; nonce: string } | null {
  const j = JOIN_HASH.exec(hash);
  if (j?.[3] && j[4]) return { id: j[3], nonce: j[4] };
  const a = APP_HASH.exec(hash);
  return a?.[2] ? { id: a[1], nonce: a[2] } : null;
}

/** GitHub's sign-in for First run v2's ticket (Arugula #2449): control
 * checks the nonce against the ticket, always shows GitHub's account picker
 * (a person's click) and marks the session it makes as signed in for the
 * ticket. `next` is where to come back to, as `signInNext` says. */
export function appSignInUrl(app: { id: string; nonce: string }, next: string): string {
  const q = new URLSearchParams({ reauth: "true", app: app.id, nonce: app.nonce, next });
  return `/auth/github?${q}`;
}

/** Sign in again for First run v2's ticket, once per ticket in this tab:
 * a browser signed in already has a session that isn't the ticket's, so
 * control asks for one that is. False when it's been tried, and then the
 * page asks, as it always has. */
export function bindAppSignIn(app: { id: string; nonce: string }): boolean {
  const key = `arugula:app-signin:${app.id}`;
  try {
    if (sessionStorage.getItem(key)) return false;
    sessionStorage.setItem(key, "1");
  } catch {
    return false;
  }
  location.assign(appSignInUrl(app, signInNext()));
  return true;
}

/** The machine's join code this page was opened to approve
 * (`#join=CODE`), if any: the code only, which is all control is told. */
export function joinInHash(hash: string = location.hash): string | null {
  const m = JOIN_HASH.exec(hash);
  return m ? (splitJoinCode(m[1])?.code ?? null) : null;
}

/** The whole code in the hash, the secret too (#760): `CODE.SECRET`, or
 * just `CODE`. */
export function wholeJoinInHash(hash: string = location.hash): string | null {
  const m = JOIN_HASH.exec(hash);
  const j = m ? splitJoinCode(m[1]) : null;
  return j ? (j.secret ? `${j.code}.${j.secret}` : j.code) : null;
}

/** Whether this page is the desktop app's window (M48). */
export function inApp(): boolean {
  return !!desktopApp();
}

/** M48: the desktop app's window, after the person allowed its sign-in in
 * their browser: `#app-redeem=<ticket>.<grant>.<verifier>` from the app,
 * posted here for the session cookie. Only in the app's own window (a link
 * to this in a browser would sign it in as someone else). An app from
 * #758 on may add the keys it made and a certificate an older browser's
 * page signed for them (`.<noise>.<sign>.<cert>`): not taken since aru-141
 * (#1004), as the window reaches machines with tokens. */
async function redeemAppLogin(): Promise<void> {
  const m = /^#app-redeem=([0-9a-f]+)\.([0-9a-f]+)\.([0-9a-f]+)(?:\.([0-9a-f]+)\.([0-9a-f]+)\.([A-Za-z0-9_-]+))?$/.exec(location.hash);
  if (!m) return;
  history.replaceState(null, "", location.pathname + location.search);
  if (!inApp()) return;
  await api(`/auth/app/${m[1]}/redeem`, { grant: m[2], verifier: m[3] }).catch(() => {});
}

/** Someone offering to share a session on their machine with this
 * account: it isn't listed, or let in, until accepted. */
export interface ShareOffer {
  daemon: string;
  /** The machine's name, as its owner's machine says. */
  name: string;
  account: string;
  owner_name: string;
  owner_login: string;
}

export class ControlSession {
  phase: Phase = "loading";
  error = "";
  /** What to call the account here: its name, else its login. */
  login = "";
  /** What other people see (#102): the name it chose, or its GitHub
   * login. Empty for a passkey account made before names. */
  name = "";
  account = "";
  /** Passkeys registered to the account. */
  passkeys = 0;
  /** The account's root device as control says, or none: an account made
   * after device keys stopped being made (aru-141). What a roster lists
   * this account with. */
  accountRoot: string | null = null;
  /** aru-141: this browser reaches its machines with machine tokens from
   * control. */
  private machineTokens: MachineTokens = gatedTokens(controlTokens());
  /** #1001: block grants, for a page that reaches its machines with tokens. */
  private blockGrants: BlockGrants = controlBlockGrants();
  daemons: DirDaemon[] = [];
  /** Shares waiting for this account's yes. */
  offers: ShareOffer[] = [];
  /** The directory is the saved one: control didn't answer. */
  stale = false;
  private listeners = new Set<() => void>();
  /** Stops reading the directory again (Arugula #1656). */
  private stopPoll: (() => void) | undefined;
  readonly info: ControlInfo;

  constructor(info: ControlInfo) {
    this.info = info;
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  private emit() {
    for (const fn of this.listeners) fn();
  }

  private set(phase: Phase, error = "") {
    if (phase === "signed-out") keepSignInJoin();
    this.phase = phase;
    this.error = error;
    this.emit();
  }

  /** Sign-in state, this browser's place, then the directory, kept fresh. */
  async boot() {
    try {
      // M48: the desktop app's window redeems its sign-in. Keys an older
      // browser's page handed it with a certificate aren't taken (aru-141):
      // the window reaches machines with tokens, as any new browser does.
      await redeemAppLogin();
      // What a browser from before #1007 kept of its device keys: unused.
      void forgetDeviceKeys().catch(() => {});
      for (const k of DEVICE_ERA_KEYS) {
        try {
          localStorage.removeItem(k);
        } catch {
          // no storage here
        }
      }
      const me = await api<{ account: string; login: string; name?: string; root: string | null; passkeys: number }>("/api/me").catch((e) => {
        if (e instanceof HttpError && e.status === 401) return null;
        throw e;
      });
      if (!me) return this.set("signed-out");
      this.name = me.name ?? "";
      this.login = this.name || me.login || "you";
      this.account = me.account;
      this.accountRoot = me.root;
      this.passkeys = me.passkeys;
      // M152: signed in on the way to the platform page: on to it.
      if (resumePlatformSignIn()) return;
      // aru-141 (#997, #1004): signing in is the whole flow. The browser
      // reaches its machines with machine tokens and adds a machine's join
      // in one click (#1003). Nothing asks another device to approve it.
      await this.refresh();
      this.set("ready");
      // Every 10 s while the page is shown, and at once when it's shown
      // again: a hidden tab reads nothing (Arugula #1656).
      this.stopPoll = whileVisible(() => void this.refresh(), 10_000);
      // M104: the account's answer about usage counts from this page.
      void this.loadTelemetry();
    } catch (e) {
      this.set("error", String((e as Error).message ?? e));
    }
  }

  /** A passkey made, waiting for one the account has to agree. */
  passkeyToConfirm: PasskeyToConfirm | null = null;

  /** A passkey for the account signed in: kept at once for an account with
   * none, and once one of its own agrees for an account with some. */
  async addPasskey() {
    const waiting = await passkeyRegister();
    if (waiting) {
      this.passkeyToConfirm = waiting;
      this.emit();
      return;
    }
    await this.refreshMe();
  }

  /** One of the account's passkeys agrees to the one made (from a click). */
  async confirmPasskey() {
    const p = this.passkeyToConfirm;
    if (!p) return;
    try {
      await passkeyConfirm(p);
    } finally {
      this.passkeyToConfirm = null;
      this.emit();
    }
    await this.refreshMe();
  }

  /** Never mind the passkey made: control never kept it. */
  dropPasskey() {
    this.passkeyToConfirm = null;
    this.emit();
  }

  /** How many passkeys the account has now. */
  async refreshMe() {
    this.passkeys = (await api<{ passkeys: number }>("/api/me")).passkeys;
    this.emit();
  }

  /** The directory: every machine control lists, by the Noise key control
   * gives (#994), checked against nothing: control decides who reaches a
   * machine (aru-141). */
  async refresh() {
    try {
      const dir = await api<{ daemons: ForeignEntry[]; offers?: ShareOffer[] }>("/api/directory");
      this.offers = dir.offers ?? [];
      await this.loadTeams();
      this.daemons = dir.daemons.flatMap((d) => {
        const entry = tokenEntry(d, this.account, this.teams);
        return entry ? [entry] : [];
      });
      await this.loadBilling();
      this.stale = false;
      try {
        localStorage.setItem(DIR_KEY, JSON.stringify(this.daemons));
      } catch {
        // not remembered
      }
      // The service worker answers notifications over the same channels
      // (M29), to the machines this page lists.
      void saveWorkerDirectory(this.workerDirectory()).catch(() => {});
    } catch (err) {
      if (err instanceof HttpError && err.status === 401) {
        this.stopPoll?.();
        return this.set("signed-out");
      }
      this.stale = true;
      try {
        this.daemons = (JSON.parse(localStorage.getItem(DIR_KEY) ?? "[]") as DirDaemon[]).map((d) => ({ ...d, online: false }));
      } catch {
        // nothing saved
      }
    }
    this.emit();
  }

  // ---- billing (M22)

  billing: {
    billing: boolean;
    plan: string;
    relay: { bytes: number; allowance: number; warning: boolean; slowed: boolean };
    sandbox_minutes: number;
    teams: { team: string; name: string; owner: boolean; seats: number; plan: string; sandbox_minutes: number }[];
  } | null = null;

  async loadBilling() {
    // Billing is the platform's, but every refresh waits for this, so a
    // maintenance window (M141) isn't waited out here: what was read stays
    // until a refresh after it.
    this.billing = await api<NonNullable<ControlSession["billing"]>>("/api/billing").catch((e) =>
      e instanceof HttpError && e.status === 503 ? this.billing : null,
    );
  }

  // ---- teams and people (M19)

  teams: Team[] = [];
  /** Teams this account asked to join, waiting on an owner (#103). */
  asked: { team: string; name: string; owners: string[] }[] = [];
  /** A team that took this account in while this page watched, to say so. */
  joined: { team: string; name: string } | null = null;
  /** What control kept to tell this account once (#206: a team it was in
   * was deleted), oldest first. */
  notices: { id: number; title: string; body: string }[] = [];

  /** Whether the last load of the teams worked: an empty list is then
   * this account's, not a failure. */
  teamsLoaded = false;

  async loadTeams() {
    let loaded = true;
    const r = await api<{ teams: Team[]; asked?: ControlSession["asked"]; notices?: ControlSession["notices"] }>("/api/teams").catch(() => {
      loaded = false;
      return { teams: [] as Team[], asked: this.asked, notices: this.notices };
    });
    this.teamsLoaded = loaded;
    this.notices = r.notices ?? [];
    // The team's members, roles and lock are control's (aru-141, Arugula
    // #1005). #762: only someone who held an owner's link is shown waiting;
    // anything else control says waits is refused here.
    const out: Team[] = [];
    for (const t of r.teams) {
      const requests: Team["requests"] = [];
      for (const q of t.requests ?? []) if (await askOk(t.roster, q)) requests.push({ ...q, role: q.invite.role });
      out.push({ ...t, requests });
    }
    const now = r.asked ?? [];
    const yes = this.asked.find((a) => !now.some((x) => x.team === a.team) && out.some((t) => t.team === a.team));
    if (yes) this.joined = { team: yes.team, name: yes.name };
    this.asked = now;
    this.teams = out;
  }

  // ---- project delegations (M178)

  /** Control's hosted key and the delegations of this account's projects. */
  async delegations(): Promise<{ key: string; delegations: { id: string; delegation: Delegation; revoke: DelegationRevoke | null; ended?: boolean; by_account: string }[] }> {
    return api("/api/hosted/delegations");
  }

  // ---- the standing project grant for runs (M211), kept by the platform

  /** The project's standing grant, and whether one is offered. */
  async runGrant(project: string): Promise<RunGrantView> {
    return api(`/api/projects/${encodeURIComponent(project)}/runs/grant`, undefined, platformFetch);
  }

  /** As an owner, let the platform start and instruct runs on every
   * hosted workspace of `d`'s project for `days`, confirmed with one of
   * this account's passkeys over the grant's bytes (v2, DK6): no device
   * key signs it. It takes the place of the project's grant, if it has one
   * (renewing). Call it from a click. */
  async signRunGrant(d: Delegation, days: number): Promise<void> {
    // Past the project's last grant, whatever this device's clock says: hosted
    // machines go by this time to tell which grant is newest.
    const view = await this.runGrant(d.project);
    const last = [view.grant, ...view.past].reduce((m, g) => Math.max(m, g?.grant.made ?? 0), 0);
    const made = Math.max(Date.now(), last + 1);
    const g = await newGrant(d, this.account, expiresIn(days, made), undefined, made);
    const grant = { ...g, passkey: await passkeyOver(await passkeyChallenge(grantBody(g))) };
    await api(`/api/projects/${encodeURIComponent(d.project)}/runs/grant`, { grant }, platformFetch);
  }

  /** As an owner, take back every grant of `project` under `delegation`
   * made by now, v1 or v2, confirmed with a passkey (v3, DK6): no new runs;
   * `stop` stops the ones going too. A revoke names no grant, so the
   * platform can't point it elsewhere. Call it from a click. */
  async revokeRunGrants(project: string, delegation: string, stop: boolean): Promise<void> {
    const r = newGrantRevoke(project, delegation, stop ? "stop" : "finish", this.account);
    const revoke = { ...r, passkey: await passkeyOver(await passkeyChallenge(grantRevokeBody(r))) };
    await api(`/api/projects/${encodeURIComponent(project)}/runs/grant/revoke`, { revoke }, platformFetch);
  }

  /** The teams this account is in, for a machine of this account's to name
   * their members by (#233): `<founder>.<founder's root>` by team, as
   * control says. */
  teamPins(): Record<string, string> {
    const out: Record<string, string> = {};
    for (const t of this.teams) if (t.role !== null) out[t.team] = `${t.pin.founder}.${t.pin.founder_root}`;
    return out;
  }

  /** A machine of this account's own: not a team's, not someone else's. */
  owns(id: string): boolean {
    const d = this.daemons.find((x) => x.id === id);
    return !!d && (!d.account || d.account === this.account) && !d.team && !d.hosted;
  }

  sawJoined() {
    this.joined = null;
    this.emit();
  }

  /** Seen: control forgets it. */
  async sawNotice(id: number) {
    this.notices = this.notices.filter((n) => n.id !== id);
    this.emit();
    await api(`/api/me/notices/${id}/seen`, {}).catch(() => {});
  }

  private myMember(): { account: string; root: string; name: string } {
    // Never "you": teammates see this.
    return { account: this.account, root: this.myRoot(), name: word(this.name || `account-${this.account.slice(0, 6)}`) };
  }

  /** The root a roster lists this account with: control's word for it,
   * or none (aru-141). */
  private myRoot(): string {
    return this.accountRoot ?? NO_ROOT;
  }

  /** Change what other people see (#102). */
  async setName(name: string) {
    const r = await api<{ name: string }>("/api/me/name", { name });
    this.name = r.name;
    this.login = r.name;
    this.emit();
  }

  /** M104: whether the account lets this page send usage counts (`on`:
   * null until asked), and whether this control asks at all. Null until
   * known, and from a control without it. */
  telemetry: PageConsent | null = null;
  /** The card was put away unanswered on this load: asked again next. */
  private telemetryLater = false;
  /** `/api/me/telemetry` has answered (or failed): `telemetry` is known. */
  private telemetryLoaded = false;

  telemetryNotNow() {
    this.telemetryLater = true;
    this.emit();
  }

  async loadTelemetry() {
    this.telemetry = await api<PageConsent>("/api/me/telemetry").catch(() => null);
    this.telemetryLoaded = true;
    this.countIfAllowed();
    this.emit();
  }

  async setTelemetry(on: boolean) {
    this.telemetry = await api<PageConsent>("/api/me/telemetry", { on });
    this.countIfAllowed();
    this.emit();
  }

  /** Whether to show the card: asked by a control that forwards them, not
   * answered, not put away on this load, and not under a test runner. */
  askTelemetry(): boolean {
    const t = this.telemetry;
    return !!t && t.ask && t.on === null && !this.telemetryLater && !automated();
  }

  /** Whether the account's question is out of the way, so a machine's may
   * come (M103): answered, or never asked by this control. Not while the
   * account's card waits, nor after it was put away on this load. */
  telemetryAsked(): boolean {
    const t = this.telemetry;
    return this.telemetryLoaded && !(t?.ask && t.on === null);
  }

  private countIfAllowed() {
    if (this.telemetry?.on) {
      if (!counting()) startCounting(sendPageCounts);
    } else stopCounting();
  }

  async createTeam(name: string) {
    // On control's word (aru-141): control writes the first version.
    await api("/api/teams", { name: name.trim().slice(0, 80) || "team" });
    await this.refresh();
  }

  /** Send the team's next roster, as `change` makes it, on control's word
   * (aru-141), which control takes from an owner signed in here. */
  async changeTeam(team: string, change: (members: Roster["members"]) => Roster["members"], name?: string) {
    const t = this.teams.find((x) => x.team === team);
    if (!t) throw new Error("no such team");
    const prev = t.roster;
    const next: Roster = { ...nextRoster(prev, change, name), by: "", sig: "" };
    // One that changes who the owners are takes this owner's passkey over
    // its bytes (DK7, aru-126).
    const passkey = changesOwners(next, prev) ? await this.confirmOwners(next) : undefined;
    await api(`/api/teams/${team}/roster`, passkey ? { roster: next, passkey } : { roster: next });
    await this.refresh();
  }

  /** This account's passkey over a roster version that changes the team's
   * owners (`Roster::owner_challenge`, DK7): control takes such a version
   * only with it. Asked the way a deploy's approval asks (user verification
   * required, only the account's own passkeys). Call it from a click. */
  private async confirmOwners(r: Roster) {
    if (this.passkeys === 0) throw new Error(OWNERS_NEED_PASSKEY);
    if (typeof PublicKeyCredential === "undefined") throw new Error(OWNERS_NEED_WEBAUTHN);
    const mine = await api<{ passkeys: { id: string }[] }>("/api/me/passkeys").then(
      (x) => x.passkeys,
      () => [],
    );
    return agreeWith({
      challenge: b64u(await ownerChallenge(r)),
      // Control's passkeys are made for the host its page is on.
      rpId: location.hostname,
      userVerification: "required",
      timeout: 5 * 60 * 1000,
      allowCredentials: mine.map((p) => ({ type: "public-key" as const, id: p.id })),
    });
  }

  async admit(team: string, req: Team["requests"][number]) {
    // The role and root the link's proof vouches for, not control's word.
    await this.changeTeam(team, (ms) => [...ms.filter((m) => m.account !== req.account), { account: req.account, root: req.root, role: req.invite.role, name: word(req.name) }]);
  }

  /** An invite link. Presigned unless `askFirst` (or for an owner): whoever
   * opens it is in as soon as they accept. Either kind's one-time key seed
   * goes only into the link's fragment. */
  async invite(team: string, role: TeamRole, askFirst = false): Promise<string> {
    return (await this.makeInvite(team, role, askFirst)).link;
  }

  /** As `invite`, saying whether the link asks an owner first, and why
   * when it does though it wasn't asked to: control makes a presigned one
   * only once every machine checking the team's rosters understands it. */
  async makeInvite(team: string, role: TeamRole, askFirst = false): Promise<MadeInvite> {
    // On control's word (aru-141): control takes it from an owner signed in
    // here.
    return makeInvite({ team, role, askFirst, origin: location.origin, post: (path, body) => api(path, body) });
  }

  /** What a presigned invite link says, as control has it. */
  async showPresigned(team: string, seed: string) {
    const { key } = await inviteKey(seed);
    return api<{ invite: Invite; name: string; pin: TeamPin; roster: Roster }>(`/api/presigned/${team}/${key}`);
  }

  /** Join a team with a presigned invite: write its next version, adding
   * this account, signed by the link's one-time key. */
  async redeem(team: string, seed: string) {
    for (let attempt = 0; ; attempt++) {
      const p = await this.showPresigned(team, seed);
      // The link is control's word (aru-141): control checks it holds it.
      const next = await redeemInvite(p.roster, p.invite, seed, this.myMember());
      try {
        await api(`/api/teams/${team}/roster`, { roster: next });
        break;
      } catch (e) {
        // Someone else joined first: build on their version.
        if (!(e instanceof HttpError && e.status === 409) || attempt >= 2) throw e;
      }
    }
    await this.refresh();
  }

  /** What an Ask me first link says, as control has it. */
  async showInvite(team: string, seed: string) {
    const { key } = await inviteKey(seed);
    return api<{ team: string; name: string; role: TeamRole }>(`/api/invites/${team}/${key}`);
  }

  /** Ask to join with an Ask me first link: its one-time key signs for
   * this account and its root, which owners' pages check (#762). */
  async acceptInvite(team: string, seed: string) {
    const k = await inviteKey(seed);
    const proof = await k.sign(askBody({ team, key: k.key }, this.account, this.myRoot()));
    await api(`/api/invites/${team}/${k.key}/accept`, { proof });
    await this.refresh();
  }

  async rejectRequest(team: string, account: string) {
    await api(`/api/teams/${team}/requests/${account}/reject`, {});
    await this.refresh();
  }

  /** A team's one-click links nobody has used yet (owners only, #134). */
  async presignedInvites(team: string) {
    return (await api<{ invites: PresignedInvite[] }>(`/api/teams/${team}/presigned`)).invites;
  }

  /** Cancel one of them: control refuses it from now on. */
  async cancelPresigned(team: string, key: string) {
    const res = await fetch(`/api/teams/${team}/presigned/${key}`, { method: "DELETE" });
    if (!res.ok && res.status !== 404) {
      const j = (await res.json().catch(() => ({}))) as { error?: string };
      throw new HttpError(res.status, j.error ?? `HTTP ${res.status}`, j);
    }
  }

  /** Lock or unlock a team, on control's word, which machines take
   * (Arugula #1005). */
  async lockTeam(team: string, locked: boolean) {
    await api(`/api/teams/${team}/lock`, { locked });
    await this.refresh();
  }

  /** Labs flags this account set for its machines, and each of its teams'
   * for the team's machines (#347). A flag not named is unset. */
  async labsFlags() {
    return api<LabsFlags>("/api/flags");
  }

  /** Set one of the account's flags, or (an owner) a team's; `null` unsets it. */
  async setLabsFlag(name: string, on: boolean | null, team?: string) {
    return api<{ flags: Record<string, boolean> }>("/api/flags", { name, on, team });
  }

  /** Someone on control, by their login or name: whom to share with. */
  async person(login: string) {
    // No root for someone with no device key (aru-141, #1004): shared with
    // on control's word.
    return api<{ account: string; name: string; root: string | null }>(`/api/people?login=${encodeURIComponent(login)}`);
  }

  /** Hand control a push subscription (M21). Unsigned: control vouches for
   * it to the machines this account may reach (#2307), as the phone apps'.
   * It names no device: a browser has none (#1007). A live one (the
   * desktop app's) is answered with the token it listens with. */
  async subscribePush(sub: { endpoint: string; p256dh: string; auth: string }): Promise<{ listen?: string }> {
    const s = { v: 1, account: this.account, device: "", endpoint: sub.endpoint, p256dh: sub.p256dh, auth: sub.auth, at: Date.now(), sig: "" };
    return api<{ listen?: string }>("/api/push/subscribe", { sub: s });
  }

  async unsubscribePush(endpoint: string) {
    await api("/api/push/unsubscribe", { endpoint });
  }

  /** What the account is pushed about, on every device it turned on. */
  async pushPrefs() {
    return api<PushPrefs>("/api/push/prefs");
  }

  /** Turn some kinds on or off; the rest stay. */
  async setPushPrefs(prefs: Partial<PushPrefs>) {
    return api<PushPrefs>("/api/push/prefs", prefs);
  }

  /** #468: how the account's push subscriptions stand, and whether control
   * has this device's (`endpoint`) and may use it. */
  async pushCheck(endpoint: string | null) {
    return api<PushStanding>("/api/push/check", { endpoint });
  }

  /** #468: a test notification to every subscription the account has. */
  async pushTest(endpoint: string | null) {
    return api<PushStanding>("/api/push/test", { endpoint });
  }

  /** The account's prefs for its pages (hints seen, Tips, What's new:
   * shared/seen.ts). */
  async prefs() {
    return api<Record<string, unknown>>("/api/me/prefs");
  }

  /** Set some (`null` takes one back); the rest stay. `leaving`: as the
   * page goes away, a `keepalive` request, which outlives it. */
  async setPrefs(changes: Record<string, unknown>, leaving = false) {
    return api<Record<string, unknown>>("/api/me/prefs", changes, leaving ? (p, init) => fetch(p, { ...init, keepalive: true }) : fetch);
  }

  /** What the service worker answers notifications to (M29), with
   * machine tokens as this page does. */
  private workerDirectory(): WorkerDaemon[] {
    const ws = this.info.url.replace(/^http/, "ws");
    return this.daemons.map((d) => ({ id: d.id, noise: d.cert.noise, direct: directUrls(d), relay: `${ws}/api/relay/c/${d.id}` }));
  }

  /** How a Client reaches daemon `id`. */
  target(id: string): E2ETarget | undefined {
    const d = this.daemons.find((x) => x.id === id);
    if (!d) return undefined;
    const ws = this.info.url.replace(/^http/, "ws");
    // Every machine shares the page's one socket to the relay (M25).
    const mux = `${ws}/api/relay/m`;
    // M50: blocks on control's block origins, where control serves them.
    const blockDomain = this.info.block_domain;
    const hosted = d.hosted ? { project: d.hosted.project, workspace: d.hosted.workspace } : undefined;
    // aru-141: machine tokens, and the hub's block grants (#1001).
    const tokens = this.machineTokens;
    const blockGrants = this.blockGrants;
    // Arugula #1861: in the desktop app, its own machine through the app,
    // as one of the machine's own windows: asked at each connect, until
    // the app names its machine (#2400).
    return {
      daemon: { id: d.id, noise: d.cert.noise },
      direct: directUrls(d),
      get own() {
        return ownMachine(d.id);
      },
      relay: `${ws}/api/relay/c/${d.id}`,
      mux,
      tokens,
      blockGrants,
      blockDomain,
      hosted,
    };
  }

  /** A read-only link to a session on daemon `id` (M19): a one-off key, its
   * private half only in the link's fragment. */
  async makeLink(request: (m: string, p: string, b?: unknown) => Promise<{ ok: boolean; json<T>(): Promise<T> }>, id: string, session: number, ttlSecs: number, history: boolean): Promise<string> {
    const d = this.daemons.find((x) => x.id === id);
    if (!d) throw new Error("no such machine");
    const kp = await newKeyPair("X25519", true, ["deriveBits"]);
    const seed = new Uint8Array(await crypto.subtle.exportKey("pkcs8", kp.privateKey)).slice(16);
    const pub = new Uint8Array(await crypto.subtle.exportKey("raw", kp.publicKey));
    const res = await request("POST", "/api/links", { session, key: hex(pub), ttl_secs: ttlSecs, history });
    if (!res.ok) throw new Error((await res.json<{ error?: string }>().catch(() => null))?.error ?? "couldn't make a link");
    // UI audit #149: when it ends rides along, so its page can say so (the
    // daemon ends it then either way). A link made before says only that
    // it's read-only.
    const expires = (await res.json<{ expires?: number }>().catch(() => null))?.expires;
    return `${this.info.url}/#link=${d.id}.${d.cert.noise}.${hex(seed)}.${hex(pub)}${typeof expires === "number" ? `.${expires}` : ""}`;
  }

  /** A join's Add: refused, it says which check failed and what to do
   * (#327). */
  private async approving(req: Promise<unknown>) {
    try {
      await req;
    } catch (e) {
      const reason = e instanceof HttpError && typeof e.body.reason === "string" ? e.body.reason : "";
      if (!reason) throw e;
      throw new RefusedError(reason, REFUSED[reason] ?? (e as Error).message);
    }
  }

  /** A daemon's join request, by the code it printed. The code is
   * recomputed from the key control shows, so control can't swap it.
   * `team` is the one it asked for (`--team`), if any. */
  async showJoin(code: string): Promise<JoinRequest> {
    const c = normalizeCode(code);
    if (!c) throw new Error("a code is ten letters and digits");
    const j = await api<JoinRequest>(`/api/joins/${c}`);
    if ((await joinCode(j.cert)) !== c) throw new Error("that request doesn't match its code: not approving it");
    return j;
  }

  /** #1003: add a machine's join in one click, as this signed-in person,
   * with no device's signature: control makes it `team`'s (one I own or
   * edit) or this account's, and its poll answers with where it went. The
   * machine pins no account root; machine tokens reach it (aru-141).
   *
   * Into this account, or into `team`, as its owner's machine also used
   * for the team or, with `teamBox`, as the team's (Arugula #1182). With
   * the join's `secret` (from its link), the Add carries a MAC under it
   * over this account and the machine's keys (`oneClickMac`), which the
   * machine checks before it saves the account: control never sees the
   * secret, and a machine that made one takes no Add without it. */
  async addJoin(code: string, c: Cert, team: string | null = null, teamBox = false, secret: string | null = null) {
    const mac = secret ? await oneClickMac(secret, this.account, c) : null;
    const body = { team, ...(team ? { team_box: teamBox } : {}), ...(mac ? { mac } : {}) };
    await this.approving(api(`/api/joins/${code}/approve`, body));
    await this.refresh();
  }

  /** Whose a machine in a team is (Arugula #1182): the team's, or its
   * owner's, also used for the team. Its owner or the team's owners
   * change it; the machine takes it at its next refresh. */
  async setTeamBox(daemon: string, teamBox: boolean) {
    await api(`/api/daemons/${daemon}/team-box`, { team_box: teamBox });
    await this.refresh();
  }

  /** Teams I can move my machines into (#332), by control's rule
   * (`movesInto`): those I own or edit, but only those I own while they're
   * locked (#1184). */
  addableTeams(): Team[] {
    return this.teams.filter(movesInto);
  }

  /** Move a machine of this account into `team` (one I'm in), or back to
   * the account (null), on control's word (aru-141, #1004), which control
   * takes from the machine's owner on its page. A team's owner takes
   * someone else's machine out of it the same way. */
  async moveDaemon(daemon: string, team: string | null) {
    let pin: TeamPin | null = null;
    if (team) {
      const t = this.addableTeams().find((x) => x.team === team);
      if (!t) throw new Error("only the team's owners and editors add machines to it");
      pin = t.pin;
    }
    await api(`/api/daemons/${daemon}/team`, { team: pin, at: Date.now(), by: "", sig: "" });
    await this.refresh();
  }

  /** Rename a machine (Arugula #500): its owner's, or its team's owners'.
   * Only the display name changes, and `@old` keeps reaching it. Control
   * refuses a name another of the owner's (or the team's) machines has. */
  async renameDaemon(daemon: string, name: string): Promise<string> {
    const r = await api<{ name: string }>(`/api/daemons/${daemon}/name`, { name });
    await this.refresh();
    return r.name;
  }

  /** Turn a daemon's join down: it stops waiting. */
  /** M48: a desktop app asking to sign in as this account (`#app=`):
   * where it asked from, and whether that's this browser's network. An
   * app from before #758 has a code. */
  async showAppLogin(id: string): Promise<AppLogin> {
    // One lookup per page load: the prompt mounts afresh when the page
    // picks a machine (`ControlRoot` is keyed by the client's base), and
    // asking again would put "Looking it up…" back under the person's eyes.
    let p = this.appLogins.get(id);
    if (!p) {
      p = api<AppLogin>(`/api/app-login/${encodeURIComponent(id)}`);
      this.appLogins.set(id, p);
      p.catch(() => this.appLogins.delete(id));
    }
    return p;
  }
  private appLogins = new Map<string, Promise<AppLogin>>();

  /** Allow it: control answers with the app's loopback address, which this
   * browser hands the grant to (only the app on this computer hears it).
   * Since aru-141 (#1004) no certificate goes with it: the app's window
   * reaches machines with tokens, and isn't one of the account's devices.
   * A native app's sign-in (#1247) goes to its callback instead, and only
   * a native app's does: the sheet hands it to the app, whose verifier
   * alone redeems it. */
  async allowAppLogin(id: string, kind?: AppLogin["kind"]): Promise<string> {
    const r = await api<{ redirect: string }>(`/api/app-login/${encodeURIComponent(id)}/allow`, {});
    return followed(r.redirect, id, kind);
  }

  /** Answer a share someone offered: accepted, it's listed and reachable. */
  async answerShare(daemon: string, accept: boolean) {
    await api(`/api/shares/${encodeURIComponent(daemon)}`, { accept });
    this.offers = this.offers.filter((o) => o.daemon !== daemon);
    this.emit();
    if (accept) {
      // The machine fetches this account's certificates when control
      // nudges it; the directory lists it once it lets this account in.
      setTimeout(() => void this.refresh(), 1500);
    }
  }

  async rejectJoin(code: string) {
    await api(`/api/joins/${code}/reject`, {});
  }

  /** Remove one of the account's machines, on the account's word
   * (`DELETE /api/daemons/{id}`, #1017): the machine leaves the directory
   * and the relay, and its key never joins again. */
  async removeMachine(id: string) {
    const res = await fetch(`/api/daemons/${encodeURIComponent(id)}`, { method: "DELETE" });
    if (!res.ok) {
      const j = (await res.json().catch(() => ({}))) as { error?: string; reason?: string };
      throw new HttpError(res.status, refusalOf(res.status, j, `HTTP ${res.status}`), j as Record<string, unknown>);
    }
    await this.refresh();
  }

  async signOut() {
    await api("/auth/logout", {}).catch(() => {});
    location.href = "/";
  }
}

/** `GET /api/projects/{project}/runs/grant` (M211). */
export interface RunGrantView {
  project: string;
  owner: string;
  role: "owner" | "editor" | "viewer";
  grant: { grant: ProjectGrant; body: string; posted_by: string | null; created_at: number } | null;
  past: { grant: ProjectGrant; revoke: GrantRevoke | null; revoked_at: number | null; superseded_at: number | null }[];
  /** The project's live delegation, as the hub says. */
  delegation: string | null;
  /** The grant names another delegation than the live one: sign again. */
  stale: boolean;
  /** The grant expires within two weeks: renew it. */
  renew: boolean;
  workspaces: number;
  offer: boolean;
}
