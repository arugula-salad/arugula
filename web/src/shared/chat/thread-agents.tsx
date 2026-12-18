// The agents in a thread (#646): who's here, what each is doing, and how far
// each has read. One agent is a single line, several are a card each, and on a
// phone they fold into one line. Control asks each machine when this asks it
// (aru-133), so it's read when the thread opens and then on events alone,
// never on a timer (Arugula #2286): its machines' `agents` (the stream hears
// them for the machines it shows, ./agents-live `hear`), its hosted sessions'
// `session`, a reply coming in, a resync, and the page shown again. Nothing
// for a thread with no agents, or one whose only agent is a hosted session:
// its session card is already in the thread.

import { useEffect, useRef, useState } from "preact/hooks";
import { chat } from "../chat-store";
import { chatAgentName, type LedBoard } from "../agent-name";
import { usePlatformApi } from "../platform-api";
import type { ChatMessage, ChatPostTarget, ChatRoomAgent, ChatThreadAgent, ChatThreadAgentState } from "../proto";
import { machineHandle, sessionSlug } from "./agents";
import { agentsLive } from "./agents-live";
import { useLedBoards } from "./project-boards";
import "./thread-agents.css";
import { Chip, ObjectChip } from "../ui/state-chip";
import { AgentsIcon, ChevronIcon, DotIcon } from "../ui/icons";
import { Surface } from "../kit/surface";
import { useSubscribe } from "../ui/hooks";

/** The least time between two reads of one thread. */
const GAP_MS = 1_000;

const STATE: Record<ChatThreadAgentState, string> = {
  working: "Working",
  idle: "Idle",
  needs_you: "Needs you",
  offline: "Offline",
  failed: "Failed",
  stopped: "Stopped",
  unknown: "Unknown",
};

/** Its state as the strip says it: a hosted session's ask that its own lead
 * answers first waits on that agent, not on you (Arugula #1393, #1469), and
 * is neutral. */
export function stateOf(a: ChatThreadAgent): { cls: string; word: string } {
  if (a.state === "needs_you" && a.with_lead) return { cls: "waits_on_lead", word: "Waits on its lead" };
  return { cls: a.state, word: STATE[a.state] };
}

/** What an agent goes by (../agent-name.ts `chatAgentName`, Arugula
 * #1582): a board's lead by its board, a chief of staff as "Chief of
 * staff", any other by its session; a machine told with no session yet
 * has no name. Display only: posts route by `name`. */
export function agentName(a: ChatThreadAgent, boards: readonly LedBoard[] = []): string {
  return a.name ? chatAgentName({ machine: a.id, machine_name: a.machine_name, session: a.name }, boards) : `an agent on ${a.machine_name}`;
}

/** Its last line: what's waiting for it, or how far it has read. */
export function readLine(a: ChatThreadAgent, newest: number | undefined): string {
  if (a.waiting > 0) return `${a.waiting} waiting`;
  if (a.state === "offline" || a.state === "unknown" || a.state === "failed" || a.state === "stopped") return "";
  if (a.read_seq === undefined || newest === undefined) return "";
  return a.read_seq >= newest ? "Read everything" : "Not woken since";
}

/** The folded line on a phone. */
export function summary(agents: ChatThreadAgent[]): string {
  const count = (s: ChatThreadAgentState) => agents.filter((a) => a.state === s && !(s === "needs_you" && a.with_lead)).length;
  const lead = agents.filter((a) => a.state === "needs_you" && a.with_lead).length;
  const waiting = agents.reduce((n, a) => n + a.waiting, 0);
  const parts = [`${agents.length} agent${agents.length === 1 ? "" : "s"}`];
  if (count("working")) parts.push(`${count("working")} working`);
  if (count("needs_you")) parts.push(`${count("needs_you")} needs you`);
  if (lead) parts.push(`${lead} with ${lead === 1 ? "its lead" : "their leads"}`);
  if (waiting) parts.push(`${waiting} waiting`);
  return parts.join(" · ");
}

