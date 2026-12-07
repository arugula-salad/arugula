// A thread's voice call (Arugula #1921, aru-146): one LiveKit room per
// thread, joined from the room's 📞 with a token control mints for a reader
// of the thread (#1920). One call at a time per page; it outlives the view
// that started it, so moving between rooms keeps you in it.
//
// livekit-client loads only when a call starts, so a page that never calls
// doesn't pay for it (as the presence client did).
//
// What #1900's live test asked of it:
// - one person on two tabs or devices is two joins, never a silent kick:
//   control gives each join its own identity (`acct:<account>:<join id>`), and
//   the bar shows the person once (`people`);
// - a disconnect is loud: its reason in words and a Rejoin (`ended`);
// - a browser that blocks playback until a click says so (`blocked`), and
//   `startAudio` from that click plays the call;
// - every remote participant's audio plays, whoever joined first.

import type { Participant, RemoteTrack, Room } from "livekit-client";
import { call as controlCall } from "../chat-store";
import type { ChatCallTicket } from "../proto";
import { endedWords, peopleOf, whoseJoin, type CallJoin, type CallPerson } from "./call-people.ts";

export type { CallPerson } from "./call-people.ts";

/** Control's token for `room`'s call: the one call the web makes for it. */
export function callTicket(room: string): Promise<ChatCallTicket> {
  return controlCall<ChatCallTicket>("POST", `/api/chat/rooms/${encodeURIComponent(room)}/call`);
}

export type CallPhase = "joining" | "on" | "reconnecting" | "ended";

export interface CallState {
  /** The chat room (thread) the call is on. */
  room: string;
  phase: CallPhase;
  people: CallPerson[];
  /** Your microphone is off (or there's none). */
  muted: boolean;
  /** No microphone could be opened: you're listening only. */
  noMic: boolean;
  /** The browser won't play the call until a click (`startAudio`). */
  blocked: boolean;
  /** What's said is transcribed into the thread: the ticket's word, false
   * until it comes. Only then does the bar say so. */
  transcribed: boolean;
  /** You've closed the join banner saying the call is transcribed. */
  bannerSeen: boolean;
  /** Why it ended, in words, unless you left. */
  ended?: string;
}

let state: CallState | null = null;
/** Each join's number: a join that isn't the latest stops where it is. */
let attempts = 0;
let live: { room: Room; players: Map<RemoteTrack, HTMLMediaElement> } | null = null;
const listeners = new Set<() => void>();

const tell = () => {
  for (const fn of listeners) fn();
};

const set = (next: Partial<CallState>) => {
  if (!state) return;
  state = { ...state, ...next };
  tell();
};

/** The call on this page, or null. */
export const currentCall = (): CallState | null => state;

export function subscribeCall(fn: () => void): () => void {
  listeners.add(fn);
  return () => void listeners.delete(fn);
}

