"""A character's talker on a call (Arugula #2002, aru-146): a mode of the
call's transcriber (`transcriber.py`), never a second pass over the audio.

The transcriber hears each person's turns and transcribes them once; with a
talker on, each finished line also goes to `Talker.heard`. The talker joins
the call a second time, with the character's own token, only to speak (and
to be seen by its name), and:

- **speaks only when addressed** (#1900's approach (d)): its spoken name,
  fuzzily (`Gate`); the same speaker again within `FOLLOWUP_S` of its
  answer; or a turn said while that person holds push-to-ask (a data packet
  on `ptt`, `{"state": "down" | "up"}`);
- **answers with one streaming LLM call** whose reply starts `NO` (it wasn't
  for it: stop) or goes straight into what it says (`decide`), with the
  daemon's pack as the cached system prompt;
- **speaks a sentence at a time**, starting at the first clause, making
  the next while one plays, and stops when anyone talks over it.

Its own lines go into the transcript as the character's. It reads nothing
itself: a read on demand (#2005) goes up the pipe as `talker.read` and comes
back as `talker.read.done`, made by the daemon with the call's read-only
credential. It writes nothing: acting goes to the character's session
(#2006). Both hook in through `Talker.on_tool`.

The LLM and the speaker are each one of several (`llm_of`, `speaker_of`),
with fakes for tests. The character's voice (#2008) is `<engine>:<id>`;
the speaker for `kokoro` is Kokoro-82M (#2009), made here on an Apple GPU
with mlx-audio. A hosted engine is one more speaker, chosen by its engine
word. The LLM's key, when there is one, is
`ANTHROPIC_API_KEY` in the worker's environment, and is never logged.

`python3 talker.py test` runs its own tests, with no packages.
"""

import asyncio
import importlib.util
import json
import math
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import wave
from concurrent.futures import ThreadPoolExecutor

# The same speaker within this long after the talker answered them needn't
# say its name again.
FOLLOWUP_S = 8.0
# A turn that ends this soon after push-to-ask is let go still counts.
PTT_GRACE_S = 1.5
# The turns before the current one the LLM sees (the pack has the rest).
HISTORY = 6
MAX_TOKENS = 200
MODEL = os.environ.get("ARUGULA_TALKER_MODEL", "claude-haiku-4-5")
LINES_TOPIC = "lk.transcription"
PTT_TOPIC = "ptt"
# What the talker says when it's asked for more than it can do on a call.
LATER = "I'll put that in the thread."
# The first clause of a reply is spoken on its own once it has this many
# words, so the voice starts sooner.
CLAUSE_WORDS = 4
# Kokoro-82M, as mlx-audio loads it, and the voice when none is given.
KOKORO_REPO = "prince-canuma/Kokoro-82M"
KOKORO_VOICE = "af_heart"

# One thread for the Apple GPU: Whisper and Kokoro (both MLX) take turns
# on it, never at once.
GPU = ThreadPoolExecutor(1, thread_name_prefix="gpu")

# What Whisper makes of some names (from #1900's runs), and short forms.
SOUNDS_LIKE = {
    "chief": ["chiefs", "chief's", "cheap", "cheat", "chef"],
    "chief of staff": ["cos"],
}


def log(*a):
    print("talker:", *a, file=sys.stderr, flush=True)


def now_ms():
    return int(time.time() * 1000)


def words(text):
    """Lower-case words, with dots dropped so "C.O.S." is "cos"."""
    return re.findall(r"[a-z0-9']+", text.lower().replace(".", ""))


def near(a, b):
    """Within one edit, for words of four letters or more."""
    if a == b:
        return True
    if min(len(a), len(b)) < 4 or abs(len(a) - len(b)) > 1:
        return False
    if len(a) == len(b):
        return sum(x != y for x, y in zip(a, b)) == 1
    short, long_ = sorted((a, b), key=len)
    return any(long_[:i] + long_[i + 1 :] == short for i in range(len(long_)))


