// Team rosters (M19): what the browser still signs of `arugula_e2e::team`.
// Since aru-141 (Arugula #1005) the team's members and roles are
// control's: an owner writes a version on control's word, and pages and
// machines take it as control says. What's signed here is an invite
// link's one-time key (joining by a link, asking to join) and an owner's
// passkey over a version that changes the owners (DK7). Device keys went
// with #1007.

import { hex, unhex } from "./cert.ts";
import { PKCS8_ED25519, type AskInvite, type Invite, type Member, type Roster } from "../../shared/team-roster.ts";

export type { AskInvite, Invite, Member, Redeem, Roster, Spent, TeamPin, TeamRole } from "../../shared/team-roster.ts";
export { changesOwners, newInviteKey, word } from "../../shared/team-roster.ts";

/** What a roster names as the root of an account with none
 * (`team::NO_ROOT`, aru-141): no device chains to it. */
export const NO_ROOT = "-";

export function rosterBody(r: Roster): string {
  // Frozen (#504): this and the signed bodies below; see crates/e2e/src/frozen.rs.
  let b = `illogical team v${r.v}\nteam ${r.team}\nname ${r.name}\nversion ${r.version}\nat ${r.at}\n`;
  for (const m of r.members) b += `member ${m.account} ${m.root} ${m.role} ${m.name}\n`;
  for (const x of r.spent ?? []) b += `spent ${x.key} ${x.expires}\n`;
  if (r.redeem) b += `redeem ${r.redeem.invite.key} ${r.redeem.proof}\n`;
  return b + `by ${r.by}\n`;
}

/** What the one-time key signs: this member at this version. */
export const redeemBody = (i: Invite, version: number, m: Member) =>
  `illogical team redeem v1\nteam ${i.team}\nversion ${version}\nmember ${m.account} ${m.root} ${m.role} ${m.name}\nkey ${i.key}\n`;

/** What the link's one-time key signs for whoever used it: their account
 * and its root (`AskInvite::ask_body`). */
export const askBody = (i: Pick<AskInvite, "team" | "key">, account: string, root: string) =>
  `arugula team ask v1\nteam ${i.team}\naccount ${account}\nroot ${root}\nkey ${i.key}\n`;

/** The one-time key from a link's seed: its public half, and a signer. */
export async function inviteKey(seed: string): Promise<{ key: string; sign: (text: string) => Promise<string> }> {
  if (!/^[0-9a-f]{64}$/.test(seed)) throw new Error("that invite link is cut short");
  const priv = await crypto.subtle.importKey("pkcs8", unhex(PKCS8_ED25519 + seed), { name: "Ed25519" }, true, ["sign"]);
  const jwk = await crypto.subtle.exportKey("jwk", priv);
  const key = hex(Uint8Array.from(atob((jwk.x ?? "").replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)));
  return { key, sign: async (text) => hex(new Uint8Array(await crypto.subtle.sign("Ed25519", priv, new TextEncoder().encode(text)))) };
}

const isCount = (n: unknown) => typeof n === "number" && Number.isSafeInteger(n) && n >= 0;
const ROLES: unknown[] = ["owner", "editor", "viewer"];

/** A request to join that an owner's page may show (#762): the invite is
 * for this team, and the link's one-time key vouches for this account and
 * root. False when it doesn't check out (control made it up, or moved
 * someone's proof to another account). The invite itself is control's
 * word (aru-141). */
export async function askOk(r: Roster, req: { account: string; root: string; invite?: AskInvite | null; proof?: string | null }): Promise<boolean> {
  const i = req.invite;
  if (!i || typeof req.proof !== "string" || i.team !== r.team || !ROLES.includes(i.role) || !isCount(i.made) || !isCount(i.expires)) return false;
  if (typeof i.key !== "string") return false;
  return verify(i.key, askBody(i, req.account, req.root), req.proof);
}

/** The version after `prev` that adds `me` with a presigned invite, signed
 * by the one-time key (`Roster::sign_redeem`). */
export async function redeemInvite(prev: Roster, invite: Invite, seed: string, me: Omit<Member, "role">): Promise<Roster> {
  const k = await inviteKey(seed);
  if (k.key !== invite.key) throw new Error("that invite link doesn't match its invite");
  const m: Member = { ...me, role: invite.role };
  const version = prev.version + 1;
  const proof = await k.sign(redeemBody(invite, version, m));
  const out: Omit<Roster, "by" | "sig"> = {
    v: 2,
    team: prev.team,
    name: prev.name,
    version,
    // Never before the version it follows, whatever this clock says.
    at: Math.max(Date.now(), prev.at),
    members: [...prev.members, m],
    spent: [...(prev.spent ?? []), { key: invite.key, expires: invite.expires }],
    redeem: { invite, proof },
  };
  return signRedeem(out, seed);
}

/** Sign a version that redeems a presigned invite with its one-time key. */
export async function signRedeem(r: Omit<Roster, "by" | "sig">, seed: string): Promise<Roster> {
  const k = await inviteKey(seed);
  const out: Roster = { ...r, by: k.key, sig: "" };
  out.sig = await k.sign(rosterBody(out));
  return out;
}

/** What an owner's passkey signs for a version that changes the owners
 * (`Roster::owner_challenge`): SHA-256 of its bytes. */
export async function ownerChallenge(r: Roster): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(rosterBody(r))));
}

async function verify(signHex: string, msg: string, sigHex: string): Promise<boolean> {
  try {
    const un = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (x) => parseInt(x, 16));
    const key = await crypto.subtle.importKey("raw", un(signHex), { name: "Ed25519" }, false, ["verify"]);
    return await crypto.subtle.verify("Ed25519", key, un(sigHex), new TextEncoder().encode(msg));
  } catch {
    return false;
  }
}
