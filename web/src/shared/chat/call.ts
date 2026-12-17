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
//   control gives each join its own identity, and the bar shows the person
//   once, by the token's metadata (`people`);
// - a disconnect is loud: its reason in words and a Rejoin (`ended`);
// - a browser that blocks playback until a click says so (`blocked`), and
//   `startAudio` from that click plays the call;
// - every remote participant's audio plays, whoever joined first.
//
// A call can be transcribed (Arugula #1922): a machine's worker joins it as
// a participant of its own (`kind: "transcriber"`), which is nobody in the
// call. Its attributes say who paused it; its lines come as text streams
// on `lk.transcription`, for the bar's live panel; and anyone in the call
// pauses or resumes it with a data packet on `transcript.control`.
//
// A character can be on the call (Arugula #2002): its owner adds it from
// the bar ("Add Chief"), and control moves the call's worker to the
// machine running it, which then speaks as it when it's addressed. Anyone
// on the call removes it. Holding push-to-ask sends `ptt` packets to the
// worker, so what you say while holding is for the character; holding the
// note key sends `call.note` ones, so it's a guided session's note, logged
// with nothing said (Arugula #2257).
//
// Each person turns characters' voices off for themselves (Arugula #2066):
// their page plays no character's audio, by the track's participant,
// while its lines still show in the live panel and the thread. Off, a
// character's track stays subscribed but has no element, which LiveKit
// can't unmute (it resets `muted` on its own), and on attaches one at once.
// This browser remembers it, for every call.
//
// One person's joins share one microphone (Arugula #2153): the newest join
// speaks, and an older one stops publishing its microphone and offers "Use
// this device", which takes it back with a claim to the others
// (`call.mic`, ./call-people's `MicClaim`). They all keep hearing the call.
//
// A phone stops a page's microphone when its screen locks or the page goes
// to the background (Arugula #2222: iOS mutes or ends the track, and no
// page can keep it). Seen from the track's own events or when the page
// comes back, the join mutes its microphone, so the others see it muted
// rather than silent, tells them why (`call.paused`), and the bar says so
// with Resume, which opens the microphone again.
//
// Asked to hang up by its owner when they're alone on the call with it
// (Arugula #2230), a character says goodbye and sends their joins
// `call.end`: each leaves the call as on Leave, and the call's summary
// follows. Only a character's join is listened to.

import type { LocalAudioTrack, Participant, RemoteTrack, Room } from "livekit-client";
import { chat, call as controlCall } from "../chat-store";
import { macMicAccess } from "../desktop";
import type { CallCharacter, CallCharacters, ChatCallTicket } from "../proto";
import {
  endedWords,
  macMicWords,
  MIC_CAPTURE,
  micClaim,
  micPacket,
  micStopped,
  micWords,
  outranks,
  pausedBy,
  pausedOf,
  pausedPacket,
  pausedWords,
  peopleOf,
  pttPacket,
  readingOf,
  textOnly,
  whoseJoin,
  withLine,
  type CallJoin,
  type CallLine,
  type CallPerson,
  type CallTranscriber,
  type MicClaim,
} from "./call-people.ts";

export type { CallLine, CallPerson, CallTranscriber } from "./call-people.ts";
export type { CallCharacter } from "../proto";

/** The worker's live lines (LiveKit's transcription topic), and where a
 * person pauses or resumes it. */
const LINES_TOPIC = "lk.transcription";
const CONTROL_TOPIC = "transcript.control";
/** Push-to-ask: held, then let go, to the worker. */
const PTT_TOPIC = "ptt";
/** The note key (Arugula #2257): held, then let go, to the worker. */
const NOTE_TOPIC = "call.note";
/** A join of yours taking your microphone from the others (Arugula #2153). */
const MIC_TOPIC = "call.mic";
/** The phone stopped a join's microphone, or it's back (Arugula #2222). */
const PAUSED_TOPIC = "call.paused";
/** Your character hung up for you (Arugula #2230). */
const END_TOPIC = "call.end";
/** Where this browser keeps characters' voices off. */
const VOICES_KEY = "arugula.call.voices";

function voicesKept(): boolean {
  try {
    return localStorage.getItem(VOICES_KEY) !== "off";
  } catch {
    return true;
  }
}

