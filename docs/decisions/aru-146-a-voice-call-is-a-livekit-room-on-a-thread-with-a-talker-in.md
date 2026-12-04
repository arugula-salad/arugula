---
schema: 1
id: "aru-146"
title: "A voice call is a LiveKit room on a thread, with a talker in front of the character"
state: "decided"
area: "Agents and blocks"
source:
  via: "cli"
  harness: "claude-code"
question: "Arugula brings voice calls back so people can talk with each other and with a character (the chief of staff first). What carries the call, how does a Claude Code character take part when its turns take seconds to minutes, and what does the call keep?"
options:
  - id: "a"
    label: "LiveKit (Cloud first, self-hostable) and its Agents framework, with a Haiku talker that hands actions to the character's session"
    how: "A call is a LiveKit room on a thread. A talker worker on a team machine transcribes each speaker (STT), answers through Claude Haiku and TTS only when the character is addressed, and hands actions to the character's Claude Code session with post_thread. No audio is recorded; the transcript lives in the thread."
    tradeoff: "A worker to run on team machines, STT and TTS vendors who hear what they process, and a vendor SFU between us and call quality until we self-host."
  - id: "b"
    label: "Daily and Pipecat"
    how: "Pipecat (BSD-2) runs the same cascaded pipeline as a bot in a Daily room."
    tradeoff: "Daily's SFU is closed and can't be self-hosted, and we have never run it."
  - id: "c"
    label: "A speech-to-speech model (OpenAI Realtime) as the agent"
    how: "The browser talks to the model over WebRTC; a group call puts an SFU or mixer in front of it."
    tradeoff: "It isn't Claude, so the character is a second brain reached only through tools; it hears one mixed stream with no speakers; and it bills every minute it listens."
  - id: "d"
    label: "Homebrew WebRTC over Cloudflare TURN again"
    how: "Peer-to-peer calls signalled through Arugula, as huddles were, with the agent as one more peer."
    tradeoff: "Call quality is what removed huddles, and an agent has to receive every stream, which a mesh doesn't fit."
choice:
  option: "a"
  reason: "LiveKit is Apache 2.0 and self-hostable, has web, iOS and Android SDKs, a Claude plugin and turn detection, and lets an agent join as a participant; we have run its Cloud before. A cascade keeps the character Claude and gives a transcript by speaker for free. Spike #1900 found the name gate plus Haiku caught 8 of 8 addresses on synthetic audio (part 1), then 30 of 30 with 1 false wake in 84 other turns with the agent live in a LiveKit room (part 2). Aaron chose one talker per call, the CoS only for now, and the talker on team machines; Jake gave the history on 2026-12-04."
rejected:
  - option: "b"
    why: "A close second, but a closed SFU we can't self-host; Pipecat itself can still run on LiveKit if its pipeline suits us better."
  - option: "c"
    why: "Not Claude, not for groups, and the most costly to leave listening to a meeting."
  - option: "d"
    why: "Huddles were removed for call quality on exactly this build."
supersedes: []
evidence:
  - title: "Doc: Voice calls with agents: research (with \"Why voice was removed before\" and \"Spike results (part 1)\")"
    url: "https://app.arugula.io/p/prj_3e5d802cb4b08d43074df6c32f5344c1/docs/pdc_87eb8071160cd02cb149858e7a70d918"
  - title: "Arugula #1919"
    url: "https://app.arugula.io/issues/iss_9cc3769359e1637ce828ee2d533ae49d"
  - title: "Arugula #1900 (spike: addressing, latency and call quality)"
    url: "https://app.arugula.io/issues/iss_17be0d1d613ffb4c401e37eb187d3b6e"
decided_by: "aaronbiller"
decided_on: "2026-12-04"
reviews: []
constrains:
  - "aru-067"
  - "aru-138"
  - "aru-145"
  - "aru-144"
---

# A voice call is a LiveKit room on a thread, with a talker in front of the character

Arugula brings voice calls back: people talk with each other, and with a
character (aru-145), the chief of staff first. Nothing is built yet; this
record sets the shape the build follows.

## Decided: option (a)

- **LiveKit carries the call.** LiveKit Cloud to start (free at our size
  on Build, $50 a month on Ship), with its open-source Agents framework.
  The server is Apache 2.0, so moving to a self-hosted SFU later changes a
  URL and keys, not the design.
- **A call is a room on a thread.** It starts from a thread (a board's
  channel, an issue, a DM, staff), one LiveKit room per call. Who may join
  is who may read the thread: control mints short-lived tokens scoped to
  that one room, for the project's members and the characters granted on
  it. There is no separate calls place; what the call produces lands back
  in the thread.
