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