/** Control's token for `room`'s call: the one call the web makes for it. */
export function callTicket(room: string): Promise<ChatCallTicket> {
  return controlCall<ChatCallTicket>("POST", `/api/chat/rooms/${encodeURIComponent(room)}/call`);
}

const charactersPath = (room: string) => `/api/chat/rooms/${encodeURIComponent(room)}/call/characters`;

export type CallPhase = "joining" | "on" | "reconnecting" | "ended";

export interface CallState {
  /** The chat room (thread) the call is on. */
  room: string;
  phase: CallPhase;
  people: CallPerson[];
  /** Your microphone is off (or there's none). */
  muted: boolean;
  /** Why no microphone could be opened, in words (Arugula #2041): you're
   * listening only, and the bar says why. */
  noMic: string | null;
  /** macOS has the microphone off for the desktop app: the bar offers its
   * settings (Arugula #2045). */
  micSettings: boolean;
  /** The browser won't play the call until a click (`startAudio`). */
  blocked: boolean;
  /** What's said is transcribed into the thread: the ticket's word, false
   * until it comes, then the transcriber's own once it's in the call. Only
   * then does the bar say so. */
  transcribed: boolean;
  /** The call's transcriber, while it's in the call. */
  transcriber: CallTranscriber | null;
  /** What it heard since you joined, oldest first; the thread has what
   * came before. */
  lines: CallLine[];
  /** The characters you may add, and the one on the call (Arugula #2002),
   * as control lists them. */
  characters: CallCharacter[];
  /** Why the character on the call can't speak, from its join (Arugula
   * #2102): its replies are only written. */
  textOnly: string | null;
  /** The character on the call is still reading its notes, from its join
   * (Arugula #2285). */
  reading: boolean;
  /** The character you just asked onto the call, by its key, until
   * control answers (Arugula #2285): the bar says it's joining at once. */
  adding: string | null;
  /** You're holding push-to-ask. */
  asking: boolean;
  /** You're holding the note key (Arugula #2257). */
  noting: boolean;
  /** Characters' voices play for you (Arugula #2066): off, you read what
   * they say instead. */
  voices: boolean;
  /** Another join of yours (a newer one, or one that took it back) has
   * your microphone (Arugula #2153): this one's is off, and the bar offers
   * "Use this device". */
  elsewhere: boolean;
  /** The phone stopped your microphone (Arugula #2222), in words: it's
   * muted, and the bar offers Resume. */
  micPaused: string | null;
  /** You've closed the join banner saying the call is transcribed. */
  bannerSeen: boolean;
  /** Why it ended, in words, unless you left. */
  ended?: string;
  /** When you joined it (ms): its bar shows the cards raised for you
   * since (Arugula #2331). */
  since: number;
}

let state: CallState | null = null;
/** Each join's number: a join that isn't the latest stops where it is. */
let attempts = 0;
/** The call's room, each remote audio track playing and its element, and
 * the characters' audio tracks (Arugula #2066), by whose they are. */
type Live = { room: Room; players: Map<RemoteTrack, HTMLMediaElement>; voices: Map<RemoteTrack, { identity: string; id: string }>; take: () => Promise<void>; resume: () => Promise<void> };
let live: Live | null = null;
const listeners = new Set<() => void>();

const tell = () => {
  for (const fn of listeners) fn();
};

const set = (next: Partial<CallState>) => {
  if (!state) return;
  state = { ...state, ...next };
  tell();
};

/** How long the bar waits after the call's room changes before it reads
 * its characters again, so a burst of changes reads them once. */
const ROOM_RELOAD_MS = 500;

