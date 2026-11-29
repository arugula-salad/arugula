// This machine's named ACP agents (Arugula #1598), a part of Settings ›
// Machines' Agents: a short name and the command it runs, set up here so an
// approval card can start one by its name, never by a command line. The
// daemon keeps them (`acp_agents.*`), owner only. The Start an agent dialog
// offers them by name too.

import { useEffect, useState } from "preact/hooks";
import { OPS, opPath } from "../ops";
import type { Client } from "../client";
import type { AcpAgent, AcpAgents } from "../../shared/proto";
import { Section } from "../../shared/ui/settings-section";

/** The machine's named ACP agents, or none where the person can't ask. */
export async function loadAcpAgents(client: Client): Promise<AcpAgent[]> {
  try {
    const res = await client.request(OPS["acp_agents.list"].method, opPath("acp_agents.list"));
    if (!res.ok) return [];
    return (await res.json<AcpAgents>()).agents;
  } catch {
    return [];
  }
}

const HELP = "An approval card can start an agent set up here, by its name, and never one it makes up. Each runs its command on this machine.";

/** What to enter for a name, as the daemon takes it. */
const NAME_HINT = "Lowercase letters, digits and -, up to 32; not claude or codex";

export function AcpAgentsSection({ client }: { client: Client }) {
  const [agents, setAgents] = useState<AcpAgent[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [command, setCommand] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void loadAcpAgents(client).then(setAgents);
  }, [client]);

  /** One call, then the list it answers; a refusal is said in place. */
  const run = async (method: string, path: string, body?: unknown): Promise<boolean> => {
    setBusy(true);
    setError(null);
    try {
      const res = await client.request(method, path, body);
      const v = await res.json<Partial<AcpAgents> & { error?: string }>().catch(() => ({}) as { error?: string; agents?: AcpAgent[] });
      if (!res.ok) throw new Error(v.error ?? `Request failed (${res.status})`);
      setAgents(v.agents ?? []);
      return true;
    } catch (e) {
      setError((e as Error).message);
      return false;
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    if (await run(OPS["acp_agent.add"].method, opPath("acp_agent.add"), { name: name.trim(), command: command.trim() } satisfies AcpAgent)) {
      setName("");
      setCommand("");
    }
  };

  const n = agents?.length;
  return (
    <Section id="acp-agents" title="ACP agents" summary={n === undefined ? undefined : n ? `${n} set up` : "None yet"} lede={HELP}>
      <div class="rules machine-sec">
        {agents && agents.length === 0 && <p class="dim">No ACP agents set up yet.</p>}
        <ul class="rules-list">
          {(agents ?? []).map((a) => (
            <li key={a.name} data-acp-agent={a.name}>
              <span class="rule-text">
                {a.name} <span class="dim rule-where">{a.command}</span>
              </span>
              <button type="button" class="secondary small" disabled={busy} data-acp-agent-remove onClick={() => void run("DELETE", opPath("acp_agent.remove", { name: a.name }))}>
                Remove
              </button>
            </li>
          ))}
        </ul>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void add();
          }}
        >
          <label>
            Name
            <input class="field" name="acp-name" value={name} maxLength={32} required placeholder="gemini" title={NAME_HINT} onInput={(e) => setName(e.currentTarget.value)} />
          </label>
          <label>
            Command
            <input class="field" name="acp-command" value={command} required placeholder="gemini --acp" onInput={(e) => setCommand(e.currentTarget.value)} />
          </label>
          <div class="prompt-buttons">
            <button type="submit" class="secondary" disabled={busy || !name.trim() || !command.trim()} data-acp-agent-add>
              Add
            </button>
          </div>
        </form>
        {error && (
          <p class="error" data-acp-agent-error>
            {error}
          </p>
        )}
      </div>
    </Section>
  );
}