class Gate:
    """Whether a turn is for the talker: its name, a follow-up, or
    push-to-ask."""

    def __init__(self, names, now=time.monotonic):
        self.now = now
        self.phrases = []
        for n in names:
            w = words(n or "")
            if w and w not in self.phrases:
                self.phrases.append(w)
            for alt in SOUNDS_LIKE.get(" ".join(w), []):
                if words(alt) not in self.phrases:
                    self.phrases.append(words(alt))
        self.until = {}  # speaker id -> follow-up window's end
        self.held = {}  # speaker id -> [down, up]

    def named(self, text):
        said = words(text)
        for p in self.phrases:
            n = len(p)
            for i in range(len(said) - n + 1):
                if all(near(a, b) for a, b in zip(said[i : i + n], p)):
                    return True
        return False

    def ptt(self, who, state):
        if state == "down":
            self.held[who] = [self.now(), None]
        elif state == "up" and who in self.held:
            self.held[who][1] = self.now()

    def pushed(self, who):
        down, up = self.held.get(who, (None, None))
        if down is None:
            return False
        if up is None:
            return True
        if self.now() - up <= PTT_GRACE_S:
            return True
        self.held.pop(who, None)
        return False

    def answered(self, who):
        self.until[who] = self.now() + FOLLOWUP_S

    def check(self, who, text):
        """Why the turn is for the talker (`push`, `name`, `follow`), or
        None."""
        if self.pushed(who):
            return "push"
        if self.named(text):
            return "name"
        if self.now() <= self.until.get(who, 0):
            return "follow"
        return None


def decide(reply):
    """Whether a reply so far is a NO (False), something to say (True), or
    too short to tell (None)."""
    s = reply.lstrip()
    if not s:
        return None
    up = s.upper()
    if len(s) < 3 and "NO".startswith(up[:2].rstrip(".")):
        return None
    if up.startswith("NO") and not s[2:3].isalpha():
        return False
    return True


SENTENCE_END = re.compile(r"(?<=[.!?])\s+")


def sentences(buf):
    """Whole sentences in `buf`, and what's left after them."""
    parts = SENTENCE_END.split(buf)
    return [p.strip() for p in parts[:-1] if p.strip()], parts[-1]


CLAUSE_END = re.compile(r"(?<=[,;:\u2014])\s+")


def first_clause(buf):
    """The first clause of `buf`, once it has `CLAUSE_WORDS` words, and
    what's left after it; or None and `buf`."""
    m = CLAUSE_END.search(buf)
    if m and len(buf[: m.start()].split()) >= CLAUSE_WORDS:
        return buf[: m.start()].strip(), buf[m.end() :]
    return None, buf


# ---- the LLM: one streaming call, either NO or the reply ----


class ApiLlm:
    """Anthropic's API, with the pack as a cached system prompt."""

    name = "api"

    def __init__(self, prefix, model=MODEL):
        import anthropic

        self.client = anthropic.AsyncAnthropic()
        self.system = [{"type": "text", "text": prefix, "cache_control": {"type": "ephemeral"}}]
        self.model = model

    async def stream(self, prompt, tools=None):
        kw = {"tools": tools} if tools else {}
        async with self.client.messages.stream(
            model=self.model,
            max_tokens=MAX_TOKENS,
            system=self.system,
            messages=[{"role": "user", "content": prompt}],
            **kw,
        ) as s:
            async for text in s.text_stream:
                yield text
            final = await s.get_final_message()
        for block in final.content:
            if block.type == "tool_use":
                yield {"tool": block.name, "args": block.input, "id": block.id}


class CliLlm:
    """Claude Code's `claude -p`, streaming, with no tools: one fresh
    process per turn, started ahead so the next is warm."""

    name = "cli"

    def __init__(self, prefix):
        self.cmd = [
            shutil.which("claude") or "claude",
            "-p",
            "--model",
            "haiku",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--no-session-persistence",
            "--system-prompt",
            prefix,
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--verbose",
        ]
        self.next = None

    def warm(self):
        self.next = asyncio.ensure_future(
            asyncio.create_subprocess_exec(
                *self.cmd,
                stdin=asyncio.subprocess.PIPE,
                stdout=asyncio.subprocess.PIPE,
                stderr=asyncio.subprocess.DEVNULL,
            )
        )

    async def stream(self, prompt, tools=None):
        if self.next is None:
            self.warm()
        p = await self.next
        self.warm()
        msg = {"type": "user", "message": {"role": "user", "content": prompt}}
        p.stdin.write((json.dumps(msg) + "\n").encode())
        await p.stdin.drain()
        try:
            while line := await p.stdout.readline():
                try:
                    e = json.loads(line)
                except ValueError:
                    continue
                if e.get("type") == "stream_event":
                    ev = e["event"]
                    if ev.get("type") == "content_block_delta" and ev["delta"].get("type") == "text_delta":
                        yield ev["delta"]["text"]
                elif e.get("type") == "result":
                    return
        finally:
            if p.returncode is None:
                p.kill()

    def close(self):
        if self.next is not None and self.next.done() and not self.next.exception():
            p = self.next.result()
            if p.returncode is None:
                p.kill()


