# /// script
# requires-python = ">=3.11,<3.14"
# dependencies = [
#   "livekit==1.2.1",
#   "livekit-agents==1.9.1",
#   "livekit-plugins-silero==1.9.1",
#   "numpy>=2,<3",
#   "mlx-whisper==0.4.3; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "faster-whisper==1.2.1; sys_platform != 'darwin' or platform_machine != 'arm64'",
# ]
# ///
"""A voice call's transcriber (Arugula #1922, aru-146).

The daemon runs one per call with `uv run --script`, and talks to it in
JSON lines: it says `join` on stdin with the call's URL and a transcriber
token (never control's credential, nor LiveKit's secret), and reads what
happened on stdout. Logs go to stderr.

Each participant's track is heard on its own (one listener per track):
silero finds the turns, and Whisper `small.en` transcribes each, with the
call's names as a hint (mlx-whisper on an Apple GPU, faster-whisper on a
CPU elsewhere). Audio is kept in memory for one turn and never written.

In: `join` {url, token, hint, paused, stt}; `stop`.
Out: `joined`; `item` {item: a TranscriptItem}; `people` {people}; `leaving`
{why}; `error` {error}.

Anyone on the call (a person's join) may pause it with a data packet on
`transcript.control`, `{"pause": true}`, and resume it with `false`. While
paused nothing is heard: frames are dropped before the VAD. The pause is
in this participant's attributes (`paused`, `paused_by`) for every page.
Each line also goes to the call as a text stream on `lk.transcription`,
for the live panel.

A talker (#2002) will be a mode of this worker: one more consumer of each
turn, and a connection of its own to speak.
"""

import asyncio
import json
import os
import sys
import time

import numpy as np
from livekit import rtc
from livekit.agents import vad
from livekit.plugins import silero

SR = 16000
CONTROL_TOPIC = "transcript.control"
LINES_TOPIC = "lk.transcription"
# Leave once no person has been on the call this long (a reconnect's grace).
EMPTY_S = 30.0
# A turn this short is a cough or a click: Whisper makes words up for it.
MIN_TURN_S = 0.3
WHISPER = "small.en"


def log(*a):
    print("transcriber:", *a, file=sys.stderr, flush=True)


def say(msg):
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()


def now_ms():
    return int(time.time() * 1000)


def whose(p: rtc.Participant):
    """A join's kind and id, from its token's metadata, which LiveKit
    vouches for: `account`, `character` or `transcriber`."""
    try:
        m = json.loads(p.metadata or "{}")
    except ValueError:
        m = {}
    return {"kind": str(m.get("kind", "")), "id": str(m.get("id", ""))}


class Stt:
    """Whisper `small.en`, local; or `fake`, for tests, which says how long
    the turn was."""

    def __init__(self, kind):
        self.kind = kind
        self.model = None
        if kind == "auto" and not (sys.platform == "darwin" and os.uname().machine == "arm64"):
            from faster_whisper import WhisperModel

            self.model = WhisperModel(WHISPER, device="cpu", compute_type="int8", cpu_threads=4)

    def warm(self):
        if self.kind != "fake":
            self.text(np.zeros(SR, dtype=np.float32), "")

    def text(self, pcm, hint):
        if self.kind == "fake":
            return f"({len(pcm) / SR:.1f} seconds of speech)"
        if self.model is None:
            import mlx_whisper

            out = mlx_whisper.transcribe(
                pcm,
                path_or_hf_repo=f"mlx-community/whisper-{WHISPER}-mlx",
                language="en",
                initial_prompt=hint or None,
                condition_on_previous_text=False,
                without_timestamps=True,
            )
            return out["text"].strip()
        segs, _ = self.model.transcribe(
            pcm,
            language="en",
            initial_prompt=hint or None,
            condition_on_previous_text=False,
            without_timestamps=True,
        )
        return " ".join(s.text.strip() for s in segs).strip()


