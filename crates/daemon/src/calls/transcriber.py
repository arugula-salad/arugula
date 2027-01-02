# /// script
# requires-python = ">=3.11,<3.14"
# dependencies = [
#   "livekit==1.2.1",
#   "livekit-agents==1.9.1",
#   "livekit-plugins-silero==1.9.1",
#   "livekit-plugins-turn-detector==1.9.1",
#   "numpy>=2,<3",
#   "mlx-whisper==0.4.3; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "faster-whisper==1.2.1; sys_platform != 'darwin' or platform_machine != 'arm64'",
#   "anthropic>=0.40,<1",
#   "mlx-audio==0.6.10; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "misaki==0.9.4; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "num2words==0.5.14; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "spacy==3.8.18; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "en-core-web-sm @ https://github.com/explosion/spacy-models/releases/download/en_core_web_sm-3.8.0/en_core_web_sm-3.8.0-py3-none-any.whl ; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "phonemizer-fork==3.3.2; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "espeakng-loader==0.2.4; sys_platform == 'darwin' and platform_machine == 'arm64'",
#   "kokoro-onnx==0.6.1; sys_platform != 'darwin' or platform_machine != 'arm64'",
# ]
# ///
"""A voice call's transcriber (Arugula #1922, aru-146).

The daemon runs one per call with `uv run --script`, under a `uv` cache
of its own, and runs `transcriber.py warm` as it starts, so no call waits
on a cold build (#2281). It talks to it in JSON lines: it says `join` on
stdin with the call's URL and a transcriber token (never control's
credential, nor LiveKit's secret), and reads what happened on stdout.
Logs go to stderr. Either goes when its stdin closes: the daemon went
(#2374).

Each participant's track is heard on its own (one listener per track):
silero finds the turns (a line at each half-second pause), and Whisper
`small.en` transcribes each, with the call's names as its prompt: its
people and characters, and once a talker is on, the names its pack read
(`prompt`, #2149) (mlx-whisper on an Apple GPU, faster-whisper on a CPU
elsewhere). Audio is kept in memory for one turn and never written.
A person on two joins (a laptop and a phone, two tabs) is heard on each,
and a turn of theirs is kept once (`repeat`, #2148). One person's voice
on another's mic (speakers, or earbuds that leak) is heard on both: the
same words (three or more) at the same time, one clearly off its mic, are
kept once, under whoever's own mic it's on (`together`, `leak`, #2220). A turn well under
the speaker's own level is said to the talker as an aside (`aside`, #2149):
kept in the transcript, never dropped. One further under is someone else
in their room, or across it (`far`, #2155): never a line, unless it's
long, then an aside (#2190). Either one, its level heard as it's said
(`Level`), never stops the talker.
What Whisper makes of laughter and noise (#2061) is dropped before it's a
line, by its own scores and the text's shape (`junk`; a long line never
for no speech alone, #2190), and logged without its words; so is a stock
phrase it makes of a click ("thank you", #2093) when it's unsure of it or
the VAD heard little.

In: `join` {url, token, hint, paused, stt}; `stop`; and for a talker,
`talker.start`, `talker.pack`, `talker.stop`, `talker.read.done`, `talker.act.done`,
`talker.say`, `talker.voice`, `talker.leave`, `talker.guided`,
`talker.guided.done`, and `talker.cards` and `talker.card` (the cards its
character's session raised for people on the call, #2331; below).
Out: `joined`; `item` {item: a TranscriptItem}; `people` {people}; `leaving`
{why}; `error` {error}; and a talker's `talking`, `quiet`, `talker.read`,
`talker.act` (a request handed to the character's session, #2006), whose
reply comes back as `talker.say` {text, seq, for: the hand-off it
answers, #2358}, said at a gap in the talk
and answered `talker.said` {seq, said} (#2271), and
`talker.guided` {id, guided, move} (a step word or a note moving the
call's guided session, #2242), answered `talker.guided.done`. The daemon
also sends `talker.guided` {session} whenever the guided session changes.

Anyone on the call (a person's join) may pause it with a data packet on
`transcript.control`, `{"pause": true}`, and resume it with `false`. While
paused nothing is heard: frames are dropped before the VAD. The pause is
in this participant's attributes (`paused`, `paused_by`) for every page.
Each line also goes to the call as a text stream on `lk.transcription`,
for the live panel.

Only those messages go to stdout: anything else a package prints there
goes to stderr with the logs.

A character's talker (#2002) is a mode of this worker (`talker.py`): one
more consumer of each line, and a connection of its own to speak.
`talker.start` {talk, url, token (the character's), name, names,
character, owner, voice, llm, speaker, pack_later} turns it on, at join or
later, and `talker.stop` off; the transcript goes on either way. Its pack
is read while it joins (#2284) and comes after as `talker.pack` {talk,
prefix (#2004), tools (its reads, #2005), vocab (the call's names,
#2149)}, for the talker of the same `talk`, joining or on: it answers
nothing until it's in (`Talker.pack_in`). `talker.voice` {voice} (#2057) is its
owner's new pick: its next line is in it. `talker.leave` {end} (#2230) is
its session asking it to hang up (`leave_call`): it says its goodbye and
leaves, as when asked on the call, and says `quiet` {left, end}. Its own track isn't transcribed: it writes
its lines itself. It answers a person's whole turn, not each line: it
holds their lines until they've been quiet a while (`Talker.hear_line`,
#2059), longer when `dangling` or LiveKit's text turn model
(`livekit-plugins-turn-detector`, loaded as the first talker comes on,
#2068) says they're mid-thought. Push-to-ask is a person's data packet on
`ptt`, and the note key (#2257) one on `call.note`. While transcription is
paused, the talker hears nothing either: the call so far that it keeps
(#2007) only says there was a pause.
"""

import asyncio
import difflib
import json
import os
import queue
import re
import statistics
import sys
import threading
import time
import zlib

import numpy as np
from livekit import rtc
from livekit.agents import vad
from livekit.plugins import silero

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import talker as talking  # noqa: E402

SR = 16000
CONTROL_TOPIC = "transcript.control"
LINES_TOPIC = "lk.transcription"
# Leave once no person has been on the call this long (a reconnect's grace).
EMPTY_S = 30.0
# Sooner once its talker ended the call (#2230): nobody's coming back, and
# the summary is waited for.
ENDED_S = 3.0
# A turn this short is a cough or a click: Whisper makes words up for it.
MIN_TURN_S = 0.3
WHISPER = "small.en"

