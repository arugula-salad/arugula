// A room's guided session on the page (Arugula #2241, on #2240's object):
// the running one, else the last, read from control and kept here for the
// call bar's pane. Anyone's move reaches every page on the call: control
// says `ChatLive::Guided {room, id, rev}` to the room's readers, and the
// page reads what's new (`after` its log's last seq). So a talker's step
// word (#2242) moves the pane as a tap does.
//
// - Control tells only a stream that has the room open, so while a pane
//   watches a room, the page keeps it open (`chat.keepOpen`), and reads
//   again when it comes back into view (a phone's locked screen) or the
//   stream comes back after missing something.
// - Every move has a key of its own, so a move sent again after a dropped
//   answer changes nothing twice; Next and Back carry `from`, so two
//   people pressing Next at once move it once.
// - A move answers the session and its own entries; a gap in the log
//   (another move landed between) is read to fill it.
// - A control without guided sessions (a bare 404 or a 405 for the route,
//   as one released before cloud#602 answers) shows nothing of them, and
//   no error: `supported` is false.

import { chat, call, ChatError } from "../chat-store";
import { platformFetch } from "../maintenance";
import type { GuidedEntry, GuidedMove, GuidedMoved, GuidedRecorder, GuidedRecorders, GuidedSession, GuidedStart } from "../proto";
import { guidedAnswer, wholeTo, withEntries } from "./guided-words.ts";

export type GuidedView = {
  /** The running one, else the last; null when the room never had one. */
  session: GuidedSession | null;
  /** Read once at least. */
  loaded: boolean;
  /** Why the last read or move failed, in words; empty when it didn't. */
  error: string;
  /** Whether control has guided sessions: false for one that doesn't yet,
   * where the call bar shows nothing of them. */
  supported: boolean;
};

type Watch = GuidedView & {
  users: number;
  reading: boolean;
  /** A read asked for while one was out: run it after (`true`: the room's,
   * whatever is kept). */
  again: string | true | null;
  stop: (() => void) | null;
};

const watches = new Map<string, Watch>();
const listeners = new Set<() => void>();
const emit = () => {
  for (const fn of [...listeners]) fn();
};

const enc = encodeURIComponent;
const base = (room: string) => `/api/chat/rooms/${enc(room)}/guided`;

const EMPTY: GuidedView = { session: null, loaded: false, error: "", supported: true };

/** What the page knows of `room`'s guided session. */
export function guidedOf(room: string): GuidedView {
  return watches.get(room) ?? EMPTY;
}

export function subscribeGuided(fn: () => void): () => void {
  listeners.add(fn);
  return () => void listeners.delete(fn);
}

/** Watch `room`'s guided session while the returned stop isn't called:
 * read it, hear it move, and keep the room open on the stream for it. */
export function watchGuided(room: string): () => void {
  let w = watches.get(room);
  if (!w) {
    w = { ...EMPTY, users: 0, reading: false, again: null, stop: null };
    watches.set(room, w);
  }
  if (!w.users++) {
    const key = {};
    const offLive = chat.onGuided(room, (id, rev) => {
      const s = watches.get(room)?.session;
      if (s?.id === id && rev <= s.rev) return;
      void read(room, id);
    });
    const offCatchUp = chat.onCatchUp(() => void read(room, true));
    const seen = () => document.visibilityState === "visible" && void read(room, true);
    addEventListener("visibilitychange", seen);
    chat.keepOpen(room, key);
    w.stop = () => {
      offLive();
      offCatchUp();
      removeEventListener("visibilitychange", seen);
      chat.keepOpen(null, key);
    };
    void read(room, true);
  }
  return () => {
    const v = watches.get(room);
    if (!v || --v.users) return;
    v.stop?.();
    v.stop = null;
  };
}

/** Keep `got` as `room`'s guided session, its log `entries` added to what
 * the page has of the same one. An older rev of the same one adds its
 * entries and changes nothing else. */
function keep(room: string, got: GuidedSession, entries: readonly GuidedEntry[]) {
  const w = watches.get(room);
  if (!w) return;
  const was = w.session?.id === got.id ? w.session : null;
  const log = withEntries(was?.log ?? [], entries);
  w.session = was && got.rev < was.rev ? { ...was, log } : { ...got, log };
  w.loaded = true;
  w.error = "";
  w.supported = true;
  emit();
}

/** GET a guided session's path, as `guidedAnswer` reads control's answer. */
async function get(path: string) {
  const res = await platformFetch(path, { credentials: "same-origin" });
  return guidedAnswer(res.status, await res.json().catch(() => null));
}

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Read `room`'s guided session: `id`'s news after the log the page has,
 * or (`true`) the room's own again, as after a gap in the stream. */
async function read(room: string, what: string | true) {
  const w = watches.get(room);
  if (!w) return;
  if (w.reading) {
    w.again = w.again === true || what === true ? true : what;
    return;
  }
  w.reading = true;
  try {
    const s = w.session;
    // `id`'s news, or (a new one, or a catch-up) the room's running one,
    // else its last.
    const a = await get(s && what !== true && what === s.id ? `${base(room)}/${enc(s.id)}?after=${wholeTo(s.log)}` : base(room));
    if (a.kind === "session") keep(room, a.session, a.session.log);
    else {
      w.loaded = true;
      if (a.kind === "failed") w.error = a.words;
      else {
        w.session = null;
        w.error = "";
        w.supported = a.kind === "none";
      }
      emit();
    }
  } catch (e) {
    w.loaded = true;
    w.error = words(e);
    emit();
  } finally {
    w.reading = false;
    const again = w.again;
    w.again = null;
    if (again !== null) void read(room, again);
  }
}

/** A move's own name: a retry of the same move with it changes nothing. */
const moveKey = () => `page:${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`;

/** Send one move: kept as control answers it, the log read to fill any
 * gap. A move that couldn't reach control is sent once more, with its key,
 * so it lands once. Rejects with control's words. */
export async function moveGuided(room: string, id: string, op: GuidedMove) {
  const body: GuidedMove = { ...op, key: op.key ?? moveKey() };
  let moved: GuidedMoved;
  try {
    moved = await call<GuidedMoved>("POST", `${base(room)}/${enc(id)}/moves`, body);
  } catch (e) {
    if (e instanceof ChatError) throw e;
    moved = await call<GuidedMoved>("POST", `${base(room)}/${enc(id)}/moves`, body);
  }
  keep(room, moved.session, moved.entries);
  const s = watches.get(room)?.session;
  const last = s?.log.at(-1)?.seq ?? 0;
  if (s && wholeTo(s.log) < last) void read(room, s.id);
}

/** Start a guided session on `room`'s call, from a Doc's section or as the
 * next run of one that ended (`continues`). Rejects with control's words
 * (one is running already, the section has no steps). */
export async function startGuided(room: string, start: GuidedStart) {
  const got = await call<GuidedSession>("POST", base(room), start);
  keep(room, got, got.log);
}

/** The person's machines that can record the guided session's screen now
 * (Arugula #2244): their own, online, that cut clips. */
export async function recordersOf(room: string, id: string): Promise<GuidedRecorder[]> {
  return (await call<GuidedRecorders>("GET", `${base(room)}/${enc(id)}/record`)).machines;
}

/** Say the screen is being recorded on `machine`: control asks it, then
 * marks the recording. Rejects with control's words (it's offline, or
 * can't cut clips). */
export async function recordGuided(room: string, id: string, machine: string) {
  const moved = await call<GuidedMoved>("POST", `${base(room)}/${enc(id)}/record`, { machine });
  keep(room, moved.session, moved.entries);
}
