// Who's in a thread's call and why it ended, in words (Arugula #1921): the
// parts of ./call that need no LiveKit, so scripts/chat-call.test.mjs runs
// them in node.

import type { CallJoining, InboxItem, JoinStage } from "../proto";

/** Someone in the call, you included, however many tabs they joined from. */
export interface CallPerson {
  /** An account, or a character's id (`agent`). */
  account: string;
  agent: boolean;
  name: string;
  me: boolean;
  /** Every one of their joins is muted. */
  muted: boolean;
  /** Muted because a phone stopped their microphone (Arugula #2222): the
   * screen locked, or the page went to the background. */
  paused: boolean;
  speaking: boolean;
  /** How many joins (tabs, devices) they're in it with. */
  joins: number;
}

/** Whose a participant is: an account, or a character (`agent`), as its
 * token's metadata says (#1920: `{"kind": "account" | "character", "id":
 * …}`); or a machine's transcriber (`transcriber`, Arugula #1922), which is
 * nobody in the call. The identity is never parsed: one without metadata
 * is a join of its own. */
export function whoseJoin(identity: string, metadata?: string): { id: string; agent: boolean; transcriber?: boolean } {
  if (metadata) {
    try {
      const m = JSON.parse(metadata) as { kind?: unknown; id?: unknown; account?: unknown };
      if (typeof m.id === "string" && m.id && m.kind === "transcriber") return { id: m.id, agent: false, transcriber: true };
      if (typeof m.id === "string" && m.id && (m.kind === "account" || m.kind === "character")) return { id: m.id, agent: m.kind === "character" };
      if (typeof m.account === "string" && m.account) return { id: m.account, agent: false };
    } catch {
      // Not ours: a join of its own.
    }
  }
  return { id: identity, agent: false };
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
  /** Its microphone was stopped by the phone (Arugula #2222). */
  paused: boolean;
  speaking: boolean;
}