class Transcriber:
    def __init__(self, room: rtc.Room, stt: Stt, vad_model, hint, paused):
        self.room, self.stt, self.vad = room, stt, vad_model
        self.hint = list(hint)
        self.paused = paused
        self.listening = set()  # track sids: one listener each
        self.turns = asyncio.Queue()  # (who, name, pcm, at, end, track sid), in the order they ended
        self.segment = 0
        self.busy = False  # a turn is being transcribed

    def names(self):
        names = list(self.hint)
        for p in self.room.remote_participants.values():
            if p.name and whose(p)["kind"] != "transcriber" and p.name not in names:
                names.append(p.name)
        return ", ".join(names) + "." if names else ""

    def people(self):
        say(
            {
                "type": "people",
                "people": [
                    {**whose(p), "name": p.name, "identity": p.identity}
                    for p in self.room.remote_participants.values()
                ],
            }
        )

    def anyone(self):
        return any(whose(p)["kind"] == "account" for p in self.room.remote_participants.values())

    async def start(self):
        self.room.on("track_subscribed", self.on_track)
        self.room.on("data_received", self.on_data)
        for ev in ("participant_connected", "participant_disconnected", "participant_metadata_changed"):
            self.room.on(ev, lambda *_: self.people())
        for p in self.room.remote_participants.values():
            for pub in p.track_publications.values():
                if pub.track and pub.kind == rtc.TrackKind.KIND_AUDIO:
                    self.on_track(pub.track, pub, p)
        await self.show_pause()
        self.people()
        asyncio.ensure_future(self.transcribe())

    async def show_pause(self):
        p = self.paused
        await self.room.local_participant.set_attributes(
            {"paused": "1" if p else "", "paused_by": p["name"] if p else ""}
        )

    def on_data(self, pkt: rtc.DataPacket):
        if pkt.topic != CONTROL_TOPIC or not pkt.participant:
            return
        by = whose(pkt.participant)
        if by["kind"] != "account":  # only a person pauses
            return
        try:
            pause = bool(json.loads(pkt.data)["pause"])
        except (ValueError, KeyError, TypeError):
            return
        if pause == bool(self.paused):
            return
        mark = {"by": by, "name": pkt.participant.name, "at": now_ms()}
        self.paused = mark if pause else None
        if pause:  # what was waiting to be heard isn't
            while not self.turns.empty():
                self.turns.get_nowait()
        say({"type": "item", "item": {"kind": "paused" if pause else "resumed", **mark}})
        asyncio.ensure_future(self.show_pause())

    def on_track(self, track, pub, participant):
        if (
            track.kind == rtc.TrackKind.KIND_AUDIO
            and whose(participant)["kind"] != "transcriber"
            and track.sid not in self.listening
        ):
            self.listening.add(track.sid)
            asyncio.ensure_future(self.listen(track, participant))

    async def listen(self, track, participant):
        stream = rtc.AudioStream(track, sample_rate=SR, num_channels=1)
        vs = self.vad.stream()

        async def pump():
            try:
                async for ev in stream:
                    if not self.paused:
                        vs.push_frame(ev.frame)
            finally:
                vs.end_input()
                self.listening.discard(track.sid)

        asyncio.ensure_future(pump())
        async for ev in vs:
            if ev.type != vad.VADEventType.END_OF_SPEECH or self.paused:
                continue
            pcm = np.concatenate([np.frombuffer(f.data, dtype=np.int16) for f in ev.frames])
            pcm = pcm.astype(np.float32) / 32768
            if len(pcm) < MIN_TURN_S * SR:
                continue
            end = now_ms() - int(ev.silence_duration * 1000)
            at = end - int(len(pcm) * 1000 / SR)
            self.turns.put_nowait((whose(participant), participant.name, pcm, at, end, track.sid))

    async def transcribe(self):
        # One at a time, in the order the turns ended.
        while True:
            who, name, pcm, at, end, sid = await self.turns.get()
            self.busy = True
            try:
                text = await asyncio.to_thread(self.stt.text, pcm, self.names())
            except Exception as e:  # one bad turn mustn't end the call's transcript
                log(f"a turn failed: {e!r}")
                continue
            finally:
                self.busy = False
            if not text or self.paused:
                continue
            line = {"kind": "line", "speaker": who, "name": name, "text": text, "at": at, "end": end}
            say({"type": "item", "item": line})
            self.segment += 1
            try:
                await self.room.local_participant.send_text(
                    text,
                    topic=LINES_TOPIC,
                    attributes={
                        "lk.segment_id": f"seg_{self.segment}",
                        "lk.transcribed_track_id": sid,
                        "lk.transcription_final": "true",
                    },
                )
            except Exception as e:
                log(f"the live line didn't go: {e!r}")


async def main():
    first = sys.stdin.readline()
    if not first:
        return
    join = json.loads(first)
    if join.get("type") != "join":
        say({"type": "error", "error": "the first message is join"})
        return
    stt = Stt(join.get("stt") or "auto")
    vad_model = silero.VAD.load(min_silence_duration=0.5)
    await asyncio.to_thread(stt.warm)
    room = rtc.Room()
    await room.connect(join["url"], join["token"], rtc.RoomOptions(auto_subscribe=True))
    t = Transcriber(room, stt, vad_model, join.get("hint") or [], join.get("paused"))
    await t.start()
    say({"type": "joined"})
    log(f"joined, stt={stt.kind}")

    stop = asyncio.Event()
    why = "stopped"

    async def read():
        loop = asyncio.get_running_loop()
        while True:
            line = await loop.run_in_executor(None, sys.stdin.readline)
            if not line:  # the daemon went: leave
                break
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if msg.get("type") == "stop":
                break
        stop.set()

    asyncio.ensure_future(read())
    room.on("disconnected", lambda *_: stop.set())
    empty_since = None
    while not stop.is_set():
        try:
            await asyncio.wait_for(stop.wait(), timeout=5)
        except asyncio.TimeoutError:
            pass
        if t.anyone():
            empty_since = None
        elif empty_since is None:
            empty_since = time.monotonic()
        elif time.monotonic() - empty_since > EMPTY_S:
            why = "empty"
            break
    if room.connection_state != rtc.ConnectionState.CONN_CONNECTED and why == "stopped" and stop.is_set():
        why = "disconnected"
    # The turns already heard are said before leaving.
    deadline = time.monotonic() + 10
    while (t.busy or not t.turns.empty()) and time.monotonic() < deadline:
        await asyncio.sleep(0.2)
    say({"type": "leaving", "why": why})
    await room.disconnect()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except Exception as e:
        say({"type": "error", "error": repr(e)})
        raise