# What Whisper makes of laughter and noise (#2061). Measured on spoken short
# lines (yeah, ok, ha nice, mm, no: no_speech at most 0.21, logprob at least
# -0.76) and laughter, hum and noise clips (the call's names echoed back at
# no_speech 0.63 to 0.87, or a hum's made-up words at logprob -7).
NO_SPEECH = 0.5  # with LOW_LOGPROB: Whisper thinks there was no speech
NO_SPEECH_SURE = 0.8  # alone
LOW_LOGPROB = -0.4
WORST_LOGPROB = -1.0  # Whisper's own retry line: a guess
MOST_REPEATS = 2.4  # gzip ratio, as Whisper reckons it: a loop
# A segment of this many words is never dropped for no speech alone
# (#2190): only as unsure, a loop or repeats. Whisper's no_speech is its
# guess at the window's start, so a long line after a quiet stretch gets a
# high one. Measured on mlx-whisper `small.en`, `say` paragraphs (five
# voices) after 16 to 26 s of silence, room noise or hum: no_speech up to
# 0.85 at logprob -0.27, and 0.5 to 0.73 at -0.42 to -0.77, for lines of 6
# to 45 words; what it made of silence, noise and hum at no_speech over 0.5
# was one word ("you"), and its long made-up lines (clicks, reversed
# speech) were unsure (-1.3 and under) or repeats (2.2 and over) anyway.
LONG_WORDS = 6
# A unit of up to 12 characters said 8 times or more in a row, over 40% of
# the text: `C!C!C!…`, `the the the…`.
LOOP = re.compile(r"(.{1,12}?)\1{7,}", re.S)
LOOP_SHARE = 0.4
# Whisper's own marks for what isn't speech: [Laughter], (laughs), *music*.
TAG = re.compile(r"\[[^\]]*\]|\([^)]*\)|\*[^*]*\*|♪+")
# What Whisper says for a click, a tap or a bump (#2093): a phrase it learnt
# from videos' silences. Said alone (once or over again), it's dropped when
# Whisper isn't sure of it or the VAD heard little. Measured on mlx-whisper
# `small.en`: "thank you", "thanks", "bye" said (macOS `say`, four voices,
# fast and at -20 dB) at no_speech at most 0.10 and logprob at least -0.36
# with the call's names as a hint (0.23 and -0.77 without one), and as
# little as 0.32 s of speech; what it made of noise, "Thank you.", "you",
# "Okay.", "Hello.", "Huh?", at no_speech 0.37 to 0.85 or logprob -0.84 to
# -0.98, and on the call (#2093) "Thank you." at no_speech 0.53 to 0.58.
PHRASES = [
    "thank you", "thank you very much", "thank you so much", "thanks", "thanks a lot",
    "thank you for watching", "thanks for watching", "thank you for listening",
    "thanks for listening", "please subscribe", "like and subscribe", "subscribe",
    "see you next time", "see you in the next video", "you", "bye", "bye bye", "goodbye",
    "okay", "ok", "oh", "hello", "hi", "huh", "so", "the", "i", "uh", "um",
]
PHRASE = re.compile(r"(?:(?:%s)\b ?)+" % "|".join(sorted(map(re.escape, PHRASES), key=len, reverse=True)))
PHRASE_NO_SPEECH = 0.25
PHRASE_LOGPROB = -0.8
PHRASE_SPEECH_S = 0.25  # the VAD's speech in the turn, padding aside
PHRASE_QUIET_DB = -50.0  # its loudest 100 ms (said at -20 dB: -40)
# One person on two joins (a laptop and a phone, two tabs) is heard on each
# join's microphone (#2148): a turn of theirs that shares more than this of
# the shorter one with a turn of theirs already heard is that turn again.
REPEAT_OVERLAP = 0.5
# One person's voice on another's mic (#2220): Jake's speakers into Aaron's
# mic, so each line came on both tracks, a few hundred ms apart, under both
# names. Two people's turns this near in time (ms), of `TWIN_WORDS` or
# more whose words share this much (`twin`), are one line when one is
# `TWIN_DB` further under its own mic's level than the other (`leak`): it's
# the other's voice. Short ones ("yeah", "okay"), which two people do say at
# once, and any pair whose level doesn't tell, are both kept. A turn another
# person's turn overlaps, still being said, waits for theirs, at most
# `TWIN_WAIT_S`; a turn heard alone never waits.
TWIN_SHIFT_MS = 1000
TWIN_SAME = 0.6
TWIN_WORDS = 3
TWIN_DB = 6.0
TWIN_WAIT_S = 2.0
TWIN_POLL_S = 0.05
# Whisper's prompt (#2149): the call's people and characters, then its own
# names (the talker's pack's `vocab`), as many as fit. Whisper keeps at most
# 223 tokens of a prompt, from its end, and leans on what's nearest the
# audio, so the most wanted go last. Measured on mlx-whisper `small.en`,
# eight `say` voices saying eight lines of Aaron's polish call: the names
# right 88 of 128 times with the people alone, 123 with the board's names;
# plain lines as well heard (word error 0.016, then 0.014); and noise and
# silence made nothing, where the people alone made "Thank you.".
PROMPT_CHARS = 480
# Speech not meant for the call (#2149): a turn this much quieter than the
# speaker's own lines is marked an aside for the talker, never dropped.
# Whisper hears a side line as surely as one to the call (no_speech at most
# 0.14, on `say` clips turned away, off-mic, and another voice across a
# room at 15 and 25 dB under), and silero's confidence doesn't tell them
# apart (0.59 to 0.80 for lines said near); the level does. 10 dB under is
# past a turned head (about 6) and short of a voice across the room (15 and
# more): the browser's gain control narrows it, so it errs towards a line.
ASIDE_DB = 10.0
ASIDE_AFTER = 3  # lines of theirs heard before their level is known
ASIDE_KEEP = 20  # lines of theirs their level is the median of
# Someone else in the speaker's room (#2155): a turn this much under the
# speaker's own lines is never a line, and like an aside, never stops the
# talker. Measured through this worker (silero, then mlx-whisper `small.en`)
# on `say` clips: the speaker's lines at -20 dB, said turned away (put 6
# under, measured 4 to 8), and another voice across a reverberant room put
# at 12, 15, 20 and 25 dB under, which measured 12 to 22 under (the room's
# echo fills it in). Whisper made a line of every one down to 20; at 25
# silero heard nothing. 11 is past an aside of their own (#2149: a turned
# head about 6, off-mic up to 10) and short of the nearest a far voice was
# (11.6).
FAR_DB = 11.0
# A far turn of this many words is a line, marked an aside, not dropped
# (#2190): someone across the room is heard in a line or two, and a long,
# coherent turn is more likely the speaker's own, said quietly.
FAR_LONG_WORDS = 40
# Their level is steady enough to drop a turn by, or to keep the talker
# talking over one, once it's this much of their own speech, and
# `ASIDE_AFTER` lines: until then a quiet turn is at most an aside.
STEADY_S = 5.0


def _norm(text):
    return re.sub(r"[^a-z0-9']+", " ", text.lower()).strip()


def prompt(names, vocab, most=PROMPT_CHARS):
    """Whisper's prompt: `names` (the call's people and characters), then
    `vocab`, each in the order most wanted first, as many as fit in `most`
    characters, written most wanted last."""
    kept, seen, size = [], set(), 0
    for n in [*names, *vocab]:
        key = _norm(n or "")
        if not key or key in seen or size + len(n) + 2 > most:
            continue
        seen.add(key)
        kept.append(n)
        size += len(n) + 2
    return ", ".join(reversed(kept)) + "." if kept else ""


def echo(text, hint):
    """Whether `text` is only the prompt's names, three or more of them,
    said back: what Whisper makes of noise with a long prompt."""
    names = {_norm(n) for n in hint.rstrip(".").split(", ")}
    said = [_norm(p) for p in re.split(r"[,.;!?]", text)]
    said = [s for s in said if s]
    return len(said) >= 3 and all(s in names for s in said)


def under(levels, level_db):
    """How far `level_db` is under the speaker's own level, the median of
    `levels` (their last lines'), in dB; None until it's known."""
    if len(levels) < ASIDE_AFTER or level_db is None:
        return None
    return statistics.median(levels) - level_db


def aside(levels, turn):
    """Why a turn is an aside (#2149): its level so far under the speaker's
    own, the median of `levels`, their last lines'; or None."""
    off = under(levels, (turn or {}).get("level_db"))
    return f"{off:.0f} dB quieter than they usually are" if off is not None and off >= ASIDE_DB else None


def steady(levels, spoken):
    """Whether the speaker's own level is known well enough to drop a turn
    by (#2155): `ASIDE_AFTER` lines of theirs, and `spoken` (their seconds
    of speech) `STEADY_S` or more."""
    return len(levels) >= ASIDE_AFTER and spoken >= STEADY_S


def far(levels, turn, spoken, text=""):
    """Whether a turn is someone else in the speaker's room (#2155): `FAR_DB`
    or more under their own level, once it's `steady`; and `text`, what
    Whisper made of it, under `FAR_LONG_WORDS` words (#2190)."""
    off = under(levels, (turn or {}).get("level_db"))
    return steady(levels, spoken) and off is not None and off >= FAR_DB and len(text.split()) < FAR_LONG_WORDS


