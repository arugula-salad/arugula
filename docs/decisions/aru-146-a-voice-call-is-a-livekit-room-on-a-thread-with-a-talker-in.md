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
    how: "A call is a LiveKit room on a thread. A talker on a team machine speaks as the character: it transcribes each speaker (STT), answers through Claude Haiku and TTS only when the character is addressed, and hands actions to the character's Claude Code session with post_thread. No audio is recorded; the transcript lives in the thread."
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
  reason: "LiveKit is Apache 2.0 and self-hostable, has web, iOS and Android SDKs, a Claude plugin and turn detection, and lets an agent join as a participant; we have run its Cloud before. A cascade keeps the character Claude and gives a transcript by speaker for free. Spike #1900 passed every call-quality bar on LiveKit Cloud over home Wi-Fi (MOS about 4.4, 0% loss, RTT 18 to 28 ms), and the talker caught 30 of 30 addresses locally and 9 of 10 live. Research #2001 kept the cascade over speech-to-speech and made the talker speak as the character itself. Aaron chose one talker per call and the talker on team machines; Jake gave the history on 2026-12-04."
rejected:
  - option: "b"
    why: "A close second, but a closed SFU we can't self-host; Pipecat itself can still run on LiveKit if its pipeline suits us better."
  - option: "c"
    why: "Not Claude, not for groups, and the most costly to leave listening to a meeting. #2001 looked again and kept this: none of them speaks Claude's text as written, and they score near chance on multiparty turn-taking."
  - option: "d"
    why: "Huddles were removed for call quality on exactly this build."
supersedes: []
evidence:
  - title: "Doc: Voice calls with agents: research (with \"Spike results (part 2, live)\" and \"A character on the call\")"
    url: "https://app.arugula.io/p/prj_3e5d802cb4b08d43074df6c32f5344c1/docs/pdc_87eb8071160cd02cb149858e7a70d918"
  - title: "Arugula #1919"
    url: "https://app.arugula.io/issues/iss_9cc3769359e1637ce828ee2d533ae49d"
  - title: "Arugula #1900 (spike: addressing, latency and call quality)"
    url: "https://app.arugula.io/issues/iss_17be0d1d613ffb4c401e37eb187d3b6e"
  - title: "Arugula #2001 (research: a character on a call, and a natural voice)"
    url: "https://app.arugula.io/issues/iss_d6e9222f42acd74a62df8d183db21ae7"
  - title: "arugula-salad/cloud#521 (call tokens, Arugula #1920)"
    url: "https://github.com/arugula-salad/cloud/pull/521"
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
character (aru-145). This record sets the shape the build follows.

## Decided: option (a)

- **LiveKit carries the call.** LiveKit Cloud to start (free at our size
  on Build, $50 a month on Ship). The server is Apache 2.0, so moving to a
  self-hosted SFU later changes a URL and keys, not the design.
- **A call is a room on a thread.** It starts from a thread (a board's
  channel, an issue, a DM, staff), one LiveKit room per call. Who may join
  is who may read the thread. There is no separate calls place; what the
  call produces lands back in the thread.