/** Joins grouped by person: you first, then by name. */
export function peopleOf(joins: CallJoin[]): CallPerson[] {
  const by = new Map<string, CallPerson>();
  for (const j of joins) {
    const p = by.get(j.account);
    if (!p) {
      by.set(j.account, { account: j.account, agent: j.agent, name: j.name || j.account, me: j.me, muted: j.muted, paused: j.muted && j.paused, speaking: j.speaking, joins: 1 });
      continue;
    }
    p.me ||= j.me;
    p.muted &&= j.muted;
    // Paused only while none of their joins is talking.
    p.paused = p.muted && (p.paused || j.paused);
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

/** Why your microphone couldn't be opened, in words (Arugula #2041), by
 * the error's name (getUserMedia's DOMException, or LiveKit's own);
 * `secure` is whether the page may ask for one at all (https or localhost). */
export function micWords(e: { name?: string; message?: string }, secure = true): string {
  if (!secure) return "This page can't use a microphone: open it over https or on localhost.";
  switch (e.name) {
    case "NotAllowedError":
    case "PermissionDeniedError":
    case "SecurityError":
      return "Your microphone is blocked: allow it for this page in your browser or system settings, then Unmute.";
    case "NotFoundError":
    case "DevicesNotFoundError":
    case "OverconstrainedError":
      return "No microphone found: plug one in, then Unmute.";
    case "NotReadableError":
    case "TrackStartError":
    case "AbortError":
      return "Your microphone couldn't start: another app may be using it.";
    default:
      return `Couldn't open your microphone${e.message ? `: ${e.message}` : "."}`;
  }
}

/** When the desktop app on macOS was refused the microphone, what macOS
 * says of it (Arugula #2045): off for Arugula in System Settings, which the
 * bar offers to open (`settings`), or held by a profile. Null when macOS
 * isn't why. */
export function macMicWords(access: string | null): { words: string; settings: boolean } | null {
  if (access === "denied") return { words: "macOS has the microphone off for Arugula: turn it on in System Settings, then Unmute.", settings: true };
  if (access === "restricted") return { words: "Your Mac's settings don't let Arugula use the microphone.", settings: false };
  return null;
}

/** The call's transcriber (Arugula #1922): a machine's worker that writes
 * what's said into the thread. Its attributes say whether it's paused, and
 * by whom. */
export interface CallTranscriber {
  identity: string;
  name: string;
  /** Who paused it: their name; null while it transcribes. */
  pausedBy: string | null;
}

/** A transcriber's pause, from its attributes (`paused`, `paused_by`). */
export function pausedBy(attributes: Record<string, string> | undefined): string | null {
  if (!attributes?.paused) return null;
  return attributes.paused_by || "someone";
}

/** Why a character's talker can't speak on its machine (Arugula #2102),
 * from its join's `text_only` attribute: the first one's, or null. */
export function textOnly(joins: { attributes?: Record<string, string> }[]): string | null {
  return joins.map((j) => j.attributes?.text_only?.trim()).find(Boolean) || null;
}

/** Whether a character's talker is on the call but still reading its
 * notes (its pack, Arugula #2285), from its join's `stage` attribute. */
export function readingOf(joins: { attributes?: Record<string, string> }[]): boolean {
  return joins.some((j) => j.attributes?.stage === "reading");
}

/** How long a character is only "joining…" before the bar says why
 * (Arugula #2285). A warm join is on in about this. */
export const JOIN_SLOW_MS = 4000;

/** What the bar says of a character asked onto the call until it's on
 * with its notes (Arugula #2285), or null: "joining…" from the moment it's
 * asked; once that's been `JOIN_SLOW_MS` (`slow`) with the call's worker
 * not in the call yet (`worker`), that its machine is getting ready (the
 * worker starts there, and builds after an update), naming the machine
 * and why when it said (`joining`, Arugula #2303); on the call
 * (`joined`), while it reads its notes. */
export function joiningWords(
  name: string,
  at: { joined: boolean; reading: boolean; worker: boolean; slow: boolean; joining?: CallJoining | null },
): string | null {
  if (at.joined) return at.reading ? `${name} is reading its notes…` : null;
  if (at.slow && !at.worker) return `${name} is joining: ${at.joining ? JOIN_STAGE[at.joining.stage](at.joining.machine_name) : "getting its machine ready"}…`;
  return `${name} is joining…`;
}

/** Why a slow join is slow, as its machine (`on`, "" if unknown) said
 * (Arugula #2303). */
const JOIN_STAGE: Record<JoinStage, (on: string) => string> = {
  warming: (on) => `getting ready${onMachine(on)} (first call after an update)`,
  building: (on) => `setting up calls${onMachine(on)} (this takes a minute)`,
  starting: (on) => `starting${onMachine(on)}`,
};

function onMachine(name: string): string {
  return name ? ` on ${name}` : "";
}

/** One line of the live transcript: who said it, as the call shows them. */
export interface CallLine {
  id: string;
  name: string;
  me: boolean;
  text: string;
}

/** Your microphone as the call opens it (Arugula #2221): the browser takes
 * out what its speakers play, so a character's voice never comes back to it
 * through yours, and evens out your level and the room's noise. LiveKit's
 * defaults today; said here so they stay. */
export const MIC_CAPTURE = { echoCancellation: true, autoGainControl: true, noiseSuppression: true } as const;

/** How many lines the panel keeps: the thread has the rest. */
export const LINES_KEPT = 50;

/** `lines` with `line` added at the end, keeping the newest `LINES_KEPT`;
 * a line sent again (its id) replaces the one before. */
export function withLine(lines: CallLine[], line: CallLine): CallLine[] {
  const next = lines.filter((l) => l.id !== line.id);
  next.push(line);
  return next.slice(-LINES_KEPT);
}

/** A character that may be on the call (Arugula #2002), as control lists
 * it for the call bar: the reader's own, and whichever is on the call. */
export interface CallCharacterRow {
  key: string;
  name: string;
  mine: boolean;
  on: boolean;
  /** Why it can't join now. */
  cant?: string;
  /** Where its machine is in starting the call's worker for it, while
   * it's asked on (Arugula #2303). */
  joining?: CallJoining;
}

/** What the bar's add control is: "Add Chief" for the one character you
 * may add, "Add a character ▾" for several (a menu), or nothing. Only your
 * own, off the call, are offered; one that can't join now says why when
 * it's pressed. */
export function addControl(rows: CallCharacterRow[]): { label: string; menu: boolean; rows: CallCharacterRow[] } | null {
  const yours = rows.filter((c) => c.mine && !c.on);
  if (!yours.length) return null;
  if (yours.length === 1) return { label: `Add ${yours[0].name}`, menu: false, rows: yours };
  return { label: "Add a character", menu: true, rows: yours };
}

/** The character on the call: its row, if control listed it. */
export function onCall(rows: CallCharacterRow[]): CallCharacterRow | null {
  return rows.find((c) => c.on) ?? null;
}

/** Push-to-ask's packet (topic `ptt`), and the note key's (`call.note`,
 * Arugula #2257): held down, or let go. */
export function pttPacket(down: boolean): string {
  return JSON.stringify({ state: down ? "down" : "up" });
}

/** Who has a person's microphone among their joins (Arugula #2153): a
 * join that takes it ("Use this device") sends its other joins a claim,
 * numbered one past the highest it has seen. A claim outranks another by
 * its number, then by its join's identity, so two taken at once settle on
 * the same one everywhere. A join that has seen none yet holds `null`. */
export interface MicClaim {
  n: number;
  identity: string;
}

/** A claim's packet (topic `call.mic`). */
export function micPacket(n: number): string {
  return JSON.stringify({ n });
}

/** The claim in a packet from `identity`, or null when it isn't one. */
export function micClaim(text: string, identity: string): MicClaim | null {
  try {
    const { n } = JSON.parse(text) as { n?: unknown };
    return typeof n === "number" && Number.isSafeInteger(n) && n > 0 ? { n, identity } : null;
  } catch {
    return null;
  }
}

/** Whether `a` outranks `b`: the join that sent it has the microphone. */
export function outranks(a: MicClaim, b: MicClaim | null): boolean {
  if (!b) return true;
  return a.n !== b.n ? a.n > b.n : a.identity > b.identity;
}

/** Whether the phone stopped a microphone that was on (Arugula #2222):
 * iOS mutes, or ends, a page's microphone track when the screen locks or
 * the page goes to the background, and no page can stop it. `track` is the
 * published microphone's, or null when there's none. */
export function micStopped(track: { muted: boolean; readyState: string } | null): boolean {
  return !!track && (track.muted || track.readyState === "ended");
}

/** What the bar says when your microphone paused: when the screen locked
 * if the page was hidden meanwhile, else something else on the phone took
 * it (a phone call, Siri). On an iPhone or iPad, where the app holds a
 * thread's call with the screen locked (Arugula #2228), it says so. */
export function pausedWords(hidden: boolean, ios = false): string {
  if (!hidden) return "Your mic paused: something else on your phone took it.";
  return ios ? "Your mic paused when the screen locked. Use the Arugula app to keep talking with the screen locked." : "Your mic paused when the screen locked.";
}

/** What the others' bar says of the people whose microphone paused, or
 * null when nobody's did. */
export function othersPausedWords(people: { name: string; me: boolean; paused: boolean }[]): string | null {
  const names = people.filter((p) => p.paused && !p.me).map((p) => p.name);
  if (!names.length) return null;
  const who = names.length === 1 ? names[0] : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
  return names.length === 1 ? `${who}'s mic paused when their phone locked: they can hear you but you can't hear them.` : `${who}'s mics paused when their phones locked: they can hear you but you can't hear them.`;
}

/** A paused packet (topic `call.paused`): this join's microphone was
 * stopped by the phone, or is back. */
export function pausedPacket(paused: boolean): string {
  return JSON.stringify({ paused });
}

/** Whether a paused packet says paused; null when it isn't one. */
export function pausedOf(text: string): boolean | null {
  try {
    const { paused } = JSON.parse(text) as { paused?: unknown };
    return typeof paused === "boolean" ? paused : null;
  } catch {
    return null;
  }
}

/** Who's on a room's call as control says (`ChatRoomCall`, Arugula #2016),
 * for its readers who aren't (Arugula #2216): how many, and who in a line
 * ("Ada, Sam and 2 more"). A name a server before them left out counts in
 * "more". */
export function onCallWho(call: { people: string[]; characters?: string[]; names?: string[] } | undefined): { on: number; who: string } {
  const on = (call?.people.length ?? 0) + (call?.characters?.length ?? 0);
  const names = (call?.names ?? []).filter(Boolean).slice(0, on);
  const shown = names.slice(0, names.length > 3 ? 2 : 3);
  const more = on - shown.length;
  if (!shown.length) return { on, who: on === 1 ? "1 person" : `${on} people` };
  if (more > 0) return { on, who: `${shown.join(", ")} and ${more} more` };
  return { on, who: shown.length === 1 ? shown[0] : `${shown.slice(0, -1).join(", ")} and ${shown[shown.length - 1]}` };
}

/** The kinds of card a call's bar shows (Arugula #2331). */
const CARD_KINDS = new Set(["approval", "todo", "board_ask"]);

/** A card raised this long before you joined the call still shows: it was
 * raised as you joined. */
export const CARD_BEFORE_MS = 60_000;

/** The newest card waiting on you (`me`) that was raised since you joined
 * the call (`since`, ms), and how many more: the call bar's card row
 * (Arugula #2331), so you can answer the card the call is waiting on
 * without hunting through chat. Older ones are your Inbox's. */
export function waitingCard(items: readonly InboxItem[], me: string | null, since: number): { item: InboxItem; more: number } | null {
  const mine = items
    .filter((i) => CARD_KINDS.has(i.kind) && i.counts && !i.done_at && (!i.for || i.for === me) && i.since >= since - CARD_BEFORE_MS)
    .sort((a, b) => b.since - a.since);
  return mine.length ? { item: mine[0], more: mine.length - 1 } : null;
}