class Level:
    """A turn's level as it's said (#2155), as `measure` gives it once it's
    over: the mean power of its 100 ms within 20 dB of the loudest. Fed the
    VAD's frames from its start."""

    def __init__(self):
        self.rest = np.zeros(0, dtype=np.float32)
        self.db = []  # each 100 ms's

    def add(self, pcm):
        pcm = np.concatenate([self.rest, pcm])
        w = SR // 10
        n = len(pcm) // w * w
        if n:
            rms = np.sqrt(np.mean(pcm[:n].reshape(-1, w) ** 2, axis=1))
            self.db.extend((20 * np.log10(rms + 1e-9)).tolist())
        self.rest = pcm[n:]

    def level_db(self):
        return _level(np.array(self.db)) if self.db else None


def _level(db):
    """The mean power of the 100 ms levels `db` within 20 dB of the loudest."""
    return float(10 * np.log10(np.mean(10 ** (db[db > db.max() - 20] / 10))))


def junk(seg, hint="", turn=None):
    """Why a segment of Whisper's isn't speech, or None when it's a line.
    `seg`: its text and, when Whisper gave them, `no_speech_prob`,
    `avg_logprob` and `compression_ratio`. `turn`, when the segment is the
    whole turn: the VAD's `speech_s` and its loudest 100 ms, `loud_db`."""
    text = TAG.sub(" ", seg.get("text") or "").strip()
    if not text:
        return "empty"
    nsp = seg.get("no_speech_prob")
    lp = seg.get("avg_logprob")
    cr = seg.get("compression_ratio")
    short = len(text.split()) < LONG_WORDS  # a long line isn't dropped for no speech (#2190)
    if short and nsp is not None and (nsp > NO_SPEECH_SURE or (nsp > NO_SPEECH and lp is not None and lp < LOW_LOGPROB)):
        return f"no speech ({nsp:.2f})"
    if lp is not None and lp < WORST_LOGPROB:
        return f"unsure ({lp:.2f})"
    if cr is not None and cr > MOST_REPEATS:
        return f"repeats ({cr:.1f})"
    loop = max((m.end() - m.start() for m in LOOP.finditer(text)), default=0)
    if loop >= LOOP_SHARE * len(text):
        return "loops"
    if len(text) > 24 and len(text) / len(zlib.compress(text.encode())) > MOST_REPEATS:
        return "repeats"
    words = [c for c in text if c.isalnum() or c == "'"]
    if len(words) < 0.5 * len(text.replace(" ", "")):
        return "symbols"
    said = _norm(text)
    if not said:
        return "symbols"
    if hint and ((said == _norm(hint) and "," in hint) or echo(text, hint)):  # the names it was given, back
        return "the hint"
    if PHRASE.fullmatch(said + " "):
        if nsp is not None and nsp > PHRASE_NO_SPEECH:
            return f"a stock phrase, no speech ({nsp:.2f})"
        if lp is not None and lp < PHRASE_LOGPROB:
            return f"a stock phrase, unsure ({lp:.2f})"
        turn = turn or {}
        if turn.get("speech_s") is not None and turn["speech_s"] < PHRASE_SPEECH_S:
            return f"a stock phrase, {turn['speech_s']:.2f} s of speech"
        if turn.get("loud_db") is not None and turn["loud_db"] < PHRASE_QUIET_DB:
            return f"a stock phrase, quiet ({turn['loud_db']:.0f} dB)"
    return None


def repeat(heard, who, at, end):
    """Whether `who`'s turn from `at` to `end` (ms) is one of theirs
    already in `heard` (who to their last turns), heard on another of
    their joins: a person says one thing at a time. If not, it's kept."""
    mine = heard.setdefault(who, [])
    for a, e in mine:
        if min(e, end) - max(a, at) > REPEAT_OVERLAP * min(e - a, end - at):
            return True
    mine.append((at, end))
    del mine[:-8]
    return False


def near(a, b):
    """Whether two lines' turns, `at` to `end` (ms), are heard at the same
    time, give or take `TWIN_SHIFT_MS`."""
    return min(a["end"], b["end"]) + TWIN_SHIFT_MS > max(a["at"], b["at"])


def twin(a, b):
    """Whether lines `a` and `b` say the same (#2220): two speakers', `near`
    in time, each of `TWIN_WORDS` words or more, sharing `TWIN_SAME` of the
    longer's words, or nearly all of a shorter one of four or more (a turn
    cut in two on one mic and not the other)."""
    if a["speaker"] == b["speaker"] or not near(a, b):
        return False
    wa, wb = _norm(a["text"]).split(), _norm(b["text"]).split()
    if min(len(wa), len(wb)) < TWIN_WORDS:
        return False
    same = sum(m.size for m in difflib.SequenceMatcher(None, wa, wb, autojunk=False).get_matching_blocks())
    return same >= TWIN_SAME * max(len(wa), len(wb)) or (min(len(wa), len(wb)) >= 4 and same >= 0.8 * min(len(wa), len(wb)))


def leak(a, b):
    """Whether line `b` is `a`'s speaker heard on `b`'s mic (#2220): its
    `twin`, and `TWIN_DB` or more further under its own mic's level
    (`under`) than `a` is. Until both levels are known, it isn't."""
    ua, ub = a.get("under"), b.get("under")
    return ua is not None and ub is not None and ub - ua >= TWIN_DB and twin(a, b)


def once(lines, said=()):
    """`lines`, heard at the same time, less each that's a `leak` of
    another of them or of a line already `said`: kept, and dropped, each in
    the order they started."""
    kept, dropped = [], []
    for line in sorted(lines, key=lambda l: l["at"]):
        (dropped if any(leak(k, line) for k in [*said, *lines] if k is not line) else kept).append(line)
    return kept, dropped


def heard(segs, hint="", turn=None):
    """The text of the segments that are speech; the rest are logged (why
    and how long, never what) and dropped. `turn`: the VAD's measure of
    the turn (`junk`), which speaks for a segment only when it's alone."""
    kept = []
    for seg in segs:
        why = junk(seg, hint, turn if len(segs) == 1 else None)
        if why:
            log(f"dropped a segment: {why}, {len(seg.get('text') or '')} chars")
        else:
            kept.append(TAG.sub(" ", seg["text"]).strip())
    return re.sub(r"\s+", " ", " ".join(kept)).strip()


def measure(pcm, ev):
    """A turn as the VAD heard it, for `junk`: its speech, padding aside,
    and its loudest 100 ms in dBFS; and for `aside`, its level: the mean
    power of its 100 ms within 20 dB of the loudest, so pauses and padding
    don't count."""
    w = SR // 10
    n = len(pcm) // w * w
    if n:
        db = 20 * np.log10(np.sqrt(np.mean(pcm[:n].reshape(-1, w) ** 2, axis=1)) + 1e-9)
    else:
        db = np.array([20 * np.log10(np.sqrt(np.mean(pcm**2)) + 1e-9)])
    return {"speech_s": float(ev.speech_duration), "loud_db": float(db.max()), "level_db": _level(db)}


def log(*a):
    print("transcriber:", *a, file=sys.stderr, flush=True)


# The daemon's pipe: `keep_stdout` points stdout at stderr, so a package's
# print (mlx-audio's) can't break a message.
OUT = sys.stdout


def keep_stdout():
    global OUT
    OUT = os.fdopen(os.dup(1), "w")
    os.dup2(2, 1)
    sys.stdout = sys.stderr


def say(msg):
    OUT.write(json.dumps(msg) + "\n")
    OUT.flush()