class FakeLlm:
    """For tests: `NO` unless the turn names `ARUGULA_TALKER_FAKE_WORD`
    (default: any gated turn), then `ARUGULA_TALKER_FAKE_REPLY`."""

    name = "fake"

    def __init__(self, prefix=""):
        self.prefix = prefix
        self.prompts = []
        self.reply = os.environ.get("ARUGULA_TALKER_FAKE_REPLY", "I'm here. What do you need?")
        self.word = os.environ.get("ARUGULA_TALKER_FAKE_WORD", "")

    async def stream(self, prompt, tools=None):
        self.prompts.append(prompt)
        current = prompt.rsplit("CURRENT turn", 1)[-1]
        out = self.reply if self.word.lower() in current.lower() else "NO"
        for i in range(0, len(out), 7):
            await asyncio.sleep(0)
            yield out[i : i + 7]


def llm_of(kind, prefix):
    """`api` with a key in the environment, else Claude Code's CLI, unless
    `kind` says which."""
    if kind == "auto":
        kind = "api" if os.environ.get("ANTHROPIC_API_KEY") else "cli"
    if kind == "api":
        return ApiLlm(prefix)
    if kind == "fake":
        return FakeLlm(prefix)
    return CliLlm(prefix)


# ---- the speaker: text to 16-bit mono PCM ----


class FakeSpeaker:
    """For tests: a short tone per sentence."""

    name = "fake"
    rate = 24000

    def __init__(self):
        self.said = []

    async def pcm(self, text):
        self.said.append(text)
        n = self.rate // 10
        return b"".join(struct.pack("<h", int(3000 * math.sin(2 * math.pi * 440 * i / self.rate))) for i in range(n))


class SaySpeaker:
    """macOS `say`, to try a talker by hand (`ARUGULA_TALKER_SPEAKER=say`):
    never the default."""

    name = "say"
    rate = 24000

    def __init__(self, voice=None):
        self.voice = os.environ.get("ARUGULA_TALKER_SAY_VOICE")

    def _pcm(self, text):
        with tempfile.NamedTemporaryFile(suffix=".wav") as f:
            cmd = ["say", "--file-format=WAVE", f"--data-format=LEI16@{self.rate}", "-o", f.name]
            if self.voice:
                cmd += ["-v", self.voice]
            subprocess.run(cmd + ["--", text], check=True, capture_output=True)
            with wave.open(f.name) as w:
                return w.readframes(w.getnframes())

    async def pcm(self, text):
        return await asyncio.to_thread(self._pcm, text)


def voice_of(voice):
    """A voice id (`kokoro:af_heart`, a blend `kokoro:af_heart,bf_emma`) as
    its engine and its presets. None is Kokoro's default."""
    engine, _, rest = (voice or f"kokoro:{KOKORO_VOICE}").partition(":")
    return engine, [v for v in rest.split(",") if v]


def to_pcm(audio):
    """Float samples in -1..1 as 16-bit PCM."""
    import numpy as np

    a = np.clip(np.asarray(audio, dtype=np.float32).reshape(-1), -1.0, 1.0)
    return (a * 32767).astype("<i2").tobytes()


