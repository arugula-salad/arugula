// Who's in a thread's call and why it ended, in words (Arugula #1921): the
// parts of ./call that need no LiveKit, so scripts/chat-call.test.mjs runs
// them in node.

/** Someone in the call, you included, however many tabs they joined from. */
export interface CallPerson {
  /** An account, or a character's id (`agent`). */
  account: string;
  agent: boolean;
  name: string;
  me: boolean;
  /** Every one of their joins is muted. */
  muted: boolean;
  speaking: boolean;
  /** How many joins (tabs, devices) they're in it with. */
  joins: number;
}

/** Whose a participant is: an account, or a character (`agent`). Control
 * (#1920) names each join `acct:<account>:<join id>` or `chr:<character>:<join
 * id>`, with the kind and id in its metadata; an older or other token may
 * say `{"account": …}`, or have only `<account>:<join id>`. */
export function whoseJoin(identity: string, metadata?: string, attributes?: Record<string, string>): { id: string; agent: boolean } {
  if (attributes?.account) return { id: attributes.account, agent: false };
  if (metadata) {
    try {
      const m = JSON.parse(metadata) as { account?: unknown; kind?: unknown; id?: unknown };
      if (typeof m.account === "string" && m.account) return { id: m.account, agent: false };
      if (typeof m.id === "string" && m.id && (m.kind === "acct" || m.kind === "chr")) return { id: m.id, agent: m.kind === "chr" };
    } catch {
      // Not ours: the identity says.
    }
  }
  const parts = identity.split(":");
  if (parts.length >= 3 && (parts[0] === "acct" || parts[0] === "chr")) return { id: parts.slice(1, -1).join(":"), agent: parts[0] === "chr" };
  const at = identity.lastIndexOf(":");
  return { id: at > 0 ? identity.slice(0, at) : identity, agent: false };
}

/** One join, as LiveKit says it. */
export interface CallJoin {
  identity: string;
  /** Whose (./whoseJoin): an account, or a character's id. */
  account: string;
  agent: boolean;
  name: string;
  me: boolean;
  muted: boolean;
  speaking: boolean;
}

/** Joins grouped by person: you first, then by name. */
export function peopleOf(joins: CallJoin[]): CallPerson[] {
  const by = new Map<string, CallPerson>();
  for (const j of joins) {
    const p = by.get(j.account);
    if (!p) {
      by.set(j.account, { account: j.account, agent: j.agent, name: j.name || j.account, me: j.me, muted: j.muted, speaking: j.speaking, joins: 1 });
      continue;
    }
    p.me ||= j.me;
    p.muted &&= j.muted;
    p.speaking ||= j.speaking;
    p.joins += 1;
    if (j.me && j.name) p.name = j.name;
  }
  return [...by.values()].sort((a, b) => Number(b.me) - Number(a.me) || a.name.localeCompare(b.name));
}

/** Why a call ended, in words, by LiveKit's `DisconnectReason` name; null
 * when you left it yourself. */
export function endedWords(reason: string | undefined): string | null {
  switch (reason) {
    case "CLIENT_INITIATED":
      return null;
    case "DUPLICATE_IDENTITY":
      return "You joined this call from another tab or device, which took this one's place.";
    case "PARTICIPANT_REMOVED":
      return "You were removed from the call.";
    case "ROOM_DELETED":
    case "ROOM_CLOSED":
      return "The call ended.";
    case "SERVER_SHUTDOWN":
    case "MIGRATION":
      return "The call's server restarted.";
    case "JOIN_FAILURE":
    case "CONNECTION_TIMEOUT":
      return "Couldn't connect to the call.";
    case "MEDIA_FAILURE":
      return "The call's audio couldn't get through your network.";
    case "SIGNAL_CLOSE":
    case "STATE_MISMATCH":
      return "The connection to the call dropped.";
    default:
      return "You were disconnected from the call.";
  }
}