/** A thread's agents, read when it opens and again on events. */
export function useThreadAgents(room: string, parent: number, newest: number | undefined): ChatThreadAgent[] {
  const [agents, setAgents] = useState<ChatThreadAgent[]>([]);
  const soon = useRef<(since: number) => void>(() => {});
  useEffect(() => {
    setAgents([]);
    let live = true;
    let at = 0;
    let asking = false;
    let again: ReturnType<typeof setTimeout> | undefined;
    // The newest change heard that the next read must be from after (ms),
    // and whether one is owed: a change heard while a read was out, or
    // while the page was hidden.
    let since = 0;
    let owed = false;
    const read = async () => {
      if (!live || asking || document.visibilityState !== "visible") return;
      asking = true;
      owed = false;
      at = Date.now();
      const from = since;
      try {
        const r = await chat.threads.agents(room, parent, from);
        if (live) setAgents(r.agents);
      } catch {
        // Kept as it was, for the next event.
      } finally {
        asking = false;
        if (owed || since > from) soon.current(0);
      }
    };
    soon.current = (heard: number) => {
      since = Math.max(since, heard);
      owed = true;
      if (again || asking) return;
      again = setTimeout(
        () => {
          again = undefined;
          void read();
        },
        Math.max(0, at + GAP_MS - Date.now()),
      );
    };
    void read();
    return () => {
      live = false;
      clearTimeout(again);
      soon.current = () => {};
    };
  }, [room, parent]);
  // A reply came in: who's waiting and how far each has read moved.
  const was = useRef({ key: "", newest });
  useEffect(() => {
    const key = `${room} ${parent}`;
    const w = was.current;
    was.current = { key, newest };
    if (w.key === key && w.newest !== undefined && newest !== undefined && w.newest !== newest) soon.current(0);
  }, [room, parent, newest]);
  // Its machines' changes, a resync and the page shown again.
  const machines = [...new Set(agents.filter((a) => !a.hosted).map((a) => a.id))].sort().join(" ");
  useEffect(() => agentsLive.hear(room, machines ? machines.split(" ") : [], (at) => soon.current(at)), [room, machines]);
  // Its hosted sessions' moves.
  const hosted = agents.filter((a) => a.hosted).map((a) => a.id).join(" ");
  useEffect(() => {
    if (!hosted) return;
    const ids = hosted.split(" ");
    return chat.onLive((ev) => {
      if (ev.type === "session" && ev.room === room && ids.includes(ev.ses)) soon.current(0);
    });
  }, [room, hosted]);
  return agents;
}

function Now({ a }: { a: ChatThreadAgent }) {
  if (!a.working_on && !a.tool) return null;
  return (
    <span class="thread-agent-now">
      {a.working_on && <Chip kind="tag">{a.working_on}</Chip>} {a.tool}
    </span>
  );
}