class KokoroSpeaker:
    """Kokoro-82M (Apache 2.0) on the Apple GPU through mlx-audio: one
    sentence or clause at a time, in the character's voice or blend of
    voices. Its model and voices come from Hugging Face the first time
    (like Whisper's) and load while the talker joins; until then, or if
    they can't, its lines are only written."""

    name = "kokoro"
    rate = 24000
    model = None  # one per worker, kept across talkers: a future
    langs = set()  # the accents warmed: each has its own pipeline

    def __init__(self, voices):
        self.voice = ",".join(voices)
        self.lang = voices[0][0]  # `a` American, `b` British English
        self.failed = False

    def warm(self):
        """Start loading (once per worker), and say a word to warm this
        accent, so the first line isn't slow."""
        if KokoroSpeaker.model is None:
            KokoroSpeaker.model = asyncio.get_running_loop().run_in_executor(GPU, self._load)
        if self.lang not in KokoroSpeaker.langs:
            KokoroSpeaker.langs.add(self.lang)
            asyncio.ensure_future(self.pcm("Ready."))

    @staticmethod
    def _load():
        from mlx_audio.tts.utils import load_model

        t0 = time.monotonic()
        model = load_model(KOKORO_REPO)
        log(f"kokoro loaded in {time.monotonic() - t0:.1f} s")
        return model

    def _pcm(self, model, text):
        return b"".join(to_pcm(r.audio) for r in model.generate(text=text, voice=self.voice, lang_code=self.lang))

    async def pcm(self, text):
        """`text` said, or nothing when Kokoro can't: never the call's end."""
        if self.failed:
            return b""
        self.warm()
        try:
            model = await asyncio.shield(KokoroSpeaker.model)
        except asyncio.CancelledError:
            raise
        except Exception as e:
            self.failed = True
            log(f"kokoro didn't load, so lines are only written: {e!r}")
            return b""
        try:
            return await asyncio.get_running_loop().run_in_executor(GPU, self._pcm, model, text)
        except asyncio.CancelledError:
            raise
        except Exception as e:
            log(f"kokoro couldn't say a line: {e!r}")
            return b""


def kokoro_here():
    """Whether Kokoro can run here: on an Apple GPU, with mlx-audio (the
    worker's packages have it there). A CPU Kokoro elsewhere would need
    PyTorch or another model: not yet."""
    return (
        sys.platform == "darwin"
        and os.uname().machine == "arm64"
        and importlib.util.find_spec("mlx_audio") is not None
    )


def speaker_of(kind, voice):
    """A speaker for the character's `voice`. `auto` is its engine's:
    Kokoro where it can run, else none, and its lines are only written
    (into the transcript and the live panel), never a failure. `say`
    (macOS's, for trying it by hand) only where there is one. `fake` is
    for tests."""
    if kind == "fake":
        return FakeSpeaker()
    if kind == "say":
        if sys.platform == "darwin" and shutil.which("say"):
            return SaySpeaker(voice)
        log("no `say` here: the talker's lines are only written")
        return None
    engine, voices = voice_of(voice)
    if kind not in ("auto", engine):
        log(f"no {kind} speaker: the talker's lines are only written")
        return None
    if engine != "kokoro":
        log(f"no {engine} voice yet: the talker's lines are only written")
        return None
    if not voices or any(v[:1] not in "ab" for v in voices):
        log(f"{voice} isn't an English Kokoro voice: the talker's lines are only written")
        return None
    if not kokoro_here():
        log("Kokoro needs an Apple GPU for now: the talker's lines are only written")
        return None
    return KokoroSpeaker(voices)


# ---- the talker ----


