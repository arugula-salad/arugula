// A headless signed-in browser: what a person's page does on control,
// without a browser, for tests that need someone to approve something. It
// signs in through control's GitHub sign-in (against fakes.ts's GitHub),
// adds machines' joins in one click, and reaches a daemon end to end with
// machine tokens, through control's relay or directly. It holds no device
// keys (#1007): control's word decides who reaches what, as for the page.
// It uses the web client's own e2e code (src/shell/e2e), so it is the
// browser's behaviour, not a copy of it.
//
//   const me = await Device.signIn({ control: "http://127.0.0.1:7690", login: "alice" });
//   await me.approveJoin("ABCDE-FGHIJ.KLMN-PQRS-TVWX-YZ01");
//   const box = await me.waitOnline("box");
//   await me.roundTrip(box.id, "MARKER");
//
// `device-cli.ts` is the same from a shell, keeping the device in a file.
// docs/testing.md describes both.

import { readFileSync, writeFileSync } from "node:fs";
import { joinCode, oneClickMac, splitJoinCode, type Cert } from "../src/shell/e2e/cert.ts";
import { E2ESocket } from "../src/shell/e2e/channel.ts";
import type { WakeSaid } from "../src/shell/e2e/relaymux.ts";
import { fromHub } from "../src/shell/blocks/through-control.ts";
import { controlBlockGrants, controlTokens, NoTokenError, type MachineTokens } from "../src/shell/e2e/machine-token.ts";
import type { Delegation, DelegationRevoke, HostedProof } from "../src/shell/e2e/hosted.ts";
import { expiresIn, GRANT_DAYS, grantBody, grantRevokeBody, newGrant, newGrantRevoke, passkeyChallenge, type ProjectGrant } from "../src/shell/e2e/run-grant.ts";
import { approvalBody, DEFAULT_LIFE_MS } from "../src/shell/e2e/deploy.ts";
import { askBody, askOk, inviteKey, NO_ROOT, word, type AskInvite, type Roster, type TeamPin, type TeamRole } from "../src/shell/e2e/team.ts";
import { makeInvite, nextRoster } from "../src/shared/team-roster.ts";

const subtle = globalThis.crypto.subtle;

/** The Origin a block's channel sends (`preview`): Node's WebSocket sends
 * none, and control's relay on a block origin wants the block's own. The
 * block channel's code takes the WebSocket class when it's first imported,
 * so this one stays in place, and a socket made with headers of its own
 * (`connect`, `routed`) keeps them. */