/** Start or join `room`'s call. Leaves any other call first. */
export async function joinCall(room: string): Promise<void> {
  if (state && state.room === room && state.phase !== "ended") return;
  await leaveCall();
  const attempt = ++attempts;
  state = { room, phase: "joining", people: [], muted: false, noMic: false, blocked: false, transcribed: false, bannerSeen: false };
  tell();
  const latest = () => attempt === attempts && state !== null;
  let ticket: ChatCallTicket;
  try {
    ticket = await callTicket(room);
  } catch (e) {
    if (latest()) set({ phase: "ended", ended: `Couldn't start the call: ${(e as Error).message}` });
    return;
  }
  if (!latest()) return;
  set({ transcribed: ticket.transcribed });
  const lk = await import("livekit-client");
  if (!latest()) return;
  const { Room: LkRoom, RoomEvent, Track, DisconnectReason } = lk;
  const r = new LkRoom({ adaptiveStream: false, dynacast: false });
  const players = new Map<RemoteTrack, HTMLMediaElement>();
  live = { room: r, players };
  let connected = false;
  const joinOf = (p: Participant, me: boolean, speaking: Set<string>): CallJoin => {
    const mic = p.getTrackPublication(Track.Source.Microphone);
    const whose = whoseJoin(p.identity, p.metadata, p.attributes);
    return {
      identity: p.identity,
      account: whose.id,
      agent: whose.agent,
      name: p.name || "",
      me,
      muted: !mic || mic.isMuted,
      speaking: speaking.has(p.identity),
    };
  };
  const people = () => {
    if (live?.room !== r) return;
    const speaking = new Set(r.activeSpeakers.map((p) => p.identity));
    const me = r.localParticipant;
    set({
      people: peopleOf([joinOf(me, true, speaking), ...[...r.remoteParticipants.values()].map((p) => joinOf(p, false, speaking))]),
      muted: !me.isMicrophoneEnabled,
    });
  };
  // Every remote audio track plays from an element of its own, out of
  // sight, whoever published it and whenever they joined.
  const play = (track: RemoteTrack) => {
    if (track.kind !== Track.Kind.Audio || players.has(track)) return;
    const el = track.attach();
    el.hidden = true;
    el.dataset.callAudio = "";
    document.body.append(el);
    players.set(track, el);
  };
  const stop = (track: RemoteTrack) => {
    for (const el of track.detach()) el.remove();
    players.get(track)?.remove();
    players.delete(track);
  };
  r.on(RoomEvent.TrackSubscribed, (track) => (play(track), people()))
    .on(RoomEvent.TrackUnsubscribed, (track) => (stop(track), people()))
    .on(RoomEvent.ParticipantConnected, people)
    .on(RoomEvent.ParticipantDisconnected, people)
    .on(RoomEvent.ParticipantNameChanged, people)
    .on(RoomEvent.ParticipantMetadataChanged, people)
    .on(RoomEvent.TrackPublished, people)
    .on(RoomEvent.TrackUnpublished, people)
    .on(RoomEvent.TrackMuted, people)
    .on(RoomEvent.TrackUnmuted, people)
    .on(RoomEvent.LocalTrackPublished, people)
    .on(RoomEvent.LocalTrackUnpublished, people)
    .on(RoomEvent.ActiveSpeakersChanged, people)
    .on(RoomEvent.AudioPlaybackStatusChanged, () => live?.room === r && set({ blocked: !r.canPlaybackAudio }))
    .on(RoomEvent.Reconnecting, () => live?.room === r && set({ phase: "reconnecting" }))
    .on(RoomEvent.Reconnected, () => live?.room === r && set({ phase: "on" }))
    .on(RoomEvent.Disconnected, (why) => {
      for (const t of [...players.keys()]) stop(t);
      // While connecting, connect's own error says more.
      if (live?.room !== r || !connected) return;
      live = null;
      const words = endedWords(why === undefined ? undefined : DisconnectReason[why]);
      if (words === null) {
        state = null;
        tell();
      } else set({ phase: "ended", ended: words, people: [], blocked: false });
    });
  try {
    await r.connect(ticket.url, ticket.token);
    connected = true;
  } catch (e) {
    if (live?.room === r) {
      live = null;
      set({ phase: "ended", ended: `Couldn't connect to the call: ${(e as Error).message}` });
    }
    return;
  }
  if (live?.room !== r) return void r.disconnect();
  // Those who were here first: their tracks may have come before the
  // handlers saw them.
  for (const p of r.remoteParticipants.values())
    for (const pub of p.trackPublications.values()) if (pub.track) play(pub.track as RemoteTrack);
  set({ phase: "on", blocked: !r.canPlaybackAudio });
  try {
    await r.localParticipant.setMicrophoneEnabled(true);
  } catch {
    // No microphone, or not allowed: in the call, listening.
    if (live?.room === r) set({ noMic: true });
  }
  people();
}

/** Leave the call (nothing if there's none). */
export async function leaveCall(): Promise<void> {
  attempts++;
  const was = live;
  live = null;
  state = null;
  tell();
  if (was) {
    for (const el of was.players.values()) el.remove();
    await was.room.disconnect();
  }
}

/** Join the same room again after a disconnect. */
export function rejoinCall(): Promise<void> {
  const room = state?.room;
  if (!room) return Promise.resolve();
  state = null;
  return joinCall(room);
}

export async function setCallMuted(muted: boolean): Promise<void> {
  const r = live?.room;
  if (!r) return;
  try {
    await r.localParticipant.setMicrophoneEnabled(!muted);
    set({ muted, noMic: false });
  } catch {
    set({ muted: true, noMic: true });
  }
}

/** From a click: play the call the browser blocked. */
export async function startCallAudio(): Promise<void> {
  const r = live?.room;
  if (!r) return;
  await r.startAudio();
  set({ blocked: !r.canPlaybackAudio });
}

export const seeCallBanner = () => set({ bannerSeen: true });
