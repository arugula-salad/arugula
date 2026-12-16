// A stand-in for a machine's call transcriber (Arugula #1922), for
// chat-call.spec.ts: it joins a call as the Python worker does (a token of
// kind `transcriber`), takes a person's pause or resume on
// `transcript.control` into its attributes, and says lines on
// `lk.transcription` for a person's track. What it hears it doesn't
// transcribe: the spec tells it what to say.

import { Room, RoomEvent, Track, type RemoteParticipant } from "livekit-client";

const room = new Room();
let segment = 0;

const whose = (p: RemoteParticipant): { kind?: string; id?: string } => {
  try {
    return JSON.parse(p.metadata || "{}");
  } catch {
    return {};
  }
};

/** Push-to-ask packets heard (Arugula #2002), by whom. */
const asks: string[] = [];
/** The note key's packets heard (Arugula #2257), by whom. */
const notes: string[] = [];

room.on(RoomEvent.DataReceived, (data, from, _kind, topic) => {
  if ((topic === "ptt" || topic === "call.note") && from && whose(from).kind === "account") {
    (topic === "ptt" ? asks : notes).push(`${from.name}:${JSON.parse(new TextDecoder().decode(data)).state}`);
    return;
  }
  if (topic !== "transcript.control" || !from || whose(from).kind !== "account") return;
  const pause = !!JSON.parse(new TextDecoder().decode(data)).pause;
  void room.localParticipant.setAttributes({ paused: pause ? "1" : "", paused_by: pause ? from.name || "" : "" });
});

declare global {
  interface Window {
    __transcriber: {
      join(url: string, token: string): Promise<void>;
      say(account: string, text: string): Promise<void>;
      paused(): string;
      asks(): string[];
      notes(): string[];
      connect(url: string, token: string): Promise<void>;
      leave(): Promise<void>;
      speak(): Promise<void>;
      stage(stage: string): Promise<void>;
    };
  }
}

window.__transcriber = {
  async join(url, token) {
    await room.connect(url, token);
    await room.localParticipant.setAttributes({ paused: "", paused_by: "" });
  },
  /** A line from `account`'s microphone, as the worker sends one. */
  async say(account, text) {
    const p = [...room.remoteParticipants.values()].find((r) => whose(r).id === account);
    const track = p && [...p.trackPublications.values()].find((t) => t.kind === "audio")?.trackSid;
    if (!track) throw new Error(`no track of ${account}'s`);
    segment += 1;
    await room.localParticipant.sendText(text, {
      topic: "lk.transcription",
      attributes: { "lk.segment_id": `seg_${segment}`, "lk.transcribed_track_id": track, "lk.transcription_final": "true" },
    });
  },
  paused: () => room.localParticipant.attributes.paused_by ?? "",
  asks: () => [...asks],
  notes: () => [...notes],
  /** Join as something else, a character's talker: no attributes of its own. */
  connect: (url, token) => room.connect(url, token),
  leave: () => room.disconnect(),
  /** A talker's `stage` attribute (Arugula #2285): `reading` while it
   * reads its notes, empty once they're in. */
  stage: (stage) => room.localParticipant.setAttributes({ stage }),
  /** A voice on the call, as a talker's (Arugula #2066): a steady tone,
   * published as its microphone. */
  async speak() {
    const ctx = new AudioContext();
    const tone = ctx.createOscillator();
    const out = ctx.createMediaStreamDestination();
    tone.connect(out);
    tone.start();
    await room.localParticipant.publishTrack(out.stream.getAudioTracks()[0]!, { source: Track.Source.Microphone });
  },
};
document.body.dataset.ready = "1";
