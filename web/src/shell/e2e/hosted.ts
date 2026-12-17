// Hosted machines (M178): what the browser still reads of
// `arugula_e2e::hosted`, byte for byte (fixed line formats, not JSON).
// Control enrolls a project's hosted machines on its own word (aru-141,
// #2305) and the directory lists them; a passkey's run grant names the
// project's delegation by its id (`delegationId`). Checking a delegation
// against owners' device keys went with them (#1007).

import { sha256 } from "./noise.ts";
import { hex } from "./cert.ts";

export { HOSTED_LABEL } from "../../shared/hosted.ts";

export interface Delegation {
  project: string;
  /** `team:<id>` or `account:<id>`. */
  owner: string;
  /** Control's hosted key, Ed25519 hex. */
  key: string;
  at: number;
  by: string;
  sig: string;
}

export interface DelegationRevoke {
  project: string;
  delegation: string;
  at: number;
  by: string;
  sig: string;
}

/** Control's word that a delegation ended, signed with the key it names. */
export interface DelegationClosed {
  project: string;
  delegation: string;
  at: number;
  sig: string;
}

export interface HostedCert {
  project: string;
  owner: string;
  workspace: string;
  delegation: string;
  device: string;
  name: string;
  noise: string;
  sign: string;
  created: number;
  sig: string;
}

/** What the directory lists beside a hosted machine. */
export interface HostedProof {
  cert: HostedCert;
  delegation: Delegation;
  revocations: DelegationRevoke[];
  /** Absent from a control from before. */
  closed?: DelegationClosed[];
}

const enc = new TextEncoder();

export const delegationBody = (d: Delegation) =>
  `arugula project delegation v1\nproject ${d.project}\nowner ${d.owner}\nkey ${d.key}\nat ${d.at}\nby ${d.by}\n`;

/** A delegation's id: the first 16 bytes of SHA-256 over its body. */
export async function delegationId(d: Delegation): Promise<string> {
  return hex((await sha256(enc.encode(delegationBody(d)))).subarray(0, 16));
}