const blockHeaders: { origin?: string } = {};
{
  const Native = globalThis.WebSocket;
  globalThis.WebSocket = class extends Native {
    constructor(u: string | URL, p?: string | string[]) {
      super(u, (p ?? (blockHeaders.origin ? { headers: { origin: blockHeaders.origin } } : undefined)) as string[]);
    }
  } as typeof WebSocket;
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export interface DeviceOptions {
  /** Control's public URL, as it knows itself (its `--public-url`). Sent as
   * the Origin, and where requests go unless `via` says otherwise. */
  control: string;
  /** Where requests for a URL prefix really go, for a control or fake
   * GitHub whose public URL the test can't reach as written (a container's
   * address): `{ "http://10.229.80.10:8080": "http://127.0.0.1:22980" }`. */
  via?: Record<string, string>;
}

export interface SignInOptions extends DeviceOptions {
  /** Who the fake GitHub signs in [default: "stranger"]. */
  login?: string;
  /** What this browser calls itself in tests' output [default: "laptop"]. */
  name?: string;
}

/** A daemon as control's directory lists it: its Noise key (#994), or a
 * hosted machine's in its certificate. */
export interface Listed {
  id: string;
  name: string;
  online: boolean;
  urls: string[];
  noise?: string;
  hosted?: HostedProof;
}

/** What `save` writes and `load` reads: the session and the account. Test
 * data only: it holds a usable session. */
interface Saved {
  control: string;
  via: Record<string, string>;
  cookie: string;
  account: string;
  login: string;
  root: string;
  name: string;
  /** A software passkey (M219's testnet): its credential id, the RP id it
   * was made for, and its Ed25519 key. */
  passkey?: { id: string; rpId: string; key: JsonWebKey; pub: string };
}

/** base64url, no padding, as WebAuthn writes it. */
const b64url = (b: Uint8Array) => Buffer.from(b).toString("base64url");
const sha256 = async (b: Uint8Array | string) =>
  new Uint8Array(await subtle.digest("SHA-256", typeof b === "string" ? new TextEncoder().encode(b) : b));

/** CBOR, the little a `none` attestation needs: unsigned and negative
 * integers, byte and text strings, and maps (as pairs, in order). */
type Cbor = number | string | Uint8Array | [Cbor, Cbor][];
function cbor(v: Cbor): Uint8Array {
  const head = (major: number, n: number): number[] =>
    n < 24 ? [(major << 5) | n] : n < 256 ? [(major << 5) | 24, n] : [(major << 5) | 25, n >> 8, n & 255];
  if (typeof v === "number") return new Uint8Array(v >= 0 ? head(0, v) : head(1, -1 - v));
  if (typeof v === "string") {
    const b = new TextEncoder().encode(v);
    return new Uint8Array([...head(3, b.length), ...b]);
  }
  if (v instanceof Uint8Array) return new Uint8Array([...head(2, v.length), ...v]);
  const parts = v.flatMap(([k, x]) => [...cbor(k), ...cbor(x)]);
  return new Uint8Array([...head(5, v.length), ...parts]);
}

export class Device {
  readonly control: string;
  readonly via: Record<string, string>;
  /** The session cookie (`ilg_session=…`). */
  cookie = "";
  /** The account's id on control, and the GitHub login it signed in as. */
  account = "";
  login = "";
  /** The root a roster lists this account with: control's word for it, or
   * none (`NO_ROOT`, aru-141), as the page's `myRoot` says. */
  root = NO_ROOT;
  name = "";
  /** A software passkey, once `addPasskey` made one. */
  passkey?: { id: string; rpId: string; key: CryptoKey; pub: string };

  private constructor(opts: DeviceOptions) {
    this.control = opts.control.replace(/\/$/, "");
    this.via = opts.via ?? {};
  }

  /** Sign in, as a browser does: nothing more to enroll or approve. */
  static async signIn(opts: SignInOptions): Promise<Device> {
    const d = new Device(opts);
    await d.session(opts.login ?? "stranger");
    d.name = opts.name ?? "laptop";
    const me = await d.api<{ account: string; login: string; root?: string | null }>("/api/me");
    d.account = me.account;
    d.login = me.login;
    d.root = me.root ?? NO_ROOT;
    return d;
  }

  /** Sign in again with the same keys (a new session): after control
   * restarted with a fresh database, say, or to switch who's signed in. */
  async session(login = this.login || "stranger"): Promise<void> {
    let url = `${this.control}/auth/github?next=/`;
    const jar: Record<string, string> = {};
    for (let i = 0; i < 6; i++) {
      // The fake GitHub signs in whoever the authorize URL names.
      const u = new URL(url);
      if (u.pathname === "/login/oauth/authorize") u.searchParams.set("login", login);
      const res = await fetch(this.reach(u.href), {
        redirect: "manual",
        headers: { cookie: Object.entries(jar).map(([k, v]) => `${k}=${v}`).join("; ") },
      });
      for (const c of res.headers.getSetCookie()) {
        const [kv] = c.split(";");
        const at = kv.indexOf("=");
        jar[kv.slice(0, at)] = kv.slice(at + 1);
      }
      const loc = res.headers.get("location");
      if (!loc) {
        if (!jar.ilg_session) throw new Error(`signing in as ${login}: ${res.status} ${(await res.text()).slice(0, 200)}`);
        break;
      }
      url = new URL(loc, url).href;
    }
    if (!jar.ilg_session) throw new Error(`signing in as ${login}: no session cookie`);
    this.cookie = `ilg_session=${jar.ilg_session}`;
  }

  /** A URL as this test can reach it (`via`). */
  reach(url: string): string {
    for (const [from, to] of Object.entries(this.via)) if (url.startsWith(from)) return to + url.slice(from.length);
    return url;
  }

  /** `fetch`, as this browser's session: its cookie and Origin, through
   * `via`. */
  send(path: string, init: RequestInit = {}): Promise<Response> {
    const url = path.startsWith("http") ? path : this.control + path;
    const headers = { cookie: this.cookie, origin: this.control, ...(init.headers as Record<string, string> | undefined) };
    return fetch(this.reach(url), { ...init, headers });
  }

  /** Control's API as this browser's session: GET without a body, POST
   * with one. Throws with control's status and error on anything but 2xx. */
  async api<T>(path: string, body?: unknown, method?: string): Promise<T> {
    const res = await this.send(path, {
      method: method ?? (body === undefined ? "GET" : "POST"),
      headers: body === undefined ? {} : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const j = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(`${path}: ${res.status} ${JSON.stringify(j)}`);
    return j as T;
  }

  /** Machine tokens from control (aru-141), as the page asks them. */
  tokens(): MachineTokens {
    return controlTokens(this.control, (i, o) => this.send(String(i), o));
  }

  /** Add a daemon's join code (what `arugulad join` prints after `#join=`,
   * the whole of it) in one click, as the page's Add does (#1003): the code
   * must be the one the waiting daemon's key gives. With the join secret
   * after it (#760, `CODE.SECRET`), the Add carries the MAC under it, which
   * the daemon checks. With `team` (one this account owns or edits), into
   * that team. Returns the daemon's certificate as it asked. */
  async approveJoin(whole: string, team?: string): Promise<Cert> {
    const parts = splitJoinCode(whole);
    if (!parts) throw new Error(`${whole} isn't a join code`);
    const { code, secret } = parts;
    const shown = await this.api<{ cert: Cert }>(`/api/joins/${code}`);
    const want = await joinCode(shown.cert);
    if (want !== code) throw new Error(`the daemon waiting on ${code} has a key whose code is ${want}`);
    const mac = secret ? await oneClickMac(secret, this.account, shown.cert) : null;
    await this.api(`/api/joins/${code}/approve`, { team: team ?? null, ...(mac ? { mac } : {}) });
    return shown.cert;
  }

  /** Remove a machine from the account, as the page's Remove does: on
   * control's word (Arugula #1017). */
  async revoke(id: string): Promise<void> {
    await this.api(`/api/daemons/${encodeURIComponent(id)}`, undefined, "DELETE");
  }

  // ---- teams (M19), as the page's owner does them

  /** A team this account is in, as control lists it. */
  async team(id: string): Promise<{
    team: string;
    pin: TeamPin;
    roster: Roster;
    requests: { account: string; root: string; name: string; role: TeamRole; invite?: AskInvite; proof?: string }[];
  }> {
    const { teams } = await this.api<{ teams: Awaited<ReturnType<Device["team"]>>[] }>("/api/teams");
    const t = teams.find((x) => x.team === id);
    if (!t) throw new Error(`this account isn't in team ${id}`);
    return t;
  }

  /** A new team with this account its owner, on control's word (aru-141),
   * as the page's Make a team… does. Returns its id. */
  async createTeam(name: string): Promise<string> {
    const { team } = await this.api<{ team: string }>("/api/teams", { name });
    return team;
  }

  /** An Ask me first invite (the owner admits whoever accepts it), on
   * control's word: the seed of its one-time key, what
   * `#askinvite=TEAM.SEED` carries (#762). */
  async invite(team: string, role: TeamRole = "editor"): Promise<string> {
    const made = await makeInvite({ team, role, askFirst: true, origin: this.control, post: (path, body) => this.api(path, body) });
    return /#askinvite=[0-9a-f]+\.([0-9a-f]+)/.exec(made.link)![1];
  }

  /** Accept an invite by its seed (or a whole `#askinvite=` link): this
   * account asks to join, with the one-time key's proof. */
  async acceptInvite(team: string, seed: string): Promise<void> {
    const k = await inviteKey(/#askinvite=[0-9a-f]+\.([0-9a-f]+)/.exec(seed)?.[1] ?? seed);
    const proof = await k.sign(askBody({ team, key: k.key }, this.account, this.root));
    await this.api(`/api/invites/${team}/${k.key}/accept`, { proof });
  }

  /** Admit everyone who asked: the next roster, on control's word, as an
   * owner's page sends it. Not one that makes someone an owner (that takes
   * a passkey over its bytes, DK7). */
  async admitAll(team: string): Promise<number> {
    const t = await this.team(team);
    // As an owner's page does (#762): only those the link vouches for.
    const ok: (typeof t.requests[number] & { invite: AskInvite })[] = [];
    for (const r of t.requests) if (r.invite && (await askOk(t.roster, r))) ok.push({ ...r, invite: r.invite });
    if (!ok.length) return 0;
    const asked = new Set(ok.map((r) => r.account));
    const next = nextRoster(t.roster, (ms) => [
      ...ms.filter((m) => !asked.has(m.account)),
      ...ok.map((r) => ({ account: r.account, root: r.root, role: r.invite.role, name: word(r.name) })),
    ]);
    await this.api(`/api/teams/${team}/roster`, { roster: { ...next, by: "", sig: "" } });
    return ok.length;
  }

  /** The account's own machines, as the directory lists them, by id. */
  async machines(): Promise<Map<string, Listed>> {
    const mine = (await this.directory()).filter((d) => !d.hosted && d.noise);
    return new Map(mine.map((d) => [d.id, d]));
  }

  // ---- hosted machines (M178), as an owner's page and a member's do

  /** This account's project: its own, or a team's (by team id). */
  async project(team?: string): Promise<{ id: string; owner: string }> {
    const { projects } = await this.api<{ projects: { id: string; team: { id: string } | null }[] }>("/api/projects");
    const p = projects.find((x) => (team ? x.team?.id === team : !x.team));
    if (!p) throw new Error(`no project for ${team ? `team ${team}` : "this account"}`);
    return { id: p.id, owner: team ? `team:${team}` : `account:${this.account}` };
  }

  /** Register a software passkey on the account (M219's testnet: an
   * authenticator that verifies the user, Ed25519, `none` attestation),
   * through control's own WebAuthn routes, as a browser would. */
  async addPasskey(): Promise<{ id: string }> {
    const opts = await this.api<{ challenge: string; rp: { id: string } }>("/auth/passkey/register", {});
    const pair = (await subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"])) as CryptoKeyPair;
    const pub = new Uint8Array(await subtle.exportKey("raw", pair.publicKey));
    const cred = crypto.getRandomValues(new Uint8Array(16));
    const cose = cbor([[1, 1], [3, -8], [-1, 6], [-2, pub]]);
    const flags = 0x01 | 0x04 | 0x40;
    const authData = new Uint8Array([
      ...(await sha256(opts.rp.id)), flags, 0, 0, 0, 0, ...new Uint8Array(16), 0, cred.length, ...cred, ...cose,
    ]);
    const clientData = JSON.stringify({ type: "webauthn.create", challenge: opts.challenge, origin: this.control });
    const att = cbor([["fmt", "none"], ["attStmt", []], ["authData", authData]]);
    const id = b64url(cred);
    // The account's first passkey, as the page adds it (#2306): no device
    // signs for it.
    await this.api("/auth/passkey/register/finish", {
      id,
      clientDataJSON: b64url(new TextEncoder().encode(clientData)),
      attestationObject: b64url(att),
    });
    this.passkey = { id, rpId: opts.rp.id, key: pair.privateKey, pub: Buffer.from(pub).toString("hex") };
    return { id };
  }

  /** The passkey's assertion over `challenge` (base64url), user verified. */
  async assert(challenge: string): Promise<{ id: string; clientDataJSON: string; authenticatorData: string; signature: string }> {
    if (!this.passkey) throw new Error("this device has no passkey: passkey-add first");
    const data = new Uint8Array([...(await sha256(this.passkey.rpId)), 0x05, 0, 0, 0, 0]);
    const clientData = new TextEncoder().encode(JSON.stringify({ type: "webauthn.get", challenge, origin: this.control }));
    const msg = new Uint8Array([...data, ...(await sha256(clientData))]);
    const sig = new Uint8Array(await subtle.sign("Ed25519", this.passkey.key, msg));
    return { id: this.passkey.id, clientDataJSON: b64url(clientData), authenticatorData: b64url(data), signature: b64url(sig) };
  }

  /** As an owner, make an environment (M217) in the account's project, or
   * TEAM's, with `driver` and the names of its secrets. */
  async environment(name: string, driver: string, secrets: string[], team?: string): Promise<{ environment: string; project: string }> {
    const p = await this.project(team);
    const e = await this.api<{ id: string }>(`/api/projects/${p.id}/environments`, { name, driver, secret_names: secrets });
    return { environment: e.id, project: p.id };
  }

  /** As an owner, make an environment with a driver's settings (M220,
   * M233) and no secrets. */
  async environmentWith(name: string, driver: string, settings: Record<string, string>, team?: string): Promise<{ environment: string; project: string }> {
    const p = await this.project(team);
    const e = await this.api<{ id: string }>(`/api/projects/${p.id}/environments`, { name, driver, secret_names: [], settings });
    return { environment: e.id, project: p.id };
  }

  /** Mint an agent grant token (M230) over the account's project, or
   * TEAM's, with `powers`: the token, shown once. */
  async agentToken(name: string, powers: string[], team?: string): Promise<{ token: string; id: string; project: string }> {
    const p = await this.project(team);
    const m = await this.api<{ token: string; agent_token: { id: string } }>("/api/agent-tokens", { name, projects: [p.id], powers });
    return { token: m.token, id: m.agent_token.id, project: p.id };
  }

  /** As an owner, set one of an environment's secrets (M219). */
  async environmentSecret(env: string, name: string, value: string): Promise<{ set: boolean }> {
    return this.api<{ set: boolean }>(`/api/environments/${env}/secrets/${name}`, { value });
  }

  /** Plan a deploy of commit REF from WHERE to an environment, and ask
   * for its approval: its id and operation hash. */
  async planDeploy(env: string, ref: string, where: string, team?: string): Promise<{ deploy: string; op: string; state: string }> {
    const p = await this.project(team);
    // The platform makes the plan: its driver's (M219).
    const d = await this.api<{ id: string }>(`/api/projects/${p.id}/deploys`, { environment: env, source: { kind: "commit", ref, where } });
    const r = await this.api<{ id: string; state: string; operation: { hash: string } }>(`/api/deploys/${d.id}/request`, {});
    return { deploy: r.id, op: r.operation.hash, state: r.state };
  }

  /** As an owner, approve a deploy once: one passkey assertion over the
   * approval's own bytes (approval v2, #1943), as a phone does. */
  async approveDeploy(id: string, lifeMs = DEFAULT_LIFE_MS): Promise<{ deploy: string; state: string }> {
    const d = await this.api<{ operation: { hash: string } }>(`/api/deploys/${id}`);
    const a = { v: 2 as const, deploy: id, op: d.operation.hash, account: this.account, decision: "once" as const, expires: Date.now() + lifeMs };
    const passkey = await this.assert(b64url(await sha256(approvalBody(a))));
    const r = await this.api<{ id: string; state: string }>(`/api/deploys/${id}/approve`, { op: a.op, expires: a.expires, passkey });
    return { deploy: r.id, state: r.state };
  }

  /** A deploy as its members read it. */
  async deploy(id: string): Promise<{ state: string; run: string | null; events: { kind: string }[] }> {
    return this.api(`/api/deploys/${id}`);
  }

  /** As an owner, grant the project's standing grant for runs (M211) under
   * its live delegation, as control's page does: one passkey assertion over
   * its bytes (grant v2, #1953), for GRANT_DAYS. Control makes the
   * project's delegation itself once a hosted workspace's box enrolls
   * (aru-141), and lists it with the owners' (Arugula #2310). */
  async signRunGrant(team?: string): Promise<{ project: string; grant: string }> {
    const p = await this.project(team);
    type Listed = { delegation: Delegation; revoke: DelegationRevoke | null; ended?: boolean };
    const { key, delegations } = await this.api<{ key: string; delegations: Listed[] }>("/api/hosted/delegations");
    const live = delegations.find((x) => x.delegation.project === p.id && x.delegation.owner === p.owner && x.delegation.key === key && !x.revoke && !x.ended);
    if (!live) throw new Error(`project ${p.id} has no live delegation`);
    const made = Date.now();
    const g = await newGrant(live.delegation, this.account, expiresIn(GRANT_DAYS, made), undefined, made);
    const grant = { ...g, passkey: await this.assert(b64url(await passkeyChallenge(grantBody(g)))) };
    await this.api(`/api/projects/${p.id}/runs/grant`, { grant });
    return { project: p.id, grant: grant.id };
  }

  /** As an owner, revoke the project's standing grant; `stop`: the runs
   * going stop too. */
  async revokeRunGrant(team?: string, stop = false): Promise<{ project: string; grant: string; told: number }> {
    const p = await this.project(team);
    const v = await this.api<{ grant: { grant: ProjectGrant } | null }>(`/api/projects/${p.id}/runs/grant`);
    if (!v.grant) throw new Error(`project ${p.id} has no standing grant`);
    // A v3 revoke (#1953): the account's passkey over its bytes.
    const unsigned = newGrantRevoke(p.id, v.grant.grant.delegation, stop ? "stop" : "finish", this.account);
    const revoke = { ...unsigned, passkey: await this.assert(b64url(await passkeyChallenge(grantRevokeBody(unsigned)))) };
    const r = await this.api<{ told: number }>(`/api/projects/${p.id}/runs/grant/revoke`, { revoke });
    return { project: p.id, grant: v.grant.grant.id, told: r.told };
  }

  /** Start a run of `argv` on a hosted workspace of the account's project,
   * or TEAM's (M214's start by hand; under the live grant, M211): its id. */
  async startRun(workspace: string, argv: string[], team?: string, directory?: string): Promise<{ run: string; state: string }> {
    const p = await this.project(team);
    const r = await this.api<{ id: string; state: string }>(`/api/projects/${p.id}/runs`, { workspace, argv, directory });
    return { run: r.id, state: r.state };
  }

  /** Start an agent run (M212): Claude Code with `instruction`, headless. */
  async startAgentRun(workspace: string, instruction: string, team?: string): Promise<{ run: string; state: string }> {
    const p = await this.project(team);
    const r = await this.api<{ id: string; state: string }>(`/api/projects/${p.id}/runs`, { workspace, instruction });
    return { run: r.id, state: r.state };
  }

  /** A hosted machine as the directory lists it here, with its proof. */
  async hostedEntry(id: string): Promise<(Listed & { team: string | null; hosted: HostedProof }) | undefined> {
    const all = (await this.api<{ daemons: (Listed & { team: string | null })[] }>("/api/directory")).daemons;
    const d = all.find((x) => x.id === id || x.name === id);
    return d?.hosted ? (d as Listed & { team: string | null; hosted: HostedProof }) : undefined;
  }

  /** Whether control's relay routes this device's person to `id`: the
   * socket opens (control spliced it), or it doesn't. */
  async routed(id: string, timeoutMs = 5000): Promise<boolean> {
    const url = `${this.reach(this.control).replace(/^http/, "ws")}/api/relay/c/${id}`;
    const Ws = globalThis.WebSocket as unknown as new (u: string, o: unknown) => WebSocket;
    const ws = new Ws(url, { headers: { cookie: this.cookie, origin: this.control } });
    try {
      return await new Promise<boolean>((res) => {
        const t = setTimeout(() => res(false), timeoutMs);
        ws.onopen = () => (clearTimeout(t), res(true));
        ws.onerror = () => (clearTimeout(t), res(false));
      });
    } finally {
      ws.close();
    }
  }

  /** M186: what a browser block shows of a port on daemon `id`, as a
   * block's frame on control's page loads it. With `port`, this browser
   * opens a port block there over its own channel (learning the block's
   * site key); with `block`, it uses one already open (an outsider's try:
   * the daemon's Noise key from `noise`). Then it asks the hub for a block
   * grant for a one-off key (#1001), opens the block's channel through
   * control's relay on the block's own origin (`origin(siteKey)`, reached
   * as `reach` says), and fetches `path`. Returns the block, the status and
   * body, or the refusal: the daemon's code, or `hub:STATUS` when the hub
   * gives no grant. */
  async preview(
    id: string,
    o: { port?: number; block?: { id: string; siteKey: string }; noise?: string; origin: (siteKey: string) => string; path?: string; timeoutMs?: number },
  ): Promise<{ block: string; siteKey: string; status?: number; body?: string; refused?: string }> {
    const timeoutMs = o.timeoutMs ?? 20_000;
    let block = o.block;
    let noise = o.noise;
    if (o.port !== undefined) {
      const sock = await this.connect(id);
      try {
        const texts: string[] = [];
        sock.onText = (t) => texts.push(t);
        sock.start();
        const until = Date.now() + timeoutMs;
        while (!texts.some((t) => t.includes('"hello"'))) {
          if (Date.now() > until) throw new Error("no hello from the daemon");
          await sleep(100);
        }
        const before = texts.length;
        const r = await sock.request("POST", "/api/blocks", { type: "browser", config: { port: o.port, path: "/" }, split: null }, timeoutMs);
        if (!r.ok) throw new Error(`opening a port block: ${r.status} ${await r.text()}`);
        const pane = String(((await r.json()) as { block: number }).block);
        // The block's state, with its site key, comes on the channel.
        const re = /"site_key":"([0-9a-f]{16,61})"/;
        while (!block) {
          const hit = texts.slice(before).map((t) => re.exec(t)).findLast(Boolean);
          if (hit) block = { id: pane, siteKey: hit[1] };
          else if (Date.now() > until) throw new Error(`no site key for block ${pane}`);
          else await sleep(100);
        }
        noise = await this.noiseOf(id);
      } finally {
        sock.close();
      }
    }
    if (!block || !noise) throw new Error("a port or a block, and the daemon's Noise key");
    const origin = o.origin(block.siteKey);
    blockHeaders.origin = origin;
    const { BlockChannel, Refused } = await import("../src/shell/block/channel.ts");
    const grants = controlBlockGrants(this.control, (i, init) => this.send(String(i), init));
    let creds;
    try {
      creds = await fromHub(grants, { id, noise }, block.id, "relay");
    } catch (e) {
      if (e instanceof NoTokenError) return { block: block.id, siteKey: block.siteKey, refused: `hub:${e.status}` };
      throw e;
    }
    const url = `${origin.replace(/^http/, "ws")}/.arugula/relay?d=${encodeURIComponent(id)}`;
    try {
      const ch = await BlockChannel.connect(url, creds, timeoutMs);
      try {
        const res = await ch.fetch("GET", o.path ?? "/", [["accept", "text/html"]], new Uint8Array());
        const body = await new Response(res.body).text();
        return { block: block.id, siteKey: block.siteKey, status: res.head.status, body };
      } finally {
        ch.close();
      }
    } catch (e) {
      if (e instanceof Refused) return { block: block.id, siteKey: block.siteKey, refused: e.code };
      throw e;
    }
  }

  async directory(): Promise<Listed[]> {
    return (await this.api<{ daemons: Listed[] }>("/api/directory")).daemons;
  }

  /** Wait until the directory lists a daemon (by name or id) as online. */
  async waitOnline(daemon: string, timeoutMs = 30_000): Promise<Listed> {
    const until = Date.now() + timeoutMs;
    let seen: Listed | undefined;
    for (;;) {
      seen = (await this.directory()).find((d) => d.id === daemon || d.name === daemon);
      if (seen?.online) return seen;
      if (Date.now() > until) throw new Error(`${daemon} isn't online after ${timeoutMs / 1000}s: ${JSON.stringify(seen ?? "not listed")}`);
      await sleep(250);
    }
  }

  /** A daemon's Noise key as the directory gives it to this account
   * (#994), or a hosted machine's from its certificate: none for one it
   * doesn't list. */
  async noiseOf(daemonId: string): Promise<string | undefined> {
    const d = (await this.directory()).find((x) => x.id === daemonId);
    return (d?.noise ?? d?.hosted?.cert.noise)?.toLowerCase();
  }

  /** An end-to-end socket to a daemon control lists for this account:
   * through control's relay, or `direct` (its own `/e2e` URL), with a
   * machine token for each try, as the page opens one (aru-141). */
  async connect(daemonId: string, direct?: string, timeoutMs = 5000, how: { mux?: boolean; wake?: boolean; onWake?: (w: WakeSaid) => void } = {}): Promise<E2ESocket> {
    const noise = await this.noiseOf(daemonId);
    if (!noise) throw new Error(`control lists no daemon ${daemonId} for this account`);
    const ws = this.reach(this.control).replace(/^http/, "ws");
    const url = direct ?? `${ws}/api/relay/c/${daemonId}`;
    const headers = direct ? {} : { cookie: this.cookie, origin: this.control };
    const orig = globalThis.WebSocket;
    // Node's WebSocket (undici) takes headers as a second argument; the
    // socket is made synchronously inside connect, so swapping the global
    // for the call is enough.
    globalThis.WebSocket = class extends orig {
      constructor(u: string | URL) {
        super(u, { headers } as unknown as string[]);
      }
    } as typeof WebSocket;
    // M182: as the page does, a channel in the shared socket, which can
    // ask to wake a hosted machine that's asleep.
    const mux = how.mux && !direct ? `${ws}/api/relay/m` : undefined;
    try {
      return await E2ESocket.connect([{ url, timeoutMs, mux, wake: how.wake, onWake: how.onWake }], { id: daemonId, noise }, this.tokens());
    } finally {
      globalThis.WebSocket = orig;
    }
  }

  /** Open a machine as the page does (M182): through the shared socket,
   * asking to wake it if `wake`, then its hello and its first pane's
   * screen. How long each took from the open (ms), and what control said
   * of a hosted machine's box. */
  async open(daemonId: string, opts: { wake?: boolean; timeoutMs?: number } = {}): Promise<{ hello: number; ready: number; said: string[] }> {
    const said: string[] = [];
    const t0 = performance.now();
    const sock = await this.connect(daemonId, undefined, opts.timeoutMs ?? 15_000, { mux: true, wake: opts.wake ?? true, onWake: (w) => said.push(w.state) });
    try {
      const texts: string[] = [];
      let screen = false;
      sock.onText = (t) => texts.push(t);
      sock.onBinary = (b) => {
        if (b[0] === 1 || b[0] === 2) screen = true;
      };
      sock.start();
      const until = Date.now() + (opts.timeoutMs ?? 15_000);
      const wait = async (what: string, ok: () => boolean) => {
        while (!ok()) {
          if (Date.now() > until) throw new Error(`timed out waiting for ${what}`);
          await sleep(5);
        }
      };
      await wait("the daemon's hello", () => texts.some((t) => t.includes('"hello"')));
      const hello = performance.now() - t0;
      const pane: number | undefined = JSON.parse(texts.find((t) => t.includes('"hello"'))!).state?.panes?.[0]?.id;
      if (pane !== undefined) {
        sock.sendText(JSON.stringify({ type: "attach", panes: [{ pane, offset: null }] }));
        await wait("its first pane's screen", () => screen);
      }
      return { hello: Math.round(hello), ready: Math.round(performance.now() - t0), said };
    } finally {
      sock.close();
    }
  }

  /** The daemon's panes, from its hello over the relay, without touching
   * them (typing would make this device their driver). */
  async panes(daemonId: string, timeoutMs = 15_000): Promise<number[]> {
    const sock = await this.connect(daemonId);
    try {
      let hello: { state?: { panes?: { id: number }[] } } | undefined;
      sock.onText = (t) => {
        if (!hello && t.includes('"hello"')) hello = JSON.parse(t);
      };
      sock.start();
      const until = Date.now() + timeoutMs;
      while (!hello) {
        if (Date.now() > until) throw new Error("no hello from the daemon");
        await sleep(100);
      }
      return (hello.state?.panes ?? []).map((p) => p.id);
    } finally {
      sock.close();
    }
  }

  /** A pane's text (`GET /api/panes/<pane>/capture`), over the relay,
   * without typing into it. */
  async capture(daemonId: string, pane: number, timeoutMs = 15_000): Promise<string> {
    const sock = await this.connect(daemonId);
    try {
      let hello = false;
      sock.onText = (t) => {
        if (t.includes('"hello"')) hello = true;
      };
      sock.start();
      const until = Date.now() + timeoutMs;
      while (!hello) {
        if (Date.now() > until) throw new Error("no hello from the daemon");
        await sleep(100);
      }
      const r = await sock.request("GET", `/api/panes/${pane}/capture?format=text`, undefined, timeoutMs);
      if (!r.ok) throw new Error(`capture of pane ${pane}: ${r.status}`);
      return await r.text();
    } finally {
      sock.close();
    }
  }

  /** Type `echo <marker>-$((6*7))` into the daemon's first pane and wait
   * for `<marker>-42` to come back: a pane reached and working, both ways.
   * Returns what the pane printed. Through the relay unless `direct`. */
  async roundTrip(daemonId: string, marker: string, opts: { direct?: string; timeoutMs?: number } = {}): Promise<string> {
    const sock = await this.connect(daemonId, opts.direct);
    try {
      const texts: string[] = [];
      let out = "";
      sock.onText = (t) => texts.push(t);
      sock.onBinary = (b) => {
        if (b[0] === 1 || b[0] === 2) out += new TextDecoder().decode(b.subarray(13));
      };
      sock.start();
      const until = Date.now() + (opts.timeoutMs ?? 15_000);
      const wait = async (what: string, ok: () => boolean) => {
        while (!ok()) {
          if (Date.now() > until) throw new Error(`timed out waiting for ${what}; the pane showed ${JSON.stringify(out.slice(-300))}`);
          await sleep(100);
        }
      };
      await wait("the daemon's hello", () => texts.some((t) => t.includes('"hello"')));
      const hello = JSON.parse(texts.find((t) => t.includes('"hello"'))!);
      const pane: number | undefined = hello.state?.panes?.[0]?.id;
      if (pane === undefined) throw new Error("the daemon has no panes");
      sock.sendText(JSON.stringify({ type: "attach", panes: [{ pane, offset: null }] }));
      const input = new TextEncoder().encode(`echo ${marker}-$((6*7))\n`);
      const frame = new Uint8Array(13 + input.length);
      frame[0] = 3;
      new DataView(frame.buffer).setUint32(1, pane);
      frame.set(input, 13);
      sock.sendBinary(frame);
      await wait(`${marker}-42`, () => out.includes(`${marker}-42`));
      return out;
    } finally {
      sock.close();
    }
  }

  /** Watch pane `pane` of a daemon over control's relay, end to end, as
   * a phone does, until its output shows `text`: what it showed. */
  async watch(daemonId: string, pane: number, text: string, timeoutMs = 15_000): Promise<string> {
    const sock = await this.connect(daemonId);
    try {
      const texts: string[] = [];
      let out = "";
      sock.onText = (t) => texts.push(t);
      sock.onBinary = (b) => {
        if ((b[0] === 1 || b[0] === 2) && new DataView(b.buffer, b.byteOffset).getUint32(1) === pane) {
          out += new TextDecoder().decode(b.subarray(13));
        }
      };
      sock.start();
      const until = Date.now() + timeoutMs;
      while (!texts.some((t) => t.includes('"hello"'))) {
        if (Date.now() > until) throw new Error("no hello from the daemon");
        await sleep(100);
      }
      sock.sendText(JSON.stringify({ type: "attach", panes: [{ pane, offset: null }] }));
      while (!out.includes(text)) {
        if (Date.now() > until) throw new Error(`pane ${pane} didn't show ${text}; it showed ${JSON.stringify(out.slice(-300))}`);
        await sleep(100);
      }
      return out;
    } finally {
      sock.close();
    }
  }

  /** Keep this browser in a file (session and account), for a test that
   * runs in steps. */
  async save(file: string): Promise<void> {
    const jwk = (k: CryptoKey) => subtle.exportKey("jwk", k);
    const s: Saved = {
      control: this.control,
      via: this.via,
      cookie: this.cookie,
      account: this.account,
      login: this.login,
      root: this.root,
      name: this.name,
      passkey: this.passkey && { id: this.passkey.id, rpId: this.passkey.rpId, pub: this.passkey.pub, key: await jwk(this.passkey.key) },
    };
    writeFileSync(file, JSON.stringify(s, null, 2), { mode: 0o600 });
  }

  static async load(file: string): Promise<Device> {
    const s = JSON.parse(readFileSync(file, "utf8")) as Saved;
    const d = new Device({ control: s.control, via: s.via });
    Object.assign(d, { cookie: s.cookie, account: s.account, login: s.login, root: s.root, name: s.name });
    if (s.passkey) {
      const key = await subtle.importKey("jwk", s.passkey.key, { name: "Ed25519" }, true, ["sign"]);
      d.passkey = { id: s.passkey.id, rpId: s.passkey.rpId, pub: s.passkey.pub, key };
    }
    return d;
  }
}