/** Stops hearing that the call's room changed. */
let roomHeard: (() => void) | null = null;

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
  // A character that couldn't join is taken off in control, which says
  // the room changed: the bar reads its characters again (Arugula #2090).
  // Only while it's on, and once for a burst (people joining at once).
  let soon: ReturnType<typeof setTimeout> | undefined;
  const unheard = chat.onRoom(room, () => {
    if (state?.room !== room || state.phase !== "on") return;
    clearTimeout(soon);
    soon = setTimeout(() => void loadCharacters(room), ROOM_RELOAD_MS);
  });
  roomHeard = () => {
    clearTimeout(soon);
    unheard();
  };
  state = { room, phase: "joining", people: [], muted: false, noMic: null, micSettings: false, blocked: false, transcribed: false, transcriber: null, lines: [], characters: [], textOnly: null, reading: false, adding: null, asking: false, noting: false, voices: voicesKept(), elsewhere: false, micPaused: null, bannerSeen: false, since: Date.now() };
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
  const { Room: LkRoom, RoomEvent, Track, TrackEvent, DisconnectReason } = lk;
  const r = new LkRoom({ adaptiveStream: false, dynacast: false, audioCaptureDefaults: MIC_CAPTURE });
  const players = new Map<RemoteTrack, HTMLMediaElement>();
  const voices: Live["voices"] = new Map();
  // The highest microphone claim this join has seen among yours.
  let top: MicClaim | null = null;
  const yours = (p: Participant) => {
    const whose = whoseJoin(p.identity, p.metadata);
    return !whose.agent && !whose.transcriber && p.identity !== r.localParticipant.identity && whose.id === whoseJoin(r.localParticipant.identity, r.localParticipant.metadata).id;
  };
  /** No microphone published here, nor open: the others don't get a
   * muted track from it, and the device's microphone light goes out. */
  const micOff = async () => {
    const mic = r.localParticipant.getTrackPublication(Track.Source.Microphone)?.track;
    if (mic) await r.localParticipant.unpublishTrack(mic);
  };
  /** Your microphone off here: another join of yours has it. */
  const yieldMic = async () => {
    if (live?.room !== r) return;
    set({ elsewhere: true, micPaused: null });
    await micOff().catch(() => {});
    people();
  };
  /** Take your microphone from your other joins: open it here, then tell
   * them, unless one outranked this claim meanwhile. */
  const take = async () => {
    const claim = { n: (top?.n ?? 0) + 1, identity: r.localParticipant.identity };
    top = claim;
    await openMic(r);
    if (top !== claim) return void (await yieldMic());
    set({ elsewhere: false });
    const to = [...r.remoteParticipants.values()].filter(yours).map((p) => p.identity);
    if (to.length) await r.localParticipant.publishData(new TextEncoder().encode(micPacket(claim.n)), { reliable: true, topic: MIC_TOPIC, destinationIdentities: to });
  };
  // Others' joins whose microphone their phone stopped (Arugula #2222).
  const paused = new Set<string>();
  const micTrack = () => r.localParticipant.getTrackPublication(Track.Source.Microphone)?.track;
  const tellPaused = (on: boolean) => r.localParticipant.publishData(new TextEncoder().encode(pausedPacket(on)), { reliable: true, topic: PAUSED_TOPIC }).catch(() => {});
  // The page was hidden since the microphone was last seen working.
  let hidden = document.visibilityState === "hidden";
  /** Whether the phone stopped your microphone: if so it's muted here,
   * so the others see it, they're told why, and the bar says so. */
  const check = () => {
    if (live?.room !== r || !state || state.micPaused || state.elsewhere) return;
    const mic = micTrack();
    if (!mic || mic.isMuted || !micStopped(mic.mediaStreamTrack)) return;
    set({ micPaused: pausedWords(hidden, /iPhone|iPad/.test(navigator.userAgent)) });
    void r.localParticipant
      .setMicrophoneEnabled(false)
      .catch(() => {})
      .then(() => (people(), tellPaused(true)));
  };
  const seen = () => {
    if (live?.room !== r) return document.removeEventListener("visibilitychange", seen);
    if (document.visibilityState === "hidden") hidden = true;
    check();
    if (document.visibilityState === "visible") hidden = false;
  };
  document.addEventListener("visibilitychange", seen);
  /** Open your microphone again after the phone stopped it: a stopped
   * track is opened anew, since unmuting it alone hears nothing. */
  const resume = async () => {
    const mic = micTrack();
    if (mic && micStopped(mic.mediaStreamTrack)) await (mic as LocalAudioTrack).restartTrack(MIC_CAPTURE);
    // LiveKit paused sending 5 s after the phone muted it.
    if (mic?.isUpstreamPaused) await mic.resumeUpstream();
    await openMic(r);
    hidden = document.visibilityState === "hidden";
    set({ micPaused: null });
    await tellPaused(false);
  };
  const here: Live = { room: r, players, voices, take, resume };
  live = here;
  let connected = false;
  const joinOf = (p: Participant, me: boolean, speaking: Set<string>): CallJoin => {
    const mic = p.getTrackPublication(Track.Source.Microphone);
    const whose = whoseJoin(p.identity, p.metadata);
    return {
      identity: p.identity,
      account: whose.id,
      agent: whose.agent,
      name: p.name || "",
      me,
      muted: !mic || mic.isMuted,
      paused: me ? !!state?.micPaused : paused.has(p.identity),
      speaking: speaking.has(p.identity),
    };
  };
  let agentsSeen: string | null = null;
  const people = () => {
    if (live?.room !== r) return;
    const speaking = new Set(r.activeSpeakers.map((p) => p.identity));
    const me = r.localParticipant;
    const remote = [...r.remoteParticipants.values()];
    const worker = remote.find((p) => whoseJoin(p.identity, p.metadata).transcriber);
    const transcriber = worker ? { identity: worker.identity, name: worker.name || "Transcript", pausedBy: pausedBy(worker.attributes) } : null;
    const agents = remote.filter((p) => whoseJoin(p.identity, p.metadata).agent).map((p) => p.identity).sort().join(" ");
    if (agents !== agentsSeen) {
      agentsSeen = agents;
      void loadCharacters(room);
    }
    set({
      people: peopleOf([joinOf(me, true, speaking), ...remote.filter((p) => p !== worker).map((p) => joinOf(p, false, speaking))]),
      muted: !me.isMicrophoneEnabled,
      transcriber,
      textOnly: textOnly(remote.filter((p) => whoseJoin(p.identity, p.metadata).agent)),
      reading: readingOf(remote.filter((p) => whoseJoin(p.identity, p.metadata).agent)),
      ...(transcriber ? { transcribed: !transcriber.pausedBy } : {}),
    });
  };
  // A line the transcriber heard: whose track it was says who said it.
  const said = (text: string, attributes: Record<string, string> | undefined, id: string, from?: string) => {
    if (live?.room !== r || !state || !text.trim()) return;
    const track = attributes?.["lk.transcribed_track_id"];
    const mine = [...r.localParticipant.trackPublications.values()].some((t) => t.trackSid === track);
    const speaker = mine ? r.localParticipant : [...r.remoteParticipants.values()].find((p) => [...p.trackPublications.values()].some((t) => t.trackSid === track));
    // A character's talker sends its own lines, from its own join.
    const sender = from ? r.remoteParticipants.get(from) : undefined;
    const by = speaker ?? (sender && whoseJoin(sender.identity, sender.metadata).agent ? sender : undefined);
    const line = { id: attributes?.["lk.segment_id"] || id, name: by?.name || "Someone", me: mine, text: text.trim() };
    set({ lines: withLine(state.lines, line) });
  };
  r.registerTextStreamHandler(LINES_TOPIC, (reader, from) => {
    void reader.readAll().then((text) => said(text, reader.info.attributes, `${from.identity}:${reader.info.id}`, from.identity));
  });
  // Every remote audio track plays, whoever published it and whenever
  // they joined; a character's only while voices are on.
  const play = (track: RemoteTrack, p: Participant) => {
    if (track.kind !== Track.Kind.Audio) return;
    const whose = whoseJoin(p.identity, p.metadata);
    if (whose.agent) voices.set(track, { identity: p.identity, id: whose.id });
    if (!whose.agent || state?.voices) attach(here, track, p.identity);
  };
  const stop = (track: RemoteTrack) => {
    voices.delete(track);
    detach(here, track);
  };
  r.on(RoomEvent.TrackSubscribed, (track, _pub, p) => (play(track, p), people()))
    .on(RoomEvent.TrackUnsubscribed, (track) => (stop(track), people()))
    .on(RoomEvent.ParticipantConnected, (p) => {
      // A newer join of yours speaks: this one goes quiet. One the server
      // says is older (seen again after a reconnect) doesn't.
      const older = p.joinedAt && r.localParticipant.joinedAt && p.joinedAt < r.localParticipant.joinedAt;
      if (connected && yours(p) && !older && !state?.elsewhere) void yieldMic();
      people();
    })
    .on(RoomEvent.DataReceived, (payload, p, _kind, topic) => {
      // Only a character's join (its token's signed metadata) ends it.
      if (topic === END_TOPIC && p && live?.room === r && whoseJoin(p.identity, p.metadata).agent) return void leaveCall();
      if (topic === PAUSED_TOPIC && p && live?.room === r) {
        const on = pausedOf(new TextDecoder().decode(payload));
        if (on === null) return;
        if (on) paused.add(p.identity);
        else paused.delete(p.identity);
        return people();
      }
      if (topic !== MIC_TOPIC || !p || live?.room !== r || !yours(p)) return;
      const claim = micClaim(new TextDecoder().decode(payload), p.identity);
      if (!claim || !outranks(claim, top)) return;
      top = claim;
      void yieldMic();
    })
    .on(RoomEvent.ParticipantDisconnected, (p) => (paused.delete(p.identity), people()))
    .on(RoomEvent.ParticipantNameChanged, people)
    .on(RoomEvent.ParticipantMetadataChanged, people)
    .on(RoomEvent.ParticipantAttributesChanged, people)
    .on(RoomEvent.TrackPublished, people)
    .on(RoomEvent.TrackUnpublished, people)
    .on(RoomEvent.TrackMuted, people)
    .on(RoomEvent.TrackUnmuted, people)
    .on(RoomEvent.LocalTrackPublished, (pub) => {
      // iOS mutes the track (LiveKit pauses it 5 s later) or ends it.
      if (pub.source === Track.Source.Microphone) pub.track?.on(TrackEvent.UpstreamPaused, check).on(TrackEvent.Ended, check);
      people();
    })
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
    for (const pub of p.trackPublications.values()) if (pub.track) play(pub.track as RemoteTrack, p);
  set({ phase: "on", blocked: !r.canPlaybackAudio });
  try {
    await openMic(r);
    // A newer join of yours came while it opened.
    if (state?.elsewhere) await micOff();
  } catch (e) {
    // No microphone, or not allowed: in the call, listening, and the bar
    // says why.
    const why = await micFailure(e as Error);
    if (live?.room === r) set(why);
  }
  people();
}