# Set once the worker has joined its call: the daemon going after that
# makes it leave as for `stop`, before it, exit (`daemon_lines`).
JOINED = threading.Event()


def daemon_lines():
    """The daemon's lines on stdin, read on a thread of their own from the
    start, then "" when it closes (#2374). Only the daemon holds the pipe,
    so it closes when the daemon goes, even SIGKILLed: a worker that hasn't
    joined (warming, or fetching a model for its call) exits at once rather
    than fetch for nobody."""
    lines = queue.SimpleQueue()

    def follow():
        for line in iter(sys.stdin.readline, ""):
            lines.put(line)
        if not JOINED.is_set():
            log("the daemon went: exiting")
            os._exit(0)
        lines.put("")

    threading.Thread(target=follow, daemon=True).start()
    return lines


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

    async def run(self, f, *args):
        """`f` off the event loop: on the GPU's one thread for mlx-whisper,
        which Kokoro shares (`talker.GPU`)."""
        pool = talking.GPU if self.kind != "fake" and self.model is None else None
        return await asyncio.get_running_loop().run_in_executor(pool, f, *args)

    def warm(self):
        if self.kind != "fake":
            self.text(np.zeros(SR, dtype=np.float32), "")

    def text(self, pcm, hint, turn=None):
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
            return heard(out["segments"], hint, turn)
        segs, _ = self.model.transcribe(
            pcm,
            language="en",
            initial_prompt=hint or None,
            condition_on_previous_text=False,
            without_timestamps=True,
        )
        return heard([vars(s) for s in segs], hint, turn)


