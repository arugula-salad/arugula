// The machine's sharing settings (native #205): Guest SSH access, which
// was the `guest-ssh` Labs flag, and (#394) whether agents hear their mentions. Its owner's, kept by the daemon
// (`sharing.get`/`sharing.set`, `sharing.json` in its state directory), off
// until they turn it on; control has no say in it. *Guest SSH access…* in
// the machine's settings (the machine menu, or the account menu's *This
// machine*, and the phone's sheet) opens it. With it on, a pane's menu has
// *Invite over ssh…*. Settings › Machines has it in Access and
// sharing (Arugula #1107).

import { useEffect, useState } from "preact/hooks";
import { Modal } from "../../shared/ui/modal";
import { Section } from "../../shared/ui/settings-section";
import type { Client } from "../client";
import { OPS, opPath } from "../ops";
import type { AgentListing, Sharing, SharingSetRequest } from "../../shared/proto.gen";

let shown: Client | null = null;
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((fn) => fn());

export function openSharing(client: Client) {
  shown = client;
  changed();
}

export function SharingLayer() {
  const [, setTick] = useState(0);
  useEffect(() => {
    const fn = () => setTick((t) => t + 1);
    listeners.add(fn);
    return () => {
      listeners.delete(fn);
    };
  }, []);
  if (!shown) return null;
  return (
    <SharingDialog
      client={shown}
      close={() => {
        shown = null;
        changed();
      }}
    />
  );
}

/** The machine's sharing settings (`sharing.get`), and changing one. */
function useSharing(client: Client) {
  const [sharing, setSharing] = useState<Sharing | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    try {
      const res = await client.request(OPS["sharing.get"].method, opPath("sharing.get"));
      const v = await res.json<Sharing | { error?: string }>().catch(() => null);
      if (res.status === 404) throw new Error("This machine's daemon is too old for this setting: update it");
      if (v === null) throw new Error(`This machine's daemon didn't answer (${res.status}): reopen this once it's connected`);
      if (!res.ok) throw new Error((v as { error?: string }).error ?? `couldn't read the setting (${res.status})`);
      setSharing(v as Sharing);
      setError(null);
    } catch (e) {
      setError((e as Error).message);
    }
  };
  useEffect(() => void load(), [client]);

  const set = async (change: SharingSetRequest) => {
    const res = await client
      .request(OPS["sharing.set"].method, opPath("sharing.set"), change satisfies SharingSetRequest)
      .catch(() => null);
    if (!res?.ok) setError("couldn't change it");
    // The pane menu follows the host's features: no reload.
    await Promise.all([load(), client.loadFeatures()]);
  };
  return { sharing, error, set };
}

/** What Settings' list says of it (Arugula #1107). */
export function sharingSummary(s: Sharing): string {
  return [s.guest_ssh ? "Guest SSH on" : "Guest SSH off", s.agent_mentions === false ? "agents don't hear mentions" : null].filter(Boolean).join(" · ");
}

const HELP = (
  <>
    Lets you invite someone who has only OpenSSH to watch one of this machine's panes, or type in it if you say so: <i>Invite over
    ssh…</i> in the pane's menu, or <code>arugula share --guest</code>. Each invite ends when it expires or you revoke it, and turning this off ends them all. Off
    until you, the owner, turn it on here; Arugula cloud can't.
  </>
);

/** Its switches, and what each means. */
function SharingSwitches({ sharing, error, set }: ReturnType<typeof useSharing>) {
  return (
    <>
      {error && <p class="error">{error}</p>}
      {sharing?.built === false && <p class="dim">This daemon was built without guest ssh: the switch turns nothing on.</p>}
      {sharing && (
        <label class="sharing-switch">
          <input
            type="checkbox"
            role="switch"
            class="sw-switch"
            data-sharing-guest-ssh
            checked={sharing.guest_ssh}
            onChange={(e) => void set({ guest_ssh: e.currentTarget.checked })}
          />{" "}
          Guest SSH access on this machine
        </label>
      )}
      <p class="dim">
        A teammate's <code>@</code>-mention of this machine in a thread, or a person's reply to one of its agents, is handed to the agent's
        session as a message from a teammate (never as your approval). On unless you turn it off here.
      </p>
      {sharing && (
        <label class="sharing-switch">
          <input
            type="checkbox"
            role="switch"
            class="sw-switch"
            data-sharing-agent-mentions
            checked={sharing.agent_mentions ?? true}
            onChange={(e) => void set({ agent_mentions: e.currentTarget.checked })}
          />{" "}
          Agents hear their mentions on this machine
        </label>
      )}
      <p class="dim">
        What people in a thread, and their agents, can see of this machine's agent sessions. Never their output, a tool's arguments or a path.
      </p>
      {sharing && (
        <label class="sharing-switch">
          What they see{" "}
          <select
            data-sharing-agent-sessions
            value={sharing.agent_sessions ?? "names"}
            disabled={sharing.agent_mentions === false}
            onChange={(e) => void set({ agent_sessions: e.currentTarget.value as AgentListing })}
          >
            <option value="work">Name, state, work item and tool name</option>
            <option value="names">Name and state</option>
            <option value="none">Nothing</option>
          </select>
        </label>
      )}
      <p class="dim">
        Agents here may tell the Arugula team what broke or is missing, with Arugula's version and their last failed Arugula tool call. Never
        your code or files. You can still send feedback yourself with <code>arugula feedback</code>.
      </p>
      {sharing && (
        <label class="sharing-switch">
          <input
            type="checkbox"
            role="switch"
            class="sw-switch"
            data-sharing-agent-feedback
            checked={sharing.agent_feedback ?? true}
            onChange={(e) => void set({ agent_feedback: e.currentTarget.checked })}
          />{" "}
          Agents may send feedback to Arugula
        </label>
      )}
      <p class="dim">
        Your chief of staff may close the agents its own cards started, read any pane here and rerun a pull request's failed checks without
        a card, up to 50 a day. Each one is posted in your staff room. Off, it asks with a card again.
      </p>
      {sharing && (
        <label class="sharing-switch">
          <input
            type="checkbox"
            role="switch"
            class="sw-switch"
            data-sharing-chief-alone
            checked={sharing.chief_alone ?? true}
            onChange={(e) => void set({ chief_alone: e.currentTarget.checked })}
          />{" "}
          Your chief of staff acts alone
        </label>
      )}
    </>
  );
}

// A Modal like Developer settings, one switch (UI audit #175's pattern).
function SharingDialog({ client, close }: { client: Client; close: () => void }) {
  const s = useSharing(client);
  return (
    <Modal close={close} label="Guest SSH access" class="rules sharing">
      <h2>Guest SSH access</h2>
      <p class="dim">{HELP}</p>
      <SharingSwitches {...s} />
      <div class="prompt-buttons">
        <button class="secondary" type="button" onClick={close}>
          Done
        </button>
      </div>
    </Modal>
  );
}

/** Guest SSH access as a part of Settings › Machines' Access and sharing (Arugula #1107). */
export function SharingSection({ client }: { client: Client }) {
  const s = useSharing(client);
  return (
    <Section id="guest-ssh" title="Guest SSH access" summary={s.sharing ? sharingSummary(s.sharing) : s.error ? "Couldn't load" : undefined} lede={HELP}>
      <div class="rules sharing machine-sec">
        <SharingSwitches {...s} />
      </div>
    </Section>
  );
}
