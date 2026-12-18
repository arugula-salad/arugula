// A failed turn's sign-out line (Arugula #2365): the daemon says Claude
// Code on its machine is signed out and to run `claude auth login` in a
// terminal there (crates/daemon/src/turn_failures.rs). Where this page
// opens shells on the reader's own machines, the line gets "Sign in on
// <machine>": a new shell there with the sign-in typed in, not run, opened
// for the person to press Enter. Nothing is opened until they click.

import { useState } from "preact/hooks";
import type { ChatMessage } from "../proto";
import { usePlatformApi } from "../platform-api";
import { useSubscribe } from "../ui/hooks";
import { Button } from "../kit/button";

/** What the line says to run: the daemon's `turn_failures::SIGN_IN`. */
export const SIGN_IN = "claude auth login";

/** Whether `m` is a failed turn's sign-out line about its own machine's
 * Claude Code: an agent's post naming its own machine's pane, with
 * [`SIGN_IN`] as code in it. */
export function isSignOut(m: Pick<ChatMessage, "agent" | "pane" | "text">): boolean {
  return !!m.agent && m.pane?.machine === m.agent.machine && m.text.includes(`\`${SIGN_IN}\``);
}

export function SignIn({ m }: { m: ChatMessage }) {
  const api = usePlatformApi();
  const shells = api.machinePanes;
  useSubscribe((fn) => shells?.watch(fn) ?? (() => {}));
  const [busy, setBusy] = useState(false);
  if (!shells || !isSignOut(m)) return null;
  const machine = shells.list().find((x) => x.machine === m.agent!.machine);
  if (!machine) return null;
  const open = async () => {
    setBusy(true);
    try {
      const pane = await shells.newShell(machine.machine, undefined, SIGN_IN);
      api.goToPane(machine.machine, String(pane), null);
    } catch (e) {
      api.toast(`Couldn't open a terminal on ${machine.name}: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="chat-sign-in">
      <Button data-sign-in={machine.machine} disabled={busy} onClick={() => void open()} title={`A terminal on ${machine.name} with ${SIGN_IN} typed in: press Enter to sign in`}>
        Sign in on {machine.name}
      </Button>
    </div>
  );
}
