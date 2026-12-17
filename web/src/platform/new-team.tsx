// New team… (Arugula #1709): from the rail's team menu (Arugula #2335), the
// avatar's menu, Settings' Teams, the Projects list and Go to…, a name and
// Make, on control's word (aru-141) as control's Teams panel makes one
// without a device key. It opens the new team's settings.
// Opened for a personal project (the chief of staff's tab, Chat off), it
// offers to move that project into the new team in the same step, as
// Settings' General's Move… does. A hub that doesn't take it from the app's
// host yet (its route is marked for it in the cloud, for this ticket) opens
// control's Teams panel instead.

import { useState } from "preact/hooks";
import { Button } from "../shared/kit/button";
import { TextField } from "../shared/kit/field";
import { useSubscribe } from "../shared/ui/hooks";
import { Modal } from "../shared/ui/modal";
import { names } from "./links";
import { ownerKey, PERSONAL } from "./owners";
import { go, pathOf } from "./router";
import { controlOrigin, session } from "./session";
import { hubCall, reloadTeams } from "./settings/teams";

/** What a team gives you, in one line: wherever New team… is offered (Arugula #2335). */
export const TEAM_GIVES = "A team shares projects, boards, chat and machines with people you invite.";

/** Whether it's asked for, and the personal project it may move. */
let making: { project: string | undefined } | null = null;
const listeners = new Set<() => void>();
const set = (to: typeof making) => {
  making = to;
  listeners.forEach((fn) => fn());
};

/** New team…; with `project`, a personal one, it offers to move it in. */
export const openNewTeam = (project?: string) => set({ project });

/** Once, on the app's page. */
export function NewTeamLayer() {
  useSubscribe((fn) => {
    listeners.add(fn);
    return () => void listeners.delete(fn);
  });
  if (!making) return null;
  const p = session.project(making.project);
  return <MakeTeam movable={p && ownerKey(p) === PERSONAL ? p : undefined} close={() => set(null)} />;
}

function MakeTeam({ movable, close }: { movable: { id: string; name: string } | undefined; close: () => void }) {
  const [name, setName] = useState("");
  const [move, setMove] = useState(!!movable);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const submit = async () => {
    const n = name.trim();
    if (!n || busy) return;
    setBusy(true);
    setErr("");
    let team: string;
    try {
      team = (await hubCall<{ team: string }>("POST", "/api/teams", { name: n })).team;
    } catch (e) {
      // A hub from before the app's host took it: control's Teams panel makes one.
      if ((e as { status?: number }).status === 404) {
        close();
        window.open(`${controlOrigin()}/#teams`, "_blank", "noopener");
        return;
      }
      setErr((e as Error).message);
      setBusy(false);
      return;
    }
    reloadTeams();
    try {
      // The list names the new team once it has its default project, made as it's read.
      await session.load();
      if (move && movable) await session.patch(movable.id, { owner: { kind: "team", id: team } });
    } catch (e) {
      setErr(`${n} is made, but ${movable?.name ?? "the project"} didn't move: ${(e as Error).message}. Move it from its settings, under General.`);
      setBusy(false);
      return;
    }
    close();
    go(move && movable ? pathOf({ page: "project", project: movable.id }, names) : pathOf({ page: "settings", scope: "team", owner: team }, names));
  };
  return (
    <Modal
      close={close}
      title="New team"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
      root={{ "data-new-team": true }}
      buttons={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button kind="primary" type="submit" disabled={busy || !name.trim()} data-new-team-make>
            {busy ? "Making…" : "Make"}
          </Button>
        </>
      }
    >
      <p class="dim">{TEAM_GIVES} One person is fine: you're its owner, and you invite people from its settings.</p>
      <TextField label="Name" value={name} onInput={setName} autoFocus data-new-team-name />
      {movable && (
        <label>
          <input type="checkbox" checked={move} onChange={(e) => setMove(e.currentTarget.checked)} data-new-team-move />
          Move {movable.name} into it
        </label>
      )}
      {movable && move && <p class="dim">Every grant over {movable.name}, machines' and agent tokens', is revoked by the move: give them again after.</p>}
      {err && (
        <p class="control-error" role="alert" data-new-team-error>
          {err}
        </p>
      )}
    </Modal>
  );
}