/** Leave the call (nothing if there's none). */
export async function leaveCall(): Promise<void> {
  attempts++;
  roomHeard?.();
  roomHeard = null;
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

/** Why the microphone didn't open, for the bar: a refusal in the desktop
 * app on macOS asks the app whether macOS is why (Arugula #2045). */
async function micFailure(e: Error): Promise<Pick<CallState, "noMic" | "micSettings">> {
  const mac = e.name === "NotAllowedError" ? macMicWords(await macMicAccess()) : null;
  return mac ? { noMic: mac.words, micSettings: mac.settings } : { noMic: micWords(e, window.isSecureContext), micSettings: false };
}

/** Open and publish your microphone, or unmute it. A page that may not
 * ask for one (not https or localhost) has no `mediaDevices`, and LiveKit
 * would only say so as a TypeError; a publish LiveKit gave up waiting on
 * resolves with the microphone still off. */
async function openMic(r: Room): Promise<void> {
  if (!navigator.mediaDevices?.getUserMedia) throw new Error("no mediaDevices");
  await r.localParticipant.setMicrophoneEnabled(true, MIC_CAPTURE);
  if (!r.localParticipant.isMicrophoneEnabled) throw new Error("it didn't start");
}

/** Mute or unmute; unmuting a join whose microphone another of yours has
 * takes it back ("Use this device", Arugula #2153). */
export async function setCallMuted(muted: boolean): Promise<void> {
  const on = live;
  const r = on?.room;
  if (!on || !r) return;
  try {
    if (muted) await r.localParticipant.setMicrophoneEnabled(false);
    else if (state?.elsewhere) await on.take();
    else if (state?.micPaused) await on.resume();
    else await openMic(r);
    if (live?.room === r) set({ muted: !r.localParticipant.isMicrophoneEnabled, noMic: null, micSettings: false });
  } catch (e) {
    const why = await micFailure(e as Error);
    if (live?.room === r) set({ muted: true, micPaused: null, ...why });
  }
}

/** From a click: play the call the browser blocked. */
export async function startCallAudio(): Promise<void> {
  const r = live?.room;
  if (!r) return;
  await r.startAudio();
  set({ blocked: !r.canPlaybackAudio });
}

/** `track` playing from an element of its own, out of sight. */
function attach(on: Live, track: RemoteTrack, identity: string) {
  if (on.players.has(track)) return;
  const el = track.attach();
  el.hidden = true;
  el.dataset.callAudio = identity;
  // LiveKit recycles a detached element for the next track: clear what
  // it said of the last.
  const voice = on.voices.get(track);
  if (voice) el.dataset.callVoice = voice.id;
  else delete el.dataset.callVoice;
  document.body.append(el);
  on.players.set(track, el);
}

function detach(on: Live, track: RemoteTrack) {
  for (const el of track.detach()) el.remove();
  on.players.get(track)?.remove();
  on.players.delete(track);
}

/** Characters' tracks playing, or not, as the state has them. */
function hearVoices() {
  if (!live) return;
  for (const [track, voice] of live.voices) {
    if (!state?.voices) detach(live, track);
    else attach(live, track, voice.identity);
  }
}

/** Turn characters' voices on or off for you (Arugula #2066), at once, on
 * this call and the next: this browser remembers it. */
export function setCallVoices(on: boolean): void {
  try {
    if (on) localStorage.removeItem(VOICES_KEY);
    else localStorage.setItem(VOICES_KEY, "off");
  } catch {
    // A private window: off for this page.
  }
  set({ voices: on });
  hearVoices();
}

export const seeCallBanner = () => set({ bannerSeen: true });

/** Pause the call's transcription for everyone, or resume it: a word to
 * its transcriber, which says so in its attributes, so every bar shows it. */
export async function setTranscriptPaused(pause: boolean): Promise<void> {
  const r = live?.room;
  const to = state?.transcriber?.identity;
  if (!r || !to) return;
  await r.localParticipant.publishData(new TextEncoder().encode(JSON.stringify({ pause })), {
    reliable: true,
    topic: CONTROL_TOPIC,
    destinationIdentities: [to],
  });
}

/** What control says of the characters for `room`'s call, into the bar. A
 * server without them, or a refusal, leaves the list empty. */
async function loadCharacters(room: string): Promise<void> {
  try {
    const v = await controlCall<CallCharacters>("GET", charactersPath(room));
    if (state?.room === room) set({ characters: v.characters });
  } catch {
    if (state?.room === room) set({ characters: [] });
  }
}

/** Add your character to the call (Arugula #2002): control moves the
 * call's worker to its machine. The bar says it's joining from now
 * (`adding`, Arugula #2285). Throws with control's reason. */
export async function addCallCharacter(key: string): Promise<void> {
  const room = state?.room;
  if (!room) return;
  set({ adding: key });
  try {
    await controlCall<CallCharacter>("POST", charactersPath(room), { character: key });
    await loadCharacters(room);
  } finally {
    if (state?.room === room && state.adding === key) set({ adding: null });
  }
}

/** Take a character off the call: anyone on it may. */
export async function removeCallCharacter(key: string): Promise<void> {
  const room = state?.room;
  if (!room) return;
  await controlCall<CallCharacter>("DELETE", `${charactersPath(room)}/${encodeURIComponent(key)}`);
  await loadCharacters(room);
}

/** Hold push-to-ask (`down`), or let go: what you say while holding is for
 * the character on the call. A word to the worker, which hears for it: to
 * each transcriber in the call, since while the call moves to the
 * character's machine the old one may not have left yet. */
export async function setAsking(down: boolean): Promise<void> {
  if (state?.asking !== down) await toWorker(PTT_TOPIC, down, () => set({ asking: down }));
}

/** Hold the note key (`down`), or let go (Arugula #2257): what you say
 * while holding is a note on the guided session's step, logged with
 * nothing said. To the worker, as push-to-ask is. */
export async function setNoting(down: boolean): Promise<void> {
  if (state?.noting !== down) await toWorker(NOTE_TOPIC, down, () => set({ noting: down }));
}

/** A held key's packet (`pttPacket`) on `topic`, to each transcriber in
 * the call, once `held` has shown it; nothing with none. */
async function toWorker(topic: string, down: boolean, held: () => void): Promise<void> {
  const r = live?.room;
  if (!r) return;
  const to = [...r.remoteParticipants.values()].filter((p) => whoseJoin(p.identity, p.metadata).transcriber).map((p) => p.identity);
  if (!to.length) return;
  held();
  await r.localParticipant.publishData(new TextEncoder().encode(pttPacket(down)), { reliable: true, topic, destinationIdentities: to });
}
