// The hub's teams as Team and billing changes them in place (Members,
// Machines): `GET /api/teams`, each with its roster, pin, lock and who
// waits on an Ask me first link. Every change here is control's word
// (aru-141), unsigned: no device key is on this page.

import { useEffect, useState } from "preact/hooks";
import { platformFetch } from "../../shared/maintenance";
import type { AskInvite, Roster, TeamPin, TeamRole } from "../../shared/team-roster";

/** A team as `GET /api/teams` has it: what this page reads of it. */
export interface HubTeam {
  team: string;
  pin: TeamPin;
  locked: boolean;
  roster: Roster;
  /** The reader's role in it. */
  role: TeamRole | null;
  /** Who used an Ask me first link and waits for an owner (owners only). */
  requests?: { account: string; root: string; name: string; created: number; invite: AskInvite }[];
  /** Members' names as they set them, by account: the roster's is one word. */
  names?: Record<string, string>;
}

/** A call to the hub: its JSON, or its `{error}` thrown, with the status. */
export async function hubCall<T>(method: string, path: string, body?: unknown): Promise<T> {
  const r = await platformFetch(path, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const v = (await r.json().catch(() => ({}))) as { error?: string };
  if (!r.ok) throw Object.assign(new Error(v.error ?? `Request failed (${r.status})`), { status: r.status });
  return v as T;
}

/** A team this account asked to join with an Ask me first link, waiting
 * on an owner (#103). */
export interface AskedTeam {
  team: string;
  name: string;
  owners: string[];
}

/** An invite to this account by its GitHub login or email (Arugula
 * #1830): only it and the team's owners see it. */
export interface InvitedTeam {
  /** The invite's id. */
  id: string;
  team: string;
  name: string;
  role: TeamRole;
  by_name: string;
  expires: number;
}

/** What the read said: the teams, those it waits on, those inviting it,
 * or why it failed. */
type Read = { teams: HubTeam[]; asked: AskedTeam[]; invited: InvitedTeam[] } | { err: string };

let known: Promise<Read> | null = null;
const listeners = new Set<() => void>();

function read(): Promise<Read> {
  known ??= platformFetch("/api/teams", { credentials: "same-origin" }).then(
    async (r): Promise<Read> => {
      const v = (await r.json().catch(() => ({}))) as { teams?: HubTeam[]; asked?: AskedTeam[]; invited?: InvitedTeam[]; error?: string };
      if (!r.ok) return { err: v.error ?? `Request failed (${r.status})` };
      return { teams: v.teams ?? [], asked: v.asked ?? [], invited: v.invited ?? [] };
    },
    (e: Error): Read => ({ err: e.message }),
  );
  return known;
}

/** Read the teams again, for every section showing them. */
export function reloadTeams() {
  known = null;
  listeners.forEach((fn) => fn());
}

/** The hub's teams, read once a page load and again after a change: null
 * until read. A failed read is tried again on the next mount. */
export function useTeams(): Read | null {
  const [got, setGot] = useState<Read | null>(null);
  const [n, setN] = useState(0);
  useEffect(() => {
    const fn = () => setN((x) => x + 1);
    listeners.add(fn);
    return () => void listeners.delete(fn);
  }, []);
  useEffect(() => {
    let live = true;
    read().then((v) => {
      if ("err" in v) known = null;
      if (live) setGot(v);
    });
    return () => void (live = false);
  }, [n]);
  return got;
}

/** Join a team an invite to this account is for, or turn it down; the
 * teams are read again either way. */
export async function answerInvite(id: string, join: boolean): Promise<void> {
  try {
    await hubCall("POST", `/api/me/team-invites/${encodeURIComponent(id)}/${join ? "accept" : "decline"}`, {});
  } finally {
    reloadTeams();
  }
}

/** An invite to a person, as the team's owners see it. */
export interface PersonInvite {
  id: string;
  role: TeamRole;
  /** The login or address typed. */
  to: string;
  /** Their name, when it matched an account. */
  to_name: string;
  email: boolean;
  by_name: string;
  expires: number;
}