class Transcriber:
    ended = False  # its talker ended the call for its owner (#2230)
    joining = None  # the talker joining, until it's on
    pack_in = None  # the last `talker.pack`, for a talker not yet made (#2284)
    n_talks = 0  # talkers begun or stopped: one stopped while it joined leaves

    def __init__(self, room: rtc.Room, stt: Stt, vad_model, hint, paused):
        self.room, self.stt, self.vad = room, stt, vad_model
        self.hint = list(hint)
        self.vocab = []  # the call's own names, from a talker's pack (#2149)
        self.levels = {}  # track sid to its last lines' levels: `aside`
        self.spoken = {}  # track sid to its lines' seconds of speech: `steady`
        self.paused = paused
        self.listening = set()  # track sids: one listener each
        self.turns = asyncio.Queue()  # (who, name, pcm, at, end, track sid, measure), in the order they ended
        self.heard = {}  # (kind, id) to their last turns' (at, end): `repeat`
        self.later = []  # turns taken from `turns` for `together`, not yet heard
        self.speaking = {}  # track sid to (whose, when it started, ms) while a turn is said
        self.said = []  # the last lines said, for `twin`
        self.segment = 0
        self.busy = False  # a turn is being transcribed
        self.talker = None  # a character's talker, when one is on
        self.eou = talking.Eou()  # its talkers' turn model (#2068), loaded once a worker
        self.next_voice = None  # a `talker.voice` that came while it joined

    def names(self):
        """Whisper's prompt (`prompt`): who's on the call, its characters,
        then the call's own names. Made at each turn, so it follows who's
        on."""
        names = list(self.hint)
        for p in self.room.remote_participants.values():
            if p.name and whose(p)["kind"] not in ("transcriber", "character") and p.name not in names:
                names.append(p.name)
        return prompt(names, self.vocab)

    def people(self):
        if self.talker:  # whom a line may be said to instead (#2031, #2144)
            for p in self.room.remote_participants.values():
                w = whose(p)
                if w["kind"] == "account":
                    self.talker.gate.met(p.name)
                elif w["kind"] == "character" and w["id"] != self.talker.character:
                    self.talker.gate.met_character(p.name)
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
        if not pkt.participant or pkt.topic not in (CONTROL_TOPIC, talking.PTT_TOPIC, talking.NOTE_TOPIC):
            return
        by = whose(pkt.participant)
        if by["kind"] != "account":  # only a person pauses, asks or notes
            return
        if pkt.topic in (talking.PTT_TOPIC, talking.NOTE_TOPIC):
            try:
                state = json.loads(pkt.data).get("state")
            except (ValueError, AttributeError):
                return
            if self.talker and not self.paused:
                held = self.talker.ptt if pkt.topic == talking.PTT_TOPIC else self.talker.note
                held(by["id"], state)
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
            self.later.clear()
        say({"type": "item", "item": {"kind": "paused" if pause else "resumed", **mark}})
        if self.talker:
            self.talker.paused(pkt.participant.name, pause)
        asyncio.ensure_future(self.show_pause())

    def on_track(self, track, pub, participant):
        if (
            track.kind == rtc.TrackKind.KIND_AUDIO
            and whose(participant)["kind"] not in ("transcriber", "character")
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
                self.speaking.pop(track.sid, None)

        asyncio.ensure_future(pump())
        who = whose(participant)["id"]
        level = Level()
        async for ev in vs:
            # Anyone talking over the talker ducks it; once it's speech, or
            # their line is kept, it stops; a click comes to nothing (#2097).
            # Speech well under their own level is someone else, or an aside:
            # its voice comes back up (#2155).
            if ev.type == vad.VADEventType.START_OF_SPEECH:
                level = Level()
                self.speaking[track.sid] = (whose(participant), now_ms() - int(ev.speech_duration * 1000))
                if self.talker and not self.paused:
                    self.talker.barge(who)
            if ev.type in (vad.VADEventType.START_OF_SPEECH, vad.VADEventType.INFERENCE_DONE) and ev.speaking:
                level.add(np.concatenate([np.frombuffer(f.data, dtype=np.int16) for f in ev.frames]).astype(np.float32) / 32768)
            if ev.type == vad.VADEventType.INFERENCE_DONE and ev.speaking and self.talker:
                levels = self.levels.get(track.sid, [])
                off = under(levels, level.level_db()) if steady(levels, self.spoken.get(track.sid, 0.0)) else None
                self.talker.speech(who, ev.speech_duration, off is not None and off >= ASIDE_DB)
            if ev.type == vad.VADEventType.END_OF_SPEECH and self.talker:
                self.talker.stopped(who)
            if ev.type != vad.VADEventType.END_OF_SPEECH:
                continue
            self.speaking.pop(track.sid, None)
            pcm = np.concatenate([np.frombuffer(f.data, dtype=np.int16) for f in ev.frames])
            pcm = pcm.astype(np.float32) / 32768
            if self.paused or len(pcm) < MIN_TURN_S * SR:
                if self.talker:
                    self.talker.dropped(who)
                continue
            end = now_ms() - int(ev.silence_duration * 1000)
            at = end - int(len(pcm) * 1000 / SR)
            speaker = whose(participant)
            if repeat(self.heard, (speaker["kind"], speaker["id"]), at, end):
                # Heard on their other join already: one line (#2148).
                if self.talker:
                    self.talker.dropped(who)
                continue
            self.turns.put_nowait((whose(participant), participant.name, pcm, at, end, track.sid, measure(pcm, ev)))
            if self.talker:
                self.talker.queued(who)  # its turn waits for this line
        self.speaking.pop(track.sid, None)
        if self.talker and who in self.talker.talking:  # they left mid-turn
            self.talker.stopped(who)
            self.talker.dropped(who)

    async def transcribe(self):
        # One at a time, in the order the turns ended; with the turns of
        # others heard at the same time, so one voice on two mics is one
        # line (`together`, #2220).
        while True:
            first = self.later.pop(0) if self.later else await self.turns.get()
            self.busy = True
            try:
                lines = []
                for turn in await self.together(first):
                    line = await self.hear(turn)
                    if line:
                        lines.append(line)
                kept, dropped = once(lines, self.said)
                for line in dropped:  # one person's voice, on another's mic too
                    log(f"heard on another's mic: {len(line['text'])} chars")
                    if self.talker:
                        self.talker.dropped(line["speaker"]["id"])
                for line in kept:
                    await self.keep(line)
            finally:
                self.busy = False

    async def together(self, first):
        """`first` and the turns of others heard at the same time (`near`),
        once each is over: one person's voice on another's mic is heard on
        both (#2220). A turn another person started during waits for it, at
        most `TWIN_WAIT_S`."""
        mine, at, end = first[0], first[3], first[4]
        group = [first]
        deadline = time.monotonic() + TWIN_WAIT_S
        while True:
            while not self.turns.empty():
                self.later.append(self.turns.get_nowait())
            for t in [t for t in self.later if t[0] != mine and near({"at": at, "end": end}, {"at": t[3], "end": t[4]})]:
                self.later.remove(t)
                group.append(t)
            saying = [s for s in self.speaking.values() if s[0] != mine and at - TWIN_SHIFT_MS <= s[1] < end]
            if not saying or time.monotonic() >= deadline:
                return group
            await asyncio.sleep(TWIN_POLL_S)

    async def hear(self, turn):
        """A turn as a line, or None: what Whisper made of it, unless that's
        nothing or someone else in their room (`far`)."""
        who, name, pcm, at, end, sid, m = turn
        text = ""
        try:
            text = await self.stt.run(self.stt.text, pcm, self.names(), m)
        except Exception as e:  # one bad turn mustn't end the call's transcript
            log(f"a turn failed: {e!r}")
        finally:
            if self.talker:
                self.talker.transcribed(who["id"])
                if not text or self.paused:
                    self.talker.dropped(who["id"])
        if not text or self.paused:
            return None
        levels = self.levels.setdefault(sid, [])  # a mic's own: two joins, two levels
        if far(levels, m, self.spoken.get(sid, 0.0), text):  # someone else in their room (#2155)
            log(f"not theirs: {under(levels, m['level_db']):.0f} dB quieter than they usually are, {len(text)} chars")
            if self.talker:
                self.talker.dropped(who["id"])
            return None
        if self.talker and self.talker.own_voice(who["id"], text, at):  # through their speakers (#2221)
            self.talker.dropped(who["id"])
            return None
        under_db = under(levels, (m or {}).get("level_db"))
        return {"speaker": who, "name": name, "text": text, "at": at, "end": end, "sid": sid, "turn": m, "under": under_db}

    async def keep(self, line):
        """Say a line: to the daemon, the talker and the live panel."""
        who, sid, turn = line["speaker"], line["sid"], line["turn"]
        self.said.append(line)
        del self.said[:-16]
        levels = self.levels.setdefault(sid, [])
        name, text, at = line["name"], line["text"], line["at"]
        say({"type": "item", "item": {"kind": "line", "speaker": who, "name": name, "text": text, "at": at, "end": line["end"]}})
        # Kept in the transcript either way: only the talker is told.
        off = aside(levels, turn)
        if off:
            log(f"an aside: {off}")
        elif (turn or {}).get("level_db") is not None:
            levels.append(turn["level_db"])
            del levels[:-ASIDE_KEEP]
            self.spoken[sid] = self.spoken.get(sid, 0.0) + turn.get("speech_s", 0.0)
        if self.talker:  # held until the speaker's turn is over (#2059)
            # From when it started, so a follow-up counts from there (#2058).
            self.talker.hear_line(who, name, text, at=at, aside=off)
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

    async def talk(self, start):
        """A character's talker joins the call (`talker.start`), its pack
        read meanwhile (`talker.pack`, #2284)."""
        self.next_voice = None
        await self.quiet()
        self.n_talks += 1
        n = self.n_talks
        speaker, mute = talking.speaker_why(start.get("speaker") or "auto", start.get("voice"))
        t = talking.Talker(
            start,
            talking.llm_of(start.get("llm") or "auto", start.get("prefix") or "", start.get("claude")),
            speaker,
            say,
        )
        self.joining = t
        if self.pack_in is not None:  # it came while the last one left
            self.packed(self.pack_in)
        if mute:
            # Never silent (#2102): the bar and the thread say why.
            t.text_only = talking.text_only(t.name, t.machine, mute)
        if self.eou.loading is None:
            # The turn model (#2068) loads as the first talker comes on,
            # never for a call with none (it's ~400 MB), and nothing waits
            # for it: a turn before it's ready, or with none, is
            # `dangling`'s alone. Later talkers on the call share it. Its
            # packages are imported here, before the talker's track is up:
            # on the event loop, so its chime and first words never wait on
            # them (#2290).
            self.eou.begin()
            self.eou.loading = asyncio.ensure_future(self.eou.load())
        t.eou = self.eou
        t.on_leave = lambda end: self.quiet(left=True, end=end)
        try:
            await t.join(start["url"], start["token"])
        finally:
            if self.joining is t:
                self.joining = None
        if n != self.n_talks:
            # Stopped while it joined (its pack failed, or another came).
            log(f"{t.name} was stopped as it joined: it leaves")
            await t.hang_up()
            return
        for name in [start.get("name"), *start.get("names", [])]:
            if name and name not in self.hint:
                self.hint.append(name)
        self.talker = t
        self.people()
        say({"type": "talking", "llm": t.llm.name, "speaker": t.speaker.name if t.speaker else "none", "text_only": t.text_only})
        log(f"{t.name} is on the call: llm={t.llm.name} speaker={t.speaker.name if t.speaker else 'none'} ({mute or 'speaks'})")
        if self.next_voice is not None:
            await self.revoice(self.next_voice)

    def packed(self, msg):
        """A talker's pack (`talker.pack`, #2284), read while it joined: to
        the talker of its `talk`, joining or on, else kept for the one about
        to be made."""
        self.pack_in = msg
        t = self.talker or self.joining
        if t is None or t.talk_n != msg.get("talk"):
            return
        self.pack_in = None
        # The call's own names, from its pack: kept when it leaves (#2149).
        self.vocab = [str(v) for v in msg.get("vocab") or [] if v] or self.vocab
        t.packed(msg)

    async def revoice(self, voice):
        """The talker's new voice (`talker.voice`, #2057): one that comes
        while it joins is its once it's on."""
        if self.talker is None:
            self.next_voice = voice
            return
        self.next_voice = None
        try:
            await self.talker.revoice(voice)
        except Exception as e:
            log(f"the talker's new voice didn't take: {e!r}")

    async def quiet(self, left=False, end=False):
        """The talker leaves (`talker.stop`); transcribing goes on. `left`:
        it left by itself, asked to hang up (#2230), and the daemon takes it
        off the call; `end`: it ended the call for its owner, so once no
        one's left the worker goes after `ENDED_S`, not `EMPTY_S`."""
        self.n_talks += 1  # a talker still joining leaves once it's on
        t, self.talker = self.talker, None
        if t is not None:
            self.ended = self.ended or end
            await t.hang_up()
            say({"type": "quiet", "left": True, "end": end} if left else {"type": "quiet"})


async def main():
    keep_stdout()
    lines = daemon_lines()
    first = lines.get()
    if not first:
        return
    join = json.loads(first)
    if join.get("type") != "join":
        say({"type": "error", "error": "the first message is join"})
        return
    stt = Stt(join.get("stt") or "auto")
    vad_model = silero.VAD.load(min_silence_duration=talking.VAD_SILENCE_S)
    await stt.run(stt.warm)
    room = rtc.Room()
    await room.connect(join["url"], join["token"], rtc.RoomOptions(auto_subscribe=True))
    t = Transcriber(room, stt, vad_model, join.get("hint") or [], join.get("paused"))
    await t.start()
    JOINED.set()
    say({"type": "joined"})
    log(f"joined, stt={stt.kind}")

    stop = asyncio.Event()
    why = "stopped"

    async def start_talking(msg):
        try:
            await t.talk(msg)
        except Exception as e:
            say({"type": "talker.failed", "error": f"the talker didn't join: {e!r}"})

    async def stop_talking():
        try:
            await t.quiet()
        except Exception as e:
            say({"type": "error", "error": f"the talker didn't leave: {e!r}"})

    async def read():
        loop = asyncio.get_running_loop()
        while True:
            line = await loop.run_in_executor(None, lines.get)
            if not line:  # the daemon went: leave
                break
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            kind = msg.get("type")
            if kind == "stop":
                break
            if kind == "talker.start":
                asyncio.ensure_future(start_talking(msg))
            elif kind == "talker.pack":
                t.packed(msg)
            elif kind == "talker.stop":
                asyncio.ensure_future(stop_talking())
            elif kind == "talker.read.done" and t.talker:
                t.talker.read_done(msg)
            elif kind == "talker.act.done" and t.talker:
                t.talker.act_done(msg)
            elif kind == "talker.guided" and t.talker:
                t.talker.guided_told(msg)
            elif kind == "talker.guided.done" and t.talker:
                t.talker.guided_done(msg)
            elif kind == "talker.say" and t.talker and msg.get("text"):
                asyncio.ensure_future(t.talker.relayed(str(msg["text"]), msg.get("seq"), msg.get("for")))
            elif kind == "talker.cards" and t.talker:
                t.talker.cards_told(msg)
            elif kind == "talker.card" and t.talker:
                t.talker.card_told(msg)
            elif kind == "talker.leave" and t.talker:
                asyncio.ensure_future(t.talker.part(bool(msg.get("end"))))
            elif kind == "talker.voice" and msg.get("voice"):
                asyncio.ensure_future(t.revoice(str(msg["voice"])))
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
        elif time.monotonic() - empty_since > (ENDED_S if t.ended else EMPTY_S):
            why = "empty"
            break
    if room.connection_state != rtc.ConnectionState.CONN_CONNECTED and why == "stopped" and stop.is_set():
        why = "disconnected"
    # The turns already heard are said before leaving.
    deadline = time.monotonic() + 10
    while (t.busy or not t.turns.empty() or t.later) and time.monotonic() < deadline:
        await asyncio.sleep(0.2)
    await t.quiet()
    say({"type": "leaving", "why": why})
    await room.disconnect()


def _daemon_lines_tests():
    """`daemon_lines` (#2374), run by `talker.py test`: stdin's one reader
    hands each line on whole and in order, a message just after the join
    too, and its close ends the worker before it joined, or reads "" after."""
    import types

    def through(chunks, joined):
        r, w = os.pipe()
        stdin, real_os, exits = sys.stdin, globals()["os"], []
        sys.stdin = os.fdopen(r)
        globals()["os"] = types.SimpleNamespace(_exit=exits.append)
        JOINED.clear()
        try:
            lines = daemon_lines()
            got = []
            for i, chunk in enumerate(chunks):
                real_os.write(w, chunk.encode())
                if i == 0:
                    got.append(lines.get(timeout=5))
                    if joined:
                        JOINED.set()
            real_os.close(w)
            while (line := lines.get(timeout=5)) != "":
                got.append(line)
            return got, exits
        finally:
            sys.stdin.close()
            sys.stdin, globals()["os"] = stdin, real_os
            JOINED.clear()

    join = '{"type":"join"}\n'
    # A message split across writes, just after the join, comes whole.
    got, exits = through([join, '{"type":"talker', '.start"}\n{"type":"stop"}\n'], joined=True)
    assert got == [join, '{"type":"talker.start"}\n', '{"type":"stop"}\n'], got
    assert exits == [], "joined, it leaves as for stop"
    got, exits = through([join], joined=False)
    assert got == [join] and exits == [0], (got, exits)


def _tests():
    """`junk` and `heard` (#2061), run by `talker.py test` with this file's
    packages stubbed. The segments are what mlx-whisper `small.en` made of
    clips: lines said by macOS `say`, and made laughter, hum and noise."""
    hint = "Aaron, Jake, Chief."

    def seg(text, nsp, lp, cr):
        return {"text": text, "no_speech_prob": nsp, "avg_logprob": lp, "compression_ratio": cr}

    lines = [
        seg(" Yeah.", 0.001, -0.125, 0.385),
        seg(" Yeah", 0.013, -0.614, 0.333),
        seg(" Okay", 0.021, -0.724, 0.333),
        seg(" Ha! Nice!", 0.006, -0.591, 0.529),
        seg(" Mm.", 0.207, -0.76, 0.273),
        seg(" No.", 0.094, -0.41, 0.273),
        seg(" Thank you.", 0.022, -0.184, 0.556),
        seg(" Sure, go ahead.", 0.009, -0.123, 0.652),
        seg(" Ha ha ha ha ha ha.", 0.001, -0.258, 1.286),
        seg(" Yeah.", 0.05, -0.164, 0.385),  # after six seconds of laughter
        {"text": " ok"},  # no stats: the text alone decides
        {"text": " no, no, no"},
        seg(" Jake.", 0.02, -0.3, 0.3),  # one name is a line
        # Someone addressing a person: only the whole hint, back, is junk.
        seg(" Chief?", 0.03, -0.35, 0.3),
        {"text": " Chief?"},
        {"text": " Jake, hold on."},
        {"text": " Aaron, Jake?"},
    ]
    for s in lines:
        assert junk(s, hint) is None, (s, junk(s, hint))

    noise = [
        seg(" Aaron, Jake, Chief.", 0.633, -0.709, 0.704),  # laughter, 3s
        seg(" Aaron, Jake, Chief.", 0.766, -0.636, 0.704),  # laughter, 45s
        seg(" Aaron, Jake, Chief.", 0.824, -0.682, 0.704),  # laughter in noise
        seg(" you", 0.926, -0.97, 0.273),  # pink noise, no hint
        seg(" Welcome home against fireworks superpowers", 0.597, -7.273, 0.894),  # a hum
        seg(" Aaron, Jake, Chief.", 0.1, -0.3, 0.704),  # the hint back, however sure
        # The call's (#2061): a loop, with Whisper's stats or without.
        seg(" mh!" + "IC!" + "C!" * 300, 0.3, -0.9, 9.8),
        {"text": " mh!" + "IC!" + "C!" * 300},
        {"text": " mh!IC!C!C!C!C!C!C!C!C!"},
        {"text": " the the the the the the the the the the"},
        {"text": " !?!?!.."},
        {"text": " [Laughter]"},
        {"text": " (laughs) *music* ♪♪"},
        {"text": ""},
    ]
    for s in noise:
        assert junk(s, hint), s

    # A long line after a quiet stretch (#2190): Whisper's no_speech is high,
    # but alone it never drops one. Aaron's call: 457 chars at 0.85; and
    # mlx-whisper's of `say` paragraphs after 24 to 26 s of quiet.
    said_long = (
        " So I was trying to get the release out this afternoon and it kept getting blocked by the checks on"
        " the train branch, the binaries job failed twice on the same flaky test, so I had to go through and"
        " click rerun on each one, and then the cloud pin moved underneath me and I had to start over from the"
        " top. The thing I want from the board today is simple: every row should say where it is in one line,"
        " and the agents should post when their pull request is green."
    )
    assert len(said_long) > 450
    for s in [
        seg(said_long, 0.85, -0.3, 1.6),
        seg(" So I was trying to get the release out this afternoon and it kept", 0.845, -0.268, 1.08),
        seg(" Okay, so for the factorial safe, the freight gantries need another", 0.727, -0.434, 0.95),
        seg(" Okay, so for the factorial save, the rail signals need another loader", 0.583, -0.769, 1.06),
        seg(" OK, so for the factorial save,", 0.608, -0.423, 0.79),
    ]:
        assert junk(s, hint) is None, (s, junk(s, hint))
    # Short, it still needs to be sure; long, it's dropped as unsure, a loop
    # or repeats, as Whisper's own made-up lines of clicks and reversed
    # speech were.
    for s in [
        seg(" Okay, so the deploy", 0.85, -0.3, 0.8),
        seg(" fun.", 0.565, -0.943, 0.33),
        seg(" choop He'sioo. groper. Jo jener cebaso. competeso", 0.574, -1.385, 3.73),
        seg(" And we were never able to find the place you just", 0.096, -1.291, 3.34),
        seg(" It's so easy to say for you to say it's so easy to say", 0.483, -0.272, 14.77),
        seg(" Thank you. Thank you. Thank you.", 0.3, -0.5, 0.7),  # a stock phrase, at any length
    ]:
        assert junk(s, hint), s

    # A turn keeps its speech and drops the rest, tags taken out.
    turn = [noise[0], seg(" Okay, so the deploy", 0.01, -0.2, 0.8), noise[6], {"text": " [laughter] went fine."}]
    assert heard(turn, hint) == "Okay, so the deploy went fine.", heard(turn, hint)
    assert heard(noise, hint) == ""

    # A stock phrase (#2093): said, it's a line; made of a click, it isn't.
    # mlx-whisper's stats and silero's measure of clips: `say` at -20 dB and
    # fast (450 words a minute), and macOS's sounds (Submarine, Basso) and a
    # made bump and burst.
    said = {"speech_s": 0.42, "loud_db": -39.3}
    for s, turn in [
        (seg(" Thank you.", 0.015, -0.037, 0.56), said),  # -20 dB, fast
        (seg(" Thanks.", 0.101, -0.121, 0.47), {"speech_s": 0.32, "loud_db": -35.4}),
        (seg(" Thanks.", 0.225, -0.247, 0.47), said),  # no hint
        (seg(" Thank you.", 0.066, -0.269, 0.56), said),
        (seg(" Bye.", 0.123, -0.426, 0.33), said),
        (seg(" Okay", 0.021, -0.724, 0.333), said),
        (seg(" Thanks", 0.096, -0.767, 0.47), said),  # no hint, -20 dB
        (seg(" Thank you, Jake.", 0.4, -0.9, 0.6), said),  # not only the phrase
        (seg(" So the deploy", 0.4, -0.5, 0.6), said),
        ({"text": " Thank you."}, None),  # no stats, no measure
    ]:
        assert junk(s, hint, turn) is None, (s, junk(s, hint, turn))
        assert heard([s], hint, turn), s
    for s, turn in [
        (seg(" Thank you.", 0.699, -0.98, 0.56), said),  # Submarine
        (seg(" Thank you.", 0.3, -0.3, 0.56), said),
        (seg(" Thank you.", 0.05, -0.85, 0.56), said),
        (seg(" Okay.", 0.714, -0.98, 0.38), said),  # Basso
        (seg(" Huh?", 0.366, -0.836, 0.33), said),  # a burst
        (seg(" you", 0.846, -0.912, 0.27), said),  # a bump
        (seg(" Thank you. Thank you.", 0.3, -0.5, 0.7), said),
        (seg(" Thanks for watching!", 0.4, -0.6, 0.7), said),
        (seg(" Thank you.", 0.02, -0.2, 0.56), {"speech_s": 0.12, "loud_db": -30.0}),  # a click
        (seg(" Thank you.", 0.02, -0.2, 0.56), {"speech_s": 0.6, "loud_db": -58.0}),  # quiet
    ]:
        assert junk(s, hint, turn), s
        assert heard([s], hint, turn) == "", s
    # The VAD's measure is the whole turn's: it doesn't drop a phrase among
    # other lines.
    click = {"speech_s": 0.12, "loud_db": -30.0}
    both = [seg(" So the deploy went fine.", 0.01, -0.2, 0.8), seg(" Thank you.", 0.02, -0.2, 0.56)]
    assert heard(both, hint, click) == "So the deploy went fine. Thank you.", heard(both, hint, click)

    # Aaron's call of 2026-12-11 (#2148): on two joins, each of his turns
    # came on both, a few ms apart, and was posted twice.
    kept = {}
    aaron, jake = ("account", "a"), ("account", "j")
    assert not repeat(kept, aaron, 1000, 4000)
    assert repeat(kept, aaron, 1030, 4060), "the same turn on his other join"
    assert repeat(kept, aaron, 980, 3900)
    assert not repeat(kept, jake, 1500, 3500), "someone else talking over him"
    assert not repeat(kept, aaron, 4200, 6000), "his next turn"
    # One join cut it in two, the other heard it whole: the parts are kept.
    assert not repeat(kept, aaron, 7000, 8000)
    assert repeat(kept, aaron, 7000, 9500), "the whole, after its first part"
    assert not repeat(kept, aaron, 8600, 9500), "its second part"
    assert not repeat(kept, aaron, 9400, 11000), "a little overlap is the next turn"

    # Aaron and Jake's call of 2026-12-11 (#2220): Jake's voice came through
    # Aaron's mic too, a few hundred ms later and quieter, so each line
    # showed under both names, in a word or a stop apart.
    def line(who, text, at, end, under_db=None):
        return {"speaker": {"kind": "account", "id": who}, "name": who, "text": text, "at": at, "end": end, "under": under_db}

    said_j = line("j", "Okay, can you hear me now?", 1000, 2600, 1.0)
    copy = line("a", "Okay, can you hear me now?", 1300, 2900, 13.0)
    assert twin(said_j, copy) and twin(copy, said_j)
    assert leak(said_j, copy) and not leak(copy, said_j), "13 dB under Aaron's own level: Jake's voice"
    j2 = line("j", "You don't need to, hey Chief, you don't need to check with me, I'm on the call.", 5000, 9000)
    a2 = line("a", "You don't need to, hey chief, you don't need to check with me, I'm on the call.", 5250, 9300)
    assert twin(j2, a2), "a capital apart"
    assert twin(line("a", "I'm done, watermelon", 0, 900), line("j", "I'm done. Watermelon.", 200, 1100)), "a stop apart"
    assert not twin(said_j, line("j", "Okay, can you hear me now?", 1300, 2900)), "his own: `repeat`'s"
    assert not twin(said_j, line("a", "Okay, can you hear me now?", 4000, 5000)), "later: Aaron saying it back"
    assert not twin(said_j, line("a", "Yes, I can hear you fine.", 1300, 2900)), "Aaron answering over him"
    assert not twin(said_j, line("a", "", 1300, 2900))
    # Cut in two on one mic and whole on the other: each part is its twin.
    whole = line("a", "Okay, can you hear me now? Does it sound any better?", 1300, 5200)
    assert twin(said_j, whole) and twin(line("j", "Does it sound any better?", 3500, 5000), whole)
    # Short lines, which two people do say at once, are never twins: both
    # are kept, however far one is under its level.
    for w in ["Yeah.", "Okay.", "Yeah, okay."]:
        assert not twin(line("j", w, 1000, 1500, 1.0), line("a", w, 1100, 1600, 15.0)), w
        kept, dropped = once([line("j", w, 1000, 1500, 1.0), line("a", w, 1100, 1600, 15.0)])
        assert len(kept) == 2 and dropped == [], w

    # A leak is dropped only when its level says so.
    kept, dropped = once([copy, said_j])
    assert kept == [said_j] and dropped == [copy]
    early = line("a", "Okay, can you hear me now?", 900, 2500, 14.0)
    kept, dropped = once([early, said_j])
    assert kept == [said_j] and dropped == [early], "Jake's, though Aaron's mic heard it first"
    for ua, uj in [(3.0, 1.0), (None, 1.0), (13.0, None), (None, None)]:
        a_, j_ = line("a", "Okay, can you hear me now?", 1300, 2900, ua), line("j", "Okay, can you hear me now?", 1000, 2600, uj)
        kept, dropped = once([a_, j_])
        assert kept == [j_, a_] and dropped == [], f"its level doesn't tell ({ua}, {uj}): both kept"
    # One already said: its leak, later, isn't; a louder line after a
    # quieter one said is kept (never the wrong name).
    kept, dropped = once([copy], said=[said_j])
    assert kept == [] and dropped == [copy]
    kept, dropped = once([said_j], said=[copy])
    assert kept == [said_j] and dropped == []
    # Two people at once, saying different things: both kept, in order.
    other = line("a", "Yes, I can hear you fine.", 1300, 2900, 13.0)
    kept, dropped = once([other, said_j])
    assert kept == [said_j, other] and dropped == []

    # The prompt (#2149): who's on, then the call's names, most wanted
    # last; a name twice is once; what doesn't fit is the least wanted.
    on = ["alecraso", "Chief of staff", "Chief"]
    vocab = ["Factorio mods", "Freight gantries", "Bradbury", "freight gantries", "loader tiers"]
    assert prompt(on, vocab) == "loader tiers, Bradbury, Freight gantries, Factorio mods, Chief, Chief of staff, alecraso."
    assert prompt([], []) == "" and prompt(["Aaron"], []) == "Aaron."
    many = [f"Thing number {n}" for n in range(100)]
    p = prompt(on, many)
    assert len(p) <= PROMPT_CHARS and p.endswith("Thing number 0, Chief, Chief of staff, alecraso."), p
    assert "Thing number 99" not in p
    # Its names said back, three or more and nothing else, are noise.
    long = prompt(on, vocab)
    assert junk({"text": " Freight gantries, Bradbury, loader tiers."}, long) == "the hint"
    assert junk({"text": " Freight gantries, Bradbury?"}, long) is None, "two: someone saying them"
    assert junk({"text": " Freight gantries, Bradbury, loader tiers, they're all done."}, long) is None
    assert junk({"text": " Freight gantries."}, long) is None

    # An aside (#2149): well under the speaker's own level, once it's known.
    usual = [-24.0, -26.5, -25.0]
    assert aside(usual[:2], {"level_db": -45.0}) is None, "their level isn't known yet"
    assert aside(usual, {"level_db": -31.0}) is None, "a turned head: a line"
    assert aside(usual, {"level_db": -36.0}) == "11 dB quieter than they usually are"
    assert aside(usual, {"loud_db": -50.0}) is None and aside(usual, None) is None, "no level: a line"

    # Someone else in their room (#2155): further under, never a line,
    # once their level is steady; until then at most an aside.
    assert not far(usual, {"level_db": -33.0}, 6.0), "an aside: kept"
    assert far(usual, {"level_db": -37.0}, 6.0) and far(usual, {"level_db": -60.0}, 6.0)
    assert not far(usual[:2], {"level_db": -60.0}, 6.0), "their level isn't known yet: a line"
    assert not far(usual, {"level_db": -60.0}, 2.4), "three short lines: not steady, a line"
    assert aside(usual, {"level_db": -60.0}), "but marked an aside"
    assert not far([], {"level_db": -60.0}, 0.0) and not steady([], 0.0), "a call's first line"
    assert not far(usual, None, 6.0) and under(usual, None) is None
    # A long, coherent far turn is a line, marked an aside (#2190).
    assert far(usual, {"level_db": -40.0}, 6.0, " Honey, where are the keys? By the door.")
    assert not far(usual, {"level_db": -40.0}, 6.0, said_long), "long: an aside"
    assert aside(usual, {"level_db": -40.0})
    # A person's push-to-ask and note key (#2257) reach the talker, each as
    # its own; a character's never do, nor either while paused.
    class Join:
        def __init__(self, kind):
            self.metadata = json.dumps({"kind": kind, "id": f"{kind}_1"})

    class Pkt:
        def __init__(self, topic, state, kind="account"):
            self.participant, self.topic, self.data = Join(kind), topic, json.dumps({"state": state}).encode()

    class Heard:
        def __init__(self):
            self.got = []
            self.ptt = lambda who, state: self.got.append(("ptt", who, state))
            self.note = lambda who, state: self.got.append(("note", who, state))

    w = Transcriber.__new__(Transcriber)
    w.talker, w.paused = Heard(), None
    for pkt in [Pkt("call.note", "down"), Pkt("ptt", "down"), Pkt("call.note", "down", "character"), Pkt("other", "up")]:
        w.on_data(pkt)
    assert w.talker.got == [("note", "account_1", "down"), ("ptt", "account_1", "down")], w.talker.got
    w.paused = {"name": "Jake"}
    w.on_data(Pkt("call.note", "up"))
    assert len(w.talker.got) == 2, "paused: not heard"

    # Its level as it's said is the level `measure` gives once it's over:
    # with numpy itself, not `talker.py test`'s stub.
    if not hasattr(np, "__version__"):
        return
    t = np.arange(SR * 2) / SR
    pcm = (0.1 * np.sin(2 * np.pi * 220 * t) * (t > 0.3)).astype(np.float32)
    lv = Level()
    for i in range(0, len(pcm), 512):  # the VAD's windows
        lv.add(pcm[i : i + 512])
    done = measure(pcm, type("Ev", (), {"speech_duration": 1.7})())
    assert abs(lv.level_db() - done["level_db"]) < 0.01, (lv.level_db(), done)
    assert Level().level_db() is None


def cached_models():
    """The Hugging Face repos in its cache here, by id: what a call would
    otherwise fetch (#2281)."""
    try:
        from huggingface_hub import scan_cache_dir

        return {r.repo_id for r in scan_cache_dir().repos}
    except Exception:  # no cache yet: none
        return set()


async def warm():
    """`transcriber.py warm` (#2281): what a call's first minute would
    otherwise fetch and load, done ahead by the daemon as it starts. `uv`
    has built the packages by the time this runs; then Whisper, the VAD,
    the turn model and Kokoro come from Hugging Face if they aren't in
    its cache (a clean-up of `~/.cache` takes them too), and each is
    loaded once. Its last line says what it had to fetch: the daemon logs
    it, so a cold join is explained in one line."""
    t0 = time.monotonic()
    had = cached_models()  # before `Stt`: faster-whisper fetches as it's made
    stt = Stt("auto")
    speaker, why = talking.speaker_why("auto", None)
    wanted = [
        f"mlx-community/whisper-{WHISPER}-mlx" if stt.model is None else f"Systran/faster-whisper-{WHISPER}",
        "livekit/turn-detector",
    ]
    if isinstance(speaker, talking.KokoroSpeaker):
        wanted.append(talking.KOKORO_REPO)
    await stt.run(stt.warm)
    log(f"warm: whisper in {time.monotonic() - t0:.1f} s")
    silero.VAD.load(min_silence_duration=talking.VAD_SILENCE_S)
    await talking.Eou().load()
    ready = getattr(speaker, "ready", None)
    if ready:
        why = await ready()
    if why:
        log(f"warm: no voice here: {why}")
    fetched = [m for m in wanted if m not in had]
    models = f"fetched {', '.join(fetched)}" if fetched else "every model was cached"
    log(f"warm: {models}; ready in {time.monotonic() - t0:.1f} s")


if __name__ == "__main__" and sys.argv[1:] == ["eou"]:
    talking._eou_tests()  # the turn model, with the worker's own packages (#2068)
elif __name__ == "__main__" and sys.argv[1:] == ["warm"]:
    daemon_lines()  # it says nothing: only that it went
    asyncio.run(warm())
elif __name__ == "__main__":
    try:
        asyncio.run(main())
    except Exception as e:
        say({"type": "error", "error": repr(e)})
        raise