- **Control mints the tokens, and only control holds the LiveKit secret**
  (#1920, cloud#521):
  - A token lasts 10 minutes, names one room and may publish the
    microphone only, with no admin, record or create grants.
  - People's tokens may publish data, for push-to-ask; characters' may not.
  - The identity is new on every join (`account:` or `character:`, then a
    random suffix), so a second device doesn't knock out the first.
  - A character gets its token only with its own credential and a grant
    to read that thread.
- **A talker in front of the character.** The character's Claude Code
  session is far too slow for live speech, so the call has two parts:
  - The **talker** speaks as the character: any character, not only the
    chief of staff, under its name and voice. The character's machine
    starts it; it joins as a plain participant with the character's
    token, never as a LiveKit Agents worker holding the secret. It
    transcribes each speaker separately (STT), decides whether it's
    addressed, and answers through **Claude Haiku**, spoken by TTS.
  - It **reads, never writes**, with a read-only credential of its own,
    per character, zone and session. At join it loads a cached context
    pack (persona, who's on the call, the character's notes, the zone's
    recent digest, the thread and its board or issue); past that it makes
    one read-only tool call at most before it speaks.
  - The **builder** is the character's own Claude Code session, unchanged.
    The talker hands it every action through `post_thread` in the call's
    thread (the request and the recent transcript, tagging the character),
    says at once that it's on it, and speaks the reply when it arrives.
    Permissions and approvals stay in one place: the session and its
    cards.
- **It speaks only when addressed.** A fuzzy gate on the character's name,
  or the same speaker carrying on within about 8 seconds of an answer,
  sends the turn to one streaming Haiku call that starts with `NO` and
  stops, or goes straight into the spoken reply. Push-to-ask always works
  too. The talker never speaks unprompted and stops when anyone talks over
  it. Speech is untrusted input: it never authorises an action by itself.
  Amended (Arugula #2331, 2026-12-16): it speaks unprompted for one thing,
  a card its character's session raised for someone on the call. It says
  the card at the next gap in the talk, once more after a quiet spell,
  and what started once it's answered. That came from Jake's call of Dec
  16, where Jake and the chief of staff each waited on the other.
- **One talker per call.** Several characters on one call, routed by name,
  come later.
- **The talker runs on team machines.** LiveKit Cloud's agent hosting is
  not used: LiveKit only relays the media. Corrected (Arugula #2346,
  2026-12-17): this record said that kept the decrypted audio on hardware
  the team runs, and it doesn't. Calls aren't encrypted end to end yet: no
  client (web, iOS, the workers) turns on LiveKit's end-to-end encryption,
  so LiveKit Cloud's servers carry the audio, and the live transcript
  lines sent as data, in a form they can read as it passes. Nothing
  records it (below). End-to-end encryption, with keys handed out with
  the call's token so LiveKit relays only ciphertext, is planned (Arugula
  #2360).
- **STT and the voice are local by default.** Whisper `small.en` on a Mac's
  GPU transcribes a turn in about 0.2–0.3 s; a machine without a GPU uses a
  cloud STT. The voice is **Kokoro-82M** (Apache 2.0) on the team machine,
  with first audio in 150–330 ms and dozens of voices to give each
  character its own. A hosted voice (Inworld through LiveKit Inference,
  which is sent text only, never audio) sits behind a team setting.
- **No audio recording.** Nothing stores the call's audio, and LiveKit's
  agent observability stays off. The transcript is the record. LiveKit
  Cloud keeps its own record of each call's connections (who joined, when,
  from roughly where, on what device), for 60 days; it's named where
  Arugula says who else sees your data (Arugula #2346).
- **Transcripts follow the thread's rules.** The transcript by speaker, and
  a summary at the end, are posts in the call's thread: who can read them,
  how they're deleted and how long they're kept are the thread's.
  Decisions heard on a call come back as proposals in the summary, never as
  writes on their own.

A cloud STT or TTS vendor, where one is used, hears or reads what it
processes; it's named where Arugula says who else sees your data, with
retention and training turned off.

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

## Settled by the live test: call quality on Wi-Fi

Call quality is what removed voice before, so it was this record's
go/no-go. Spike #1900's live session (2026-12-07, Aaron, Jake and the
talker on LiveKit Cloud, home Wi-Fi) passed every agreed bar in every
direction: MOS≈ about 4.4, packet loss 0% at p95, jitter ≤ 2 ms, RTT
18–28 ms, with no reconnects. The only bad audio was a room mic. Aaron and
Jake are happy with how it roughly works; their complaint was the voice
(Piper), which #2001 replaced with Kokoro. The talker caught 9 of 10
addresses (all 9 that were named, pushed or follow-ups), with 1 false wake
on "Chief of Staff" said in passing.

## Still open

- **End-to-end encryption** (Arugula #2360). Until it ships, LiveKit
  Cloud can reach a call's audio and live transcript lines as they pass.
- **Phone networks and echo on speakers** weren't tested. Phase 1's own QA
  checks them; if they fail, this record changes (a self-hosted LiveKit,
  or option (b)) before people rely on calls.
- **Latency.** End of speech to the talker's first audio was 3.3 s p50
  live, against a bar of 1.2 s; Haiku through Claude Code was 2.55 s of
  it. #2010 measures the direct API with prompt caching. This gates
  characters on calls, not people-only calls.
- **Aaron's product questions from #2001**, open until answered:
  - who may make a character act from a call (its owner only, any member,
    or the owner with push-to-ask);
  - the default voice engine (local Kokoro, or hosted);
  - a voice per character (a template default the owner can change, a
    fixed one, or custom voices);
  - whether a spoken "yes" can approve a card (recommended: no, cards
    only).

Where: control's call tokens are cloud#521 (#1920). The rest is ticketed,
not built: the call bar and transcript (#1921–#1924), and the character on
the call (#2002–#2010: joining, the read-only credential, the context pack,
reads on demand, the hand-off, the rolling transcript, a voice per
character, Kokoro, and the direct API).
From: Aaron's answers on the research Doc (one talker per call, the talker
on team machines), Jake's history of the two removals (2026-12-04), spike
#1900 (parts 1, 2 local and 2 live) and research #2001.