function Detail({ a }: { a: ChatThreadAgent }) {
  const api = usePlatformApi();
  useSubscribe((fn) => api.subscribe(fn));
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const led = useLedBoards();
  const mine = a.owner === chat.me;
  const who = a.hosted
    ? `The project's agent on ${a.machine_name}. Its owners and editors can stop it.`
    : mine
      ? `Your agent on ${a.machine_name}. Only you can stop it.`
      : `${a.owner_name || "A teammate"}'s agent on ${a.machine_name}. Anyone here can message it, but only they can stop it.`;
  // Silence and Stop (#653) act on its pane through this page's own
  // connection to the machine, so the pane's id never crosses control.
  const pane = mine && !a.hosted && a.name && api.agentAct ? api.agentPane(a.id, a.name) : undefined;
  const act = async (what: "silence" | "allow" | "stop") => {
    setBusy(true);
    const why = await api.agentAct!(a.id, pane!.pane, what);
    setBusy(false);
    setErr(why);
    if (!why && what === "stop") api.toast(`Stopped ${agentName(a, led)}'s turn`);
  };
  return (
    <div class="thread-agent-detail" data-thread-agent-detail>
      <p>{who}</p>
      {mine && !a.hosted && api.machine(a.id) && (
        <p class="thread-agent-acts">
          <button class="secondary small" data-thread-agent-open onClick={() => api.goToSession(a.id)}>
            Open on {a.machine_name}
          </button>
          {pane && (
            <>
              {pane.mentionsOff ? (
                <button
                  class="secondary small"
                  disabled={busy || !pane.up}
                  title="Let mentions reach it again"
                  data-thread-agent-allow
                  onClick={() => void act("allow")}
                >
                  Allow mentions
                </button>
              ) : (
                <button
                  class="secondary small"
                  disabled={busy || !pane.up}
                  title="Mentions of it aren't delivered until you allow them again"
                  data-thread-agent-silence
                  onClick={() => void act("silence")}
                >
                  Silence
                </button>
              )}
              <button class="secondary small danger" disabled={busy || !pane.up} title="Stop its turn under way: the session goes on" data-thread-agent-stop onClick={() => void act("stop")}>
                Stop
              </button>
            </>
          )}
        </p>
      )}
      {mine && !a.hosted && pane?.mentionsOff && <p class="dim" data-thread-agent-silenced>Mentions aren't delivered to it until you allow them.</p>}
      {err && <p class="thread-error">{err}</p>}
    </div>
  );
}

export function ThreadAgents({ agents, newest, phone }: { agents: ChatThreadAgent[]; newest: number | undefined; phone?: boolean }) {
  const [open, setOpen] = useState<string | null>(null);
  const [unfolded, setUnfolded] = useState(false);
  const led = useLedBoards();
  if (!agents.length || (agents.length === 1 && agents[0].hosted)) return null;
  const key = (a: ChatThreadAgent) => `${a.id}/${a.name}`;
  const shown = agents.find((a) => key(a) === open);
  const toggle = (a: ChatThreadAgent) => setOpen(open === key(a) ? null : key(a));
  if (agents.length === 1) {
    const a = agents[0];
    const line = readLine(a, newest);
    return (
      <section class="thread-agents thread-agents-one" aria-label="The agent in this thread" data-thread-agents="one">
        <button class={`thread-agent ${stateOf(a).cls}`} aria-expanded={!!shown} data-thread-agent={key(a)} onClick={() => toggle(a)}>
          <span class="thread-agent-state">{stateOf(a).word}</span>
          <span class="thread-agent-name" title={`on ${a.machine_name}`}>{agentName(a, led)}</span>
          <Now a={a} />
          {line && <span class={a.waiting ? "thread-agent-read waits" : "thread-agent-read"}>{line}</span>}
        </button>
        {shown && <Detail a={shown} />}
      </section>
    );
  }
  const folded = phone && !unfolded;
  return (
    <section class={phone ? "thread-agents phone" : "thread-agents"} aria-label="The agents in this thread" data-thread-agents="many">
      {phone && (
        <button class="thread-agents-sum" aria-expanded={unfolded} data-thread-agents-sum onClick={() => setUnfolded(!unfolded)}>
          <ChevronIcon open={unfolded} /> {summary(agents)}
        </button>
      )}
      {!folded && (
        <div class="thread-agents-cards">
          {agents.map((a) => {
            const line = readLine(a, newest);
            return (
              <button key={key(a)} class={`thread-agent ${stateOf(a).cls}`} aria-expanded={shown === a} data-thread-agent={key(a)} onClick={() => toggle(a)}>
                <div class="thread-agent-top">
                  <span class="thread-agent-name" title={`on ${a.machine_name}`}>{agentName(a, led)}</span>
                  {a.lead && <span class="thread-agent-lead">LEAD</span>}
                  <span class="thread-agent-state">{stateOf(a).word}</span>
                </div>
                <Now a={a} />
                {line && <div class={a.waiting ? "thread-agent-read waits" : "thread-agent-read"}>{line}</div>}
              </button>
            );
          })}
        </div>
      )}
      {!folded && shown && <Detail a={shown} />}
    </section>
  );
}

/** A dot's colour by what its agent does, as a message's dot says it (./avatar.tsx, #2185). */
const DOT: Partial<Record<ChatThreadAgentState, string>> = { working: "var(--accent)", needs_you: "var(--needs)", failed: "var(--fail)" };

/** The agents in a thread as the agent panel's thread row says them
 * (Arugula #2387): the robot, how many, and a dot each; hovered, clicked
 * or tapped, the strip's cards, which say what each is doing. */
export function ThreadBots({ agents, newest }: { agents: ChatThreadAgent[]; newest: number | undefined }) {
  const [open, setOpen] = useState(false);
  const led = useLedBoards();
  if (!agents.length) return null;
  // A mouse opens it as it comes over; a tap, or a click, opens and shuts it.
  const hover = (e: PointerEvent, on: boolean) => e.pointerType === "mouse" && setOpen(on);
  return (
    <span class="thread-bots" data-thread-bots={agents.length} onPointerEnter={(e) => hover(e, true)} onPointerLeave={(e) => hover(e, false)}>
      <button type="button" class="k-button is-plain" aria-expanded={open} aria-label={summary(agents)} title={agents.map((a) => `${agentName(a, led)}: ${stateOf(a).word}`).join("\n")} onClick={() => setOpen(!open)}>
        <AgentsIcon size="sm" />
        {agents.length}
        {agents.map((a) => (
          <i key={`${a.id}/${a.name}`} style={{ color: DOT[a.state] ?? "var(--ink-faint)" }} data-agent-state={a.state}>
            <DotIcon size="xs" />
          </i>
        ))}
      </button>
      {open && (
        <Surface kind="overlay" class="thread-bots-pop" data-thread-bots-pop>
          <ThreadAgents agents={agents} newest={newest} />
        </Surface>
      )}
    </span>
  );
}

/** The agents that have read `m` and no further, but for the one that wrote
 * it: its receipt's card says they read it (Arugula #1560). */
export function seenAt(agents: ChatThreadAgent[], m: ChatMessage): ChatThreadAgent[] {
  const wrote = (a: ChatThreadAgent) => m.agent?.machine === a.id && sessionSlug(m.agent?.session ?? "") === sessionSlug(a.name);
  return agents.filter((a) => !a.hosted && a.read_seq === m.seq && !wrote(a));
}

const keyOf = (a: ChatThreadAgent) => `${a.id}/${a.name}`;

/** The words a message `@`s, lowercased. Not in code, which names nobody. */
function atWords(text: string): Set<string> {
  const plain = text.replace(/```[\s\S]*?```|`[^`\n]*`/g, " ");
  return new Set([...plain.matchAll(/(?:^|[^\w@])@([\w./-]+)/g)].map((m) => m[1].toLowerCase().replace(/[.,]+$/, "")));
}

/** The agents a message names (#647): by `@session`, `@machine` or
 * `@machine/session`, as people write them. */
export function namedIn(agents: ChatThreadAgent[], text: string): ChatThreadAgent[] {
  const words = atWords(text);
  return agents.filter((a) => {
    const name = sessionSlug(a.name);
    const machine = machineHandle(a.machine_name);
    return (!!name && words.has(name)) || (!a.hosted && (words.has(machine) || (!!name && words.has(`${machine}/${name}`))));
  });
}

/** Whom else a message names: machines that hear the room but aren't in the
 * thread yet, or a session of one that hasn't spoken here. Control tells them
 * from the text, so all this says is what to call them. */
export function namedOutside(room: ChatRoomAgent[], agents: ChatThreadAgent[], text: string): string[] {
  const out: string[] = [];
  for (const word of atWords(text)) {
    const [machine, session] = word.split("/", 2);
    const a = room.find((r) => r.mentionable && machineHandle(r.machine_name) === machine);
    if (!a) continue;
    const inThread = agents.some((t) => !t.hosted && machineHandle(t.machine_name) === machine && (!session || sessionSlug(t.name) === session));
    if (!inThread) out.push(session ? `${session} on ${a.machine_name}` : a.machine_name);
  }
  return out;
}

/** Who in the thread a message wakes (#647): those it names, else those
 * chosen, else the thread's lead. Naming anyone at all replaces the choice and
 * the lead, whether or not they're in the thread yet. */
export function wakes(agents: ChatThreadAgent[], chosen: string[] | null, text: string, room: ChatRoomAgent[] = []): ChatThreadAgent[] {
  const named = namedIn(agents, text);
  if (named.length || namedOutside(room, agents, text).length) return named;
  if (chosen) return agents.filter((a) => chosen.includes(keyOf(a)));
  return agents.filter((a) => a.lead);
}

/** What a post sends for them. */
export function targets(list: ChatThreadAgent[]): ChatPostTarget[] {
  return list.map((a) => (a.hosted || !a.name ? { id: a.id } : { id: a.id, session: a.name }));
}

/** The To row above a thread's composer (#647): a chip per agent, and Nobody.
 * Naming an agent in the text picks it, for that message only, and one that
 * isn't in the thread yet gets a chip of its own while it's named. */
export function ToRow({ agents, chosen, setChosen, text, room = [] }: { agents: ChatThreadAgent[]; chosen: string[] | null; setChosen: (c: string[]) => void; text: string; room?: ChatRoomAgent[] }) {
  const led = useLedBoards();
  if (!agents.length) return null;
  const on = wakes(agents, chosen, text, room);
  const outside = namedOutside(room, agents, text);
  const named = namedIn(agents, text).length > 0 || outside.length > 0;
  const toggle = (a: ChatThreadAgent) => {
    const now = on.map(keyOf);
    setChosen(now.includes(keyOf(a)) ? now.filter((k) => k !== keyOf(a)) : [...now, keyOf(a)]);
  };
  return (
    <div class="thread-to" role="group" aria-label="Who this wakes" data-thread-to>
      <span class="thread-to-label">To</span>
      {agents.map((a) => (
        <ObjectChip
          key={keyOf(a)}
          pressed={on.includes(a)}
          disabled={named}
          title={named ? "Named in your message" : `on ${a.machine_name}`}
          data-thread-to-agent={keyOf(a)}
          onClick={() => toggle(a)}
        >
          {agentName(a, led)}
          {a.lead && agents.length > 1 ? " · lead" : ""}
          {a.state === "offline" ? " · offline" : ""}
        </ObjectChip>
      ))}
      {outside.map((who) => (
        <ObjectChip key={who} pressed disabled title="Named in your message" data-thread-to-named onClick={() => {}}>
          {who}
        </ObjectChip>
      ))}
      <ObjectChip pressed={on.length === 0 && !outside.length} disabled={named} data-thread-to-nobody onClick={() => setChosen([])}>
        Nobody
      </ObjectChip>
    </div>
  );
}