- **A talker in front of the character.** The character's Claude Code
  session is far too slow for live speech, so the call has two parts:
  - The **talker** is a LiveKit agent worker, one per room, joined by
    explicit dispatch under the character's name. It transcribes each
    speaker's track separately (STT), decides whether it's addressed, and
    answers through **Claude Haiku**, spoken by TTS in the character's
    name and voice. It reads the board and the thread with read-only tools
    and never writes. Each participant's audio goes through its own
    stream, VAD and STT; LiveKit's `AgentSession` links to one participant,
    so the talker doesn't use it for listening.
  - The **builder** is the character's own Claude Code session, unchanged.
    The talker hands it every action through `post_thread` in the call's
    thread (the request and the recent transcript, tagging the character),
    says at once that it's on it, and speaks the reply when it arrives.
    Permissions and approvals stay in one place: the session.
- **It speaks only when addressed.** A fuzzy gate on the character's name
  ("Chief", and what STT makes of it), or the same speaker carrying on
  within about 8 seconds of an answer, sends the turn to one streaming
  Haiku call, given the last two turns, that starts with `NO` and stops,
  or goes straight into the spoken reply. Push-to-ask always works too,
  as the fallback. The talker never speaks unprompted and stops when
  anyone talks over it. Speech is untrusted input: it never authorises an
  action by itself.
- **One talker per call, the CoS only for now.** Several characters on a
  call, routed by name, come later.
- **The talker runs on team machines**, like the CoS, so the decrypted
  audio stays on hardware the team runs. LiveKit Cloud's agent hosting is
  not used: LiveKit only relays the media.
- **STT and TTS can be local.** On a Mac, Whisper `small.en` on the GPU
  (mlx-whisper) transcribes a turn in about 0.2–0.3 s; on the CPU it costs
  about 1.2 s whatever the turn's length, which is too slow. A team
  machine without an Apple or other GPU uses a cloud STT instead. Piper
  speaks locally, with first audio in 55–370 ms; macOS `say` is too slow.
- **No audio recording.** Nothing stores the call's audio, and LiveKit's
  agent observability (stored audio and transcripts) stays off. The
  transcript is the record.
- **Transcripts follow the thread's rules.** The transcript by speaker,
  and a summary at the end, are posts in the call's thread: who can read
  them, how they're deleted and how long they're kept are the thread's.
  Decisions heard on a call come back as proposals in the summary, never
  as writes on their own.

A cloud STT or TTS vendor, where one is used, hears what it transcribes or speaks; it's named
where Arugula says who else sees your data, with retention and training
turned off.

## How this differs from huddles and People-block calls

Arugula has had voice twice, and both were removed. This is neither of
them come back.

- **Huddles (aru-067, removed 2026-10-18)** were peer-to-peer WebRTC on a
  session, signalled through the daemon, over Cloudflare TURN, for people
  only. Jake: they were removed "because we couldn't get call quality
  where we wanted it". This call goes through a managed SFU instead, and
  an agent can be in it: a mesh can't take a participant that has to
  receive every stream.
- **People-block calls (aru-138, removed 2026-11-09)** ran on LiveKit Cloud,
  but inside the People block, a room on the separate arugula.stream
  presence app with avatars and video. They were removed because they were
  tied into that app, which wasn't worth keeping. This call is audio only,
  part of a thread, and has no presence, avatars or video; arugula.stream
  plays no part.

Neither had an agent on the call, a transcript or a summary. The retired
`huddles` and `live-presence` flags stay retired: if this ships behind a
flag, it takes a new name.

## Not settled yet: call quality and latency

Call quality is what removed voice before, so it's a go/no-go for this
record, not a detail to tune later. Spike #1900 part 2 measures it on
LiveKit Cloud in a live session: Aaron and Jake on their real networks
(home Wi-Fi, phone), jitter, packet loss, round-trip time and concealed
audio from the call's stats, echo and clarity by ear. That session hasn't
run when this is written. No build starts until it sounds good; if it
doesn't, this record changes (a self-hosted LiveKit, or option (b)) before
anything is built on it.

Part 2's local run (a local LiveKit server on one Mac mini, synthetic
voices) settled the rest of the shape:
- **Addressing works:** 30 of 30 addressed turns caught over two runs, 1
  false wake in 84 other turns, with "talking about Chief" turns and
  remarks inside the follow-up window among them. Push-to-ask works.
- **Turn ends are preemptive:** STT and Haiku start after 250 ms of
  silence, and the talker speaks only if the silence lasts to 500 ms;
  otherwise the speculative turn is dropped and merged into the next.
- **Latency isn't there yet:** from the end of speech to the talker's
  first audio, p50 was 2.4 s against a bar of 1.2 s. Haiku's first token
  through Claude Code was about 1.1 s of that, and everything else adds up
  to about 1.0 s. Reaching 1.2 s needs the direct API with prompt caching
  (not measured yet), a semantic end of turn (LiveKit's turn detector) and
  streaming STT. The live session measures the direct API first.
- **The talker's machine needs headroom:** under heavy load, jobs reached
  the worker late.

Where: not built yet. The pieces it builds on are aru-145's characters,
aru-144's tags, and `post_thread` and `watch` for the bridge.
From: Aaron's answers on the research Doc (one talker per call, the CoS
only, the talker on team machines), Jake's history of the two removals
(2026-12-04), and spike #1900 part 1 and part 2's local run.