class Talker:
    """One character on one call. `out` says a message up the pipe."""

    def __init__(self, start, llm, speaker, out, now=time.monotonic):
        self.name = start.get("name") or "the character"
        self.character = start.get("character", "")
        self.owner = start.get("owner", "")
        self.tools = start.get("tools") or None
        self.llm, self.speaker, self.out = llm, speaker, out
        self.gate = Gate([self.name, *start.get("names", [])], now=now)
        self.history = []  # (who, text)
        self.speaking = None  # the reply being said
        self.turn_at = 0.0  # when the line it's answering came in
        self.replying = asyncio.Lock()
        self.room = None
        self.source = None
        self.track_sid = ""
        self.segment = 0
        self.reads = {}  # id -> future, for talker.read
        self.n_reads = 0
        # A tool call in the reply (#2005's reads, #2006's hand-off): an
        # async function of (talker, call) answering what to say, or None.
        # Without it the talker offers no tools.
        self.on_tool = None

    # -- its own connection, to speak --

    async def join(self, url, token):
        from livekit import rtc

        self.room = rtc.Room()
        await self.room.connect(url, token, rtc.RoomOptions(auto_subscribe=False))
        if self.speaker:
            self.source = rtc.AudioSource(self.speaker.rate, 1, queue_size_ms=60)
            track = rtc.LocalAudioTrack.create_audio_track("voice", self.source)
            pub = await self.room.local_participant.publish_track(
                track, rtc.TrackPublishOptions(source=rtc.TrackSource.SOURCE_MICROPHONE)
            )
            self.track_sid = pub.sid
        for part in (self.speaker, self.llm):
            warm = getattr(part, "warm", None)
            if warm:
                warm()

    async def leave(self):
        self.barge()
        close = getattr(self.llm, "close", None)
        if close:
            close()
        if self.room is not None:
            await self.room.disconnect()
            self.room = None

    # -- what the transcriber tells it --

    def barge(self, who=None):
        """Someone started talking: stop."""
        if self.speaking and not self.speaking.done():
            self.speaking.cancel()
            if self.source is not None:
                self.source.clear_queue()

    def ptt(self, who, state):
        self.gate.ptt(who, state)

    def label(self, who, name):
        mine = who.get("kind") == "account" and who.get("id") == self.owner
        return f"{name} (your owner)" if mine else name

    def prompt(self, who, name, text, why):
        before = "\n".join(f'{n}: "{t}"' for n, t in self.history[-HISTORY:]) or "(nothing yet)"
        push = " [push-to-ask]" if why == "push" else ""
        return f'Recent turns:\n{before}\n\nCURRENT turn, from {self.label(who, name)}:\n"{text}"{push}'

    async def heard(self, who, name, text):
        """A person's line, as the transcriber wrote it."""
        why = self.gate.check(who.get("id", ""), text)
        if not why:
            self.history.append((self.label(who, name), text))
            return
        async with self.replying:
            await self.reply(who, name, text, why)

    async def reply(self, who, name, text, why):
        t0 = self.turn_at = time.monotonic()
        prompt = self.prompt(who, name, text, why)
        self.history.append((self.label(who, name), text))
        tools = self.tools if self.on_tool else None
        said, buf, decided, tool, queued = "", "", None, None, 0
        queue = asyncio.Queue()
        speak = None
        try:
            async for chunk in self.llm.stream(prompt, tools):
                if isinstance(chunk, dict):
                    tool = chunk
                    break
                said += chunk
                if decided is None:
                    decided = decide(said)
                    if decided is False:
                        break
                    if decided:
                        log(f"addressed ({why}), first words in {time.monotonic() - t0:.2f} s")
                        speak = self.speaking = asyncio.ensure_future(self.say(queue))
                        buf = said
                        continue
                if decided:
                    buf += chunk
                    done, buf = sentences(buf)
                    if not done and not queued:
                        clause, buf = first_clause(buf)
                        done = [clause] if clause else []
                    for s in done:
                        queue.put_nowait(s)
                        queued += 1
            if tool is not None:
                extra = await self.on_tool(self, tool) if self.on_tool else LATER
                buf += (" " if buf else "") + (extra or LATER)
                said += (" " if said else "") + (extra or LATER)
                decided = True
            if decided is None:
                decided = decide(said + "   ") is True
            if not decided:
                return
            if speak is None:
                speak = self.speaking = asyncio.ensure_future(self.say(queue))
            if buf.strip():
                queue.put_nowait(buf.strip())
            queue.put_nowait(None)
            start = now_ms()
            try:
                await speak
            except asyncio.CancelledError:
                log("talked over: stopped")
            reply = said.strip()
            self.history.append((f"{self.name} (you)", reply))
            self.gate.answered(who.get("id", ""))
            await self.written(reply, start)
        except Exception as e:  # one bad turn mustn't end the call
            log(f"a reply failed: {e!r}")
            if speak is not None:
                speak.cancel()

    async def say(self, queue):
        """Speak each piece as it comes, making the next while one plays."""
        if self.speaker is None or self.source is None:
            while await queue.get() is not None:
                pass
            return
        from livekit import rtc

        rate = self.speaker.rate
        frame = rate // 50 * 2  # 20 ms, in bytes
        made = asyncio.Queue(maxsize=2)

        async def make():
            while (s := await queue.get()) is not None:
                await made.put(await self.speaker.pcm(s))
            await made.put(None)

        maker = asyncio.ensure_future(make())
        first = True
        try:
            while (pcm := await made.get()) is not None:
                if pcm and first:
                    first = False
                    log(f"first audio {(time.monotonic() - self.turn_at) * 1000:.0f} ms after the line came in")
                for i in range(0, len(pcm), frame):
                    chunk = pcm[i : i + frame].ljust(frame, b"\0")
                    await self.source.capture_frame(rtc.AudioFrame(chunk, rate, 1, frame // 2))
            await self.source.wait_for_playout()
        finally:
            maker.cancel()

    async def written(self, text, at):
        """Its line in the transcript, as the character's, and on the
        call's live panel."""
        speaker = {"kind": "character", "id": self.character}
        line = {"kind": "line", "speaker": speaker, "name": self.name, "text": text, "at": at, "end": now_ms()}
        self.out({"type": "item", "item": line})
        if self.room is None:
            return
        self.segment += 1
        try:
            await self.room.local_participant.send_text(
                text,
                topic=LINES_TOPIC,
                attributes={
                    "lk.segment_id": f"talk_{self.segment}",
                    "lk.transcribed_track_id": self.track_sid,
                    "lk.transcription_final": "true",
                },
            )
        except Exception as e:
            log(f"the live line didn't go: {e!r}")

    # -- reads, through the daemon (#2005) --

    async def read(self, tool, args, timeout=4.0):
        """One read, made by the daemon as the talker: its answer
        (`talker.read.done`)."""
        self.n_reads += 1
        rid = f"r{self.n_reads}"
        fut = asyncio.get_running_loop().create_future()
        self.reads[rid] = fut
        self.out({"type": "talker.read", "id": rid, "tool": tool, "args": args or {}})
        try:
            return await asyncio.wait_for(fut, timeout)
        except asyncio.TimeoutError:
            return {"ok": False, "error": "it took too long"}
        finally:
            self.reads.pop(rid, None)

    def read_done(self, msg):
        fut = self.reads.get(msg.get("id"))
        if fut is not None and not fut.done():
            fut.set_result(msg)


# ---- its own tests: `python3 talker.py test` ----


def _tests():
    clock = [100.0]
    g = Gate(["Chief", "Chief of staff"], now=lambda: clock[0])
    assert g.check("a", "Chief, what's left on the board?") == "name"
    assert g.check("a", "Cheap, can you hear me?") == "name", "what Whisper makes of it"
    assert g.check("a", "The C.O.S. should run stand-up") == "name"
    assert g.check("a", "Can you take the oldest one, Jake?") is None
    assert g.check("a", "mischief managed") is None, "a whole word"
    g.answered("a")
    clock[0] += 5
    assert g.check("a", "And the one after that?") == "follow"
    assert g.check("b", "And the one after that?") is None, "someone else's follow-up needs the name"
    clock[0] += 4
    assert g.check("a", "And the one after that?") is None, "past the window"
    g.ptt("b", "down")
    assert g.check("b", "what's the plan") == "push"
    g.ptt("b", "up")
    clock[0] += 1
    assert g.check("b", "what's the plan") == "push", "just after letting go"
    clock[0] += 1
    assert g.check("b", "what's the plan") is None
    assert near("chief", "chiefs") and not near("chief", "thief s") and not near("cos", "cot")

    assert decide("") is None and decide("N") is None and decide("NO") is None
    assert decide("NO.") is False and decide("NO ") is False and decide("No") is None
    assert decide("Not yet, the queue") is True, "a reply that starts with Not"
    assert decide("Now that") is True and decide("Sure") is True and decide("I") is True
    assert decide("I'm") is True
    assert sentences("One. Two? Thr") == (["One.", "Two?"], "Thr")
    assert first_clause("Sure, I") == (None, "Sure, I"), "too short to say alone"
    assert first_clause("The export fix landed, and Jake") == ("The export fix landed,", "and Jake")
    assert first_clause("Three things: the") == (None, "Three things: the")
    assert voice_of("kokoro:af_heart,bf_emma") == ("kokoro", ["af_heart", "bf_emma"])
    assert voice_of(None) == ("kokoro", [KOKORO_VOICE])
    assert speaker_of("fake", None).name == "fake"
    global kokoro_here
    here = kokoro_here
    try:
        kokoro_here = lambda: False
        assert speaker_of("auto", "kokoro:af_heart") is None, "no Apple GPU: written only, never a failure"
        kokoro_here = lambda: True
        k = speaker_of("auto", "kokoro:af_heart,bf_emma")
        assert k.name == "kokoro" and k.voice == "af_heart,bf_emma" and k.lang == "a", "the blend, as Kokoro reads it"
        assert speaker_of("auto", "kokoro:bm_george").lang == "b"
        assert speaker_of("kokoro", None).voice == KOKORO_VOICE
        assert speaker_of("auto", "inworld:ashley") is None, "a hosted engine isn't here yet"
        assert speaker_of("auto", "kokoro:jf_alpha") is None, "English voices only"
        assert speaker_of("auto", "kokoro:") is None
    finally:
        kokoro_here = here
    if not (sys.platform == "darwin" and shutil.which("say")):
        assert speaker_of("say", None) is None, "no `say`: written only, never a failure"

    async def run():
        said = []
        os.environ["ARUGULA_TALKER_FAKE_WORD"] = "chief"
        t = Talker(
            {"name": "Chief", "names": ["Chief of staff"], "character": "chr_1", "owner": "acc_a"},
            FakeLlm(),
            FakeSpeaker(),
            said.append,
        )
        me = {"kind": "account", "id": "acc_a"}
        jake = {"kind": "account", "id": "acc_j"}
        await t.heard(jake, "Jake", "Did the export fix land?")
        assert not said and not t.llm.prompts, "not for it: no LLM call"
        await t.heard(me, "Aaron", "Chief, did it?")
        assert len(t.llm.prompts) == 1
        p = t.llm.prompts[0]
        assert 'Jake: "Did the export fix land?"' in p and 'from Aaron (your owner):\n"Chief, did it?"' in p, p
        line = said[-1]["item"]
        assert said[-1]["type"] == "item" and line["speaker"] == {"kind": "character", "id": "chr_1"}
        assert line["name"] == "Chief" and line["text"] == "I'm here. What do you need?"
        assert t.history[-1] == ("Chief (you)", "I'm here. What do you need?")
        # A follow-up inside the window reaches the LLM, which says NO.
        await t.heard(me, "Aaron", "Thanks, good.")
        assert len(t.llm.prompts) == 2 and len(said) == 1, "NO: nothing said"
        # A tool call with no hook: it says it'll put it in the thread.

        class ToolLlm(FakeLlm):
            async def stream(self, prompt, tools=None):
                yield "Let me look."
                yield {"tool": "board_read", "args": {}, "id": "t1"}

        t.llm = ToolLlm()
        await t.heard(me, "Aaron", "Chief, what's on the board?")
        assert said[-1]["item"]["text"] == f"Let me look. {LATER}", said[-1]
        # The first clause is said alone, then whole sentences.
        os.environ["ARUGULA_TALKER_FAKE_REPLY"] = "The export fix landed this morning, and Jake merged it. Anything else?"
        t.llm, pieces = FakeLlm(), []

        async def collect(queue):
            while (s := await queue.get()) is not None:
                pieces.append(s)

        t.say = collect
        await t.heard(me, "Aaron", "Chief, did the export fix land?")
        assert pieces == ["The export fix landed this morning,", "and Jake merged it.", "Anything else?"], pieces
        del t.say
        # Reads go up the pipe and come back by id.
        task = asyncio.ensure_future(t.read("notes", {}))
        await asyncio.sleep(0)
        ask = said[-1]
        assert ask == {"type": "talker.read", "id": "r1", "tool": "notes", "args": {}}, ask
        t.read_done({"type": "talker.read.done", "id": "r1", "ok": True, "text": "Open items: none"})
        assert (await task)["text"] == "Open items: none"

    asyncio.run(run())
    print("talker: ok")


if __name__ == "__main__" and sys.argv[1:] == ["test"]:
    _tests()
