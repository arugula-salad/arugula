// A machine's keys as control lists them, and its join code: what's left
// of the browser's copy of `arugula_e2e::cert` (byte-for-byte compatible:
// the join code and the MAC are over fixed line formats, not JSON). Device
// certificates, and deciding which devices an account trusts, went with
// browsers' device keys (#1007): control decides who reaches a machine.

import { sha256 } from "./noise.ts";

const subtle = globalThis.crypto.subtle;

/** What a certificate was for (`Kind`); every machine is a `daemon`. */
export type Kind = "browser" | "cli" | "daemon" | "recovery" | "app";

/** A machine's keys, in a certificate's shape: as a join request names
 * them, or as the page makes them of what control's directory says. */
export interface Cert {
  v: number;
  account: string;
  device: string;
  kind: Kind;
  name: string;
  noise: string;
  sign: string;
  created: number;
  approver: string;
  sig: string;
}

export function hex(b: Uint8Array): string {
  return Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
}

export function unhex(s: string): Uint8Array<ArrayBuffer> {
  if (!/^([0-9a-f]{2})*$/.test(s)) throw new Error("bad hex");
  return Uint8Array.from(s.match(/../g) ?? [], (h) => parseInt(h, 16));
}

const enc = new TextEncoder();

/** The code a joining daemon prints, recomputed from its certificate. */
export async function joinCode(c: Cert): Promise<string> {
  const ALPHABET = "ABCDEFGHJKMNPQRSTVWXYZ0123456789";
  const h = await sha256(enc.encode(`illogical join\n${c.noise}\n${c.sign}\n`));
  let bits = new DataView(h.buffer).getBigUint64(0);
  let s = "";
  for (let i = 0; i < 10; i++) {
    if (i === 5) s += "-";
    s += ALPHABET[Number(bits >> 59n)];
    bits = (bits << 5n) & 0xffffffffffffffffn;
  }
  return s;
}

export function normalizeCode(s: string): string | null {
  const c = s.replace(/[^A-Za-z0-9]/g, "").toUpperCase();
  return c.length === 10 ? `${c.slice(0, 5)}-${c.slice(5)}` : null;
}

// ---- the join secret (#760), as `arugula_e2e::cert`'s
//
// A machine puts a secret after its code in its join link,
// `#join=CODE.SECRET`. The fragment never reaches control, and the page
// sends control only the code. Adding it, the page answers with a MAC
// under the secret over the account it's added to and the machine's keys
// (`oneClickMac`), which the machine checks before it saves that account.

/** The feature a machine names when its link carries a secret. */
export const JOIN_SECRET = "join-secret";

const SECRET_ALPHABET = /^[ABCDEFGHJKMNPQRSTVWXYZ0-9]{16}$/;

/** A join secret as typed: 16 letters and digits, any case, dashes and
 * spaces ignored; as `XXXX-XXXX-XXXX-XXXX`. */
export function normalizeSecret(s: string): string | null {
  const c = s.replace(/[^A-Za-z0-9]/g, "").toUpperCase();
  return SECRET_ALPHABET.test(c) ? (c.match(/.{4}/g) ?? []).join("-") : null;
}

/** A whole join code, `CODE.SECRET` or just `CODE`: the code and the
 * secret, normalized; null if either half isn't one. */
export function splitJoinCode(s: string): { code: string; secret: string | null } | null {
  const dot = s.indexOf(".");
  const code = normalizeCode(dot < 0 ? s : s.slice(0, dot));
  if (!code) return null;
  if (dot < 0) return { code, secret: null };
  const secret = normalizeSecret(s.slice(dot + 1));
  return secret ? { code, secret } : null;
}

/** A one-click Add's answer (aru-141; hex HMAC-SHA256): `secret`, which
 * only the link carries, binds `account` (its id: such an account may have
 * no root) to the machine whose keys are in `c`. The machine checks it
 * before it saves the account control names. Rust's `one_click_mac`. */
export async function oneClickMac(secret: string, account: string, c: Cert): Promise<string> {
  const key = await subtle.importKey("raw", enc.encode(secret.replace(/-/g, "")), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const body = `arugula one-click join v1\naccount ${account}\ndevice ${c.device}\nnoise ${c.noise}\nsign ${c.sign}\n`;
  return hex(new Uint8Array(await subtle.sign("HMAC", key, enc.encode(body))));
}
