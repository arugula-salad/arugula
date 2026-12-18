// A new shell on one of the reader's machines (Open anything's "New shell
// on …", Arugula #1602): `POST /api/run` with no command, as `run` starts
// one, in a new tab there. Not `/api/blocks`: it refuses a terminal
// ("terminals are opened with run", Arugula #1713).

import type { RunRequest, RunResponse } from "../shared/proto.gen";

/** How a machine is asked: its fleet connection, or a fixture's fetch. */
export type Ask = (method: string, path: string, body: unknown) => Promise<{ ok: boolean; status: number; json<T>(): Promise<T> }>;

/** Start a shell on machine `name` through `ask`: its pane, or why not. */
export async function startShell(name: string, ask: Ask): Promise<number> {
  const res = await ask("POST", "/api/run", {} satisfies RunRequest);
  const v = await res.json<Partial<RunResponse> & { error?: string }>().catch(() => null);
  if (!res.ok || typeof v?.pane !== "number") throw new Error(v?.error ?? `${name} said ${res.status}`);
  return v.pane;
}

/** Type `text` into pane `pane` of machine `name` through `ask`, not run
 * (Arugula #2365: `claude auth login`, for the person to press Enter on),
 * once its shell has drawn anything (its prompt), so the shell draws it as
 * its own; after five seconds without, anyway. */
export async function typeIn(name: string, ask: Ask, pane: number, text: string): Promise<void> {
  await ask("GET", `/api/panes/${pane}/wait?until=match&re=%5CS&timeout=5`, undefined).catch(() => null);
  const res = await ask("POST", `/api/panes/${pane}/send`, { text, enter: false });
  if (!res.ok) throw new Error(`${name} said ${res.status}`);
}
