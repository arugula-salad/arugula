#!/usr/bin/env python3
"""A tiny ACP agent server for tests: newline-delimited JSON-RPC on stdio,
scripted by the prompt text. Like claude-agent-acp it exits when stdin
closes. Sessions are kept in $FAKE_ACP_DIR so session/load and
session/resume work from a new process.

Prompts:
  hello          a reply, a usage_update (cost grows by 0.01 per turn)
  run CMD        a tool call that asks permission, then "prints" its output
  plain CMD      run, but 40 lines of plain text with no escape codes
  perm TOOL      a tool call named TOOL (an MCP tool, say) that asks
                 permission; the reply says "Allowed." or "Not allowed."
  readout PATH   a Read of PATH that asks permission, as Claude Code does
                 for a file outside its working directory (#1514)
  read PATH      a Read tool call with no command that fails (not a shell command)
  write NAME TEXT  writes TEXT to NAME in its session's folder, unasked
  work A B       thinks, makes a tool call, edits A in its session's folder
                 (git repo) and leaves it uncommitted, commits a new file B,
                 and says "done" (AR-1, #1475)
  slow           streams for ~10s unless cancelled
  slowly…        slow, with anything after it (a session's notes)
                 A mention ("Message from … : slowly", or its text quoted
                 as "slowly") is slow too (#611).
  remember WORD  remembers WORD; "recall" says it (across processes)
  crash          exits with code 3 mid-turn (a mention "…: crash", or its
                 text quoted as "crash", too, #613)
  env NAME       says NAME from its environment ("ENV NAME=value", or
                 "ENV NAME unset"), #379
  expired        fails the turn as claude-agent-acp does on a stale login:
                 authRequired (-32000), #379
  …auth-expired… a prompt (or a mention) with it in fails the turn so too,
                 Arugula #2365
  …no-credit…    a prompt (or a mention) with it in fails the turn as
                 claude-agent-acp does on a billing error: internalError
                 (-32603) with the API's words, Arugula #1822
  ask [one|two|preview]
                 AskUserQuestion as claude-agent-acp 0.81.2 sends it (S13):
                 a tool call, then elicitation/create with question_<n>
                 fields; the reply says what was answered. Three questions
                 by default; one with two options; two (a multi-select and
                 a single); one with previews. Stop withdraws it with
                 $/cancel_request.
  form           an MCP server's form (no toolCallId, enum + enumNames)
  signin         an MCP server's sign-in link; elicitation/complete follows
                 the accept
  codex ask      Codex's plan-mode question form
  meta           says the _meta its session was last opened or forked with
  servers        says the MCP servers its session got, ${VAR}s expanded from
                 its environment (as an agent that leaks what it was given
                 would)
  retitle TEXT   a session_info_update naming the session TEXT, as Claude
                 Code does when it has titled the conversation, #629
  stream N MS    N one-word chunks of a reply, MS milliseconds apart, as
                 Claude Code streams, #713
  bg SECS        a shell command run in the background, as Claude Code
                 reports one (#606): its task id in the tool's response, its
                 output in $FAKE_ACP_DIR/tasks/<id>.output, which ends with
                 "[exited with code 0]" SECS later; then the agent wakes as
                 for "wake"
  wake           as claude-agent-acp when a background task finishes after
                 the turn: a cycle of its own, outside any prompt, closed 2s
                 later by an autonomous-origin usage_update. A prompt that
                 comes during it is folded into it and never answered, as
                 claude-agent-acp does (#716). "wake-open" never closes.
  notified       as claude-agent-acp 0.85.0 after background shells (#1455):
                 two started, one stopped, the other's output read, then
                 the turn's result as a task notification's and no answer
                 to the prompt until it's cancelled. "notified-busy": that
                 result while a tool call runs, quiet for 6s, then the turn
                 ends as usual
  held           as claude-agent-acp while background subagents live: the
                 result's usage_update, then the prompt's answer held for 30s
                 (a cancel answers it at once)
  model          says the model set_config_option chose
  mode           says the permission mode session/set_mode chose (it knows
                 claude-agent-acp's: default, acceptEdits, plan, auto, and
                 bypassPermissions, which it offers a user that isn't root;
                 and codex-acp's: read-only, auto and full-access; its
                 tool calls still ask, as a bypass-immune one would)
  look           says what came with the prompt (M71): its images' types,
                 and any other text blocks (an image's path, to an agent
                 that takes no images); the prompt's blocks are in
                 $FAKE_ACP_DIR/prompt-<session>.json. Run with --images, it
                 says it takes images (promptCapabilities.image).
  mcp TOOL JSON  calls TOOL on the session's `arugula` MCP server (an http
                 one, as Arugula passes local agents, M16; or a stdio one,
                 as it passes agents in a VM, #59) with JSON as its
                 arguments, and says "MCP " and the result as JSON

Claude Code conversations (M33): a session/resume or session/load of a
session it doesn't have finds $CLAUDE_CONFIG_DIR/projects/*/<id>.jsonl, as
Claude Code would, and remembers the last "remember WORD" prompt in it.
session/fork copies a session to a new id (it isn't opened, as with
claude-agent-acp). With $FAKE_ACP_CLAUDE_SESSIONS set, the session it has
open is in $CLAUDE_CONFIG_DIR/sessions/<pid>.json, as Claude Code lists it.

Run with --no-resume, it doesn't offer session/resume, so a block reopens
its session with session/load. A method named on a line of
$FAKE_ACP_DIR/unanswered (read at each request) is never answered: it says
so on stderr and leaves the request waiting, as an agent that hangs would.
With $FAKE_ACP_DIR/load-slowly holding "N MS", a session/load first sends N
updates of a replay, MS milliseconds apart, as a long conversation's would.

Only clients that declare elicitation {form: {}, url: {}} get questions; the
others get "I don't have access to an AskUserQuestion tool" (S13).

MCP sign-ins, as claude-agent-acp 0.85.0 and Claude Code (Arugula #2392):
$FAKE_ACP_DIR/needs-auth (or fake-needs-auth in the session's cwd, which
wins) holds [{"name": N, "source": S}, ...], servers
configured outside the session (S "user", "claudeai") that need a sign-in
until signed in to ($FAKE_ACP_DIR/authed lists those). A session opened
with _meta.claudeCode.emitRawSDKMessages gets Claude Code's system/init at
the start of each turn, as a _claude/sdkMessage notification listing every
server's status. A session/new, resume or load whose mcpServers names one
of them that isn't signed in to sends its OAuth link (a URL elicitation
"Authenticate with MCP server N", elicitationId mcp-oauth-…); accepted, it
is signed in to and the elicitation completed.
The prompt "authenticate N" calls Claude Code's sign-in stub tool for N
(mcp__N__authenticate, N as its tools name it), as the agent does when it
needs a server that isn't signed in to (Arugula #2414).

Scripted (--demo FILE, #399's demo fleet): the prompt's text is only shown,
and each turn of the session plays the next list of steps in FILE
({"turns": [[step, ...], ...], "then": [step, ...]}; "then" once the turns
run out), read again at every prompt, so whoever drives it can add turns.
A step is one of:
  {"title": T}                          names the session T
  {"think": T}                          a thought
  {"say": T, "ms": MS}                  a reply, a word every MS ms
  {"tool": T, "kind": K, "ms": MS, "status": S}
                                        a tool call that takes MS ms, ending
                                        completed (or S)
  {"run": CMD, "output": OUT}           a shell command that asks permission
  {"question": Q}                       AskUserQuestion with one question
  {"busy": T, "kind": K, "secs": N}     a tool call running for N seconds
                                        (null: until the turn is cancelled)
  {"usage": TOKENS, "model": M}         an assistant entry with that many
                                        tokens of context in the session's
                                        transcript ($CLAUDE_CONFIG_DIR, as
                                        Claude Code keeps it, #397)
  {"compact": TRIGGER, "pre": N, "post": M}
                                        a compact_boundary entry there
  {"fail": MESSAGE}                     the turn fails with MESSAGE
  {"mcp": TOOL, "args": ARGS}           calls TOOL on the session's `arugula`
                                        MCP server, as a tool call (a chief
                                        of staff's post_thread, #2454)
"""

import json
import os
import re
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

DIR = os.environ.get("FAKE_ACP_DIR", "/tmp/fake-acp")
os.makedirs(DIR, exist_ok=True)

out_lock = threading.Lock()
next_id = [0]
waiting = {}  # our request id -> [event, answer]
cancelled = set()  # session ids with a cancel pending
asking = {}  # session id -> the elicitation request id it waits on
woken = set()  # session ids in a "wake" cycle, which swallows prompts (#716)
caps = {}  # the client's capabilities
WITHDRAWN = {"withdrawn": True}
# As claude-agent-acp names its models.
CONFIG_OPTIONS = [{"id": "model", "name": "Model", "type": "select", "currentValue": "default", "options": [
    {"value": "default", "name": "Default (recommended)"},
    {"value": "opus", "name": "Opus 5.5"},
    {"value": "haiku", "name": "Haiku 4.5"},
]}]


def log(*a):
    print("fake-acp:", *a, file=sys.stderr, flush=True)


def send(m):
    m["jsonrpc"] = "2.0"
    with out_lock:
        sys.stdout.write(json.dumps(m) + "\n")
        sys.stdout.flush()


def holding(sid):
    """Say we hold sid in $CLAUDE_CONFIG_DIR/sessions, as Claude Code does."""
    if not os.environ.get("FAKE_ACP_CLAUDE_SESSIONS"):
        return
    d = os.path.join(os.environ.get("CLAUDE_CONFIG_DIR", os.path.expanduser("~/.claude")), "sessions")
    me = os.getpid()
    start = open(f"/proc/{me}/stat").read().rsplit(")", 1)[1].split()[19]
    with open(os.path.join(d, f"{me}.json"), "w") as f:
        json.dump({"pid": me, "sessionId": sid, "procStart": start, "kind": "sdk",
                   "entrypoint": "sdk-ts", "status": "idle"}, f)


def path(sid):
    return os.path.join(DIR, sid + ".json")


def load(sid):
    try:
        with open(path(sid)) as f:
            return json.load(f)
    except OSError:
        return from_transcript(sid)


def from_transcript(sid):
    """A Claude Code transcript of this session, if there is one."""
    root = os.path.join(os.environ.get("CLAUDE_CONFIG_DIR", os.path.expanduser("~/.claude")), "projects")
    if not sid or not os.path.isdir(root):
        return None
    for d in os.listdir(root):
        p = os.path.join(root, d, f"{sid}.jsonl")
        if not os.path.isfile(p):
            continue
        s = {"updates": [], "imported": p}
        for line in open(p):
            try:
                o = json.loads(line)
            except ValueError:
                continue
            c = (o.get("message") or {}).get("content")
            if o.get("type") == "user" and isinstance(c, str) and c.startswith("remember "):
                s["memory"] = c[9:]
        return s
    return None


def save(sid, s):
    # Whole or not at all: a turn's thread saves as it goes, and the process
    # can end under it (stdin closed by a daemon's restart). A file it had
    # just truncated left the next agent's session/load unanswered, and the
    # block waiting for it for good (Arugula #1120).
    # Named so no test's listing of the directory (prompt-*, fake-*) sees it.
    tmp = os.path.join(DIR, f".saving-{sid}-{threading.get_ident()}")
    with open(tmp, "w") as f:
        json.dump(s, f)
    os.replace(tmp, path(sid))


def update(sid, s, u):
    s["updates"].append(u)
    save(sid, s)
    send({"method": "session/update", "params": {"sessionId": sid, "update": u}})


def ask(sid, tool_id, cmd, name="Bash"):
    """Ask permission; wait for the answer (forever, like the real one)."""
    rid = next_id[0]
    next_id[0] += 1
    ev = threading.Event()
    waiting[rid] = [ev, None]
    send({"id": rid, "method": "session/request_permission", "params": {
        "sessionId": sid,
        "toolCall": {"toolCallId": tool_id, "name": name, "title": cmd, "kind": "execute",
                     "status": "pending", "rawInput": {"command": cmd}},
        "options": [
            {"optionId": "allow-once", "name": "Yes", "kind": "allow_once"},
            {"optionId": "allow-with-updates", "name": "Yes, always", "kind": "allow_always"},
            {"optionId": "reject", "name": "No", "kind": "reject_once"},
        ]}})
    ev.wait()
    return waiting.pop(rid)[1]


COLOUR = {"question": "Which colour do you prefer?", "header": "Colour", "multiSelect": False, "options": [
    {"label": "Red", "description": "A warm, bold colour"}, {"label": "Blue", "description": "A cool, calming colour"}]}
FRUIT = {"question": "Which fruits do you like?", "header": "Fruit", "multiSelect": True, "options": [
    {"label": "Apple", "description": "Crisp and sweet"}, {"label": "Pear", "description": "Soft and juicy"},
    {"label": "Plum", "description": "Tart and sweet"}]}
PET = {"question": "Which pet do you prefer?", "header": "Pet", "multiSelect": False, "options": [
    {"label": "Cat", "description": "Independent"}, {"label": "Dog", "description": "Loyal"}]}
LAYOUT = {"question": "Which layout?", "header": "Layout", "multiSelect": False, "options": [
    {"label": "Sidebar", "description": "Navigation on the left side",
     "preview": "+------+--------------+\n| Nav  | Content Area |\n|      | goes here    |\n+------+--------------+"},
    {"label": "Top bar", "description": "Navigation across the top",
     "preview": "+---------------------+\n| Nav                 |\n+---------------------+\n| Content Area        |"}]}
# claude-agent-acp's permission modes, then codex-acp's.
CODEX_MODES = ("read-only", "workspace-write", "agent", "agent-full-access")
MODES = ("default", "acceptEdits", "plan", "auto", "bypassPermissions") + CODEX_MODES
# What session/new says it offers, as codex-acp does (Arugula #1584).
MODES_STATE = {"availableModes": [{"id": m, "name": m} for m in CODEX_MODES], "currentModeId": "agent"}
QUESTIONS = {"ask": [COLOUR, FRUIT, PET], "ask one": [COLOUR], "ask two": [FRUIT, PET], "ask preview": [LAYOUT]}


def schema_of(questions):
    """The form claude-agent-acp makes of AskUserQuestion's input."""
    props = {}
    for n, q in enumerate(questions):
        opts = []
        for o in q["options"]:
            opt = {"const": o["label"], "title": o["label"], "description": o.get("description", "")}
            if "preview" in o:
                opt["_meta"] = {"_claude/askUserQuestionOption": {"preview": o["preview"]}}
            opts.append(opt)
        field = {"type": "array", "title": q["header"], "items": {"anyOf": opts}} if q["multiSelect"] else \
            {"type": "string", "title": q["header"], "oneOf": opts}
        if len(questions) > 1:
            field["description"] = q["question"]
        props[f"question_{n}"] = field
        props[f"question_{n}_custom"] = {
            "type": "string", "title": "Other",
            "description": "Type your own answer to add to your selection above (optional)." if q["multiSelect"]
            else "Type your own answer, or add a note to the option you chose above (optional).",
            "_meta": {"_askUserQuestionCustomAnswer": {"questionId": f"question_{n}", "isCustomAnswer": True}}}
    return {"type": "object", "properties": props}


def answers_of(questions, content):
    answers, notes = {}, {}
    for n, q in enumerate(questions):
        pick = content.get(f"question_{n}")
        picks = [pick] if isinstance(pick, str) and pick else [x for x in (pick or []) if x] if isinstance(pick, list) else []
        custom = (content.get(f"question_{n}_custom") or "").strip()
        if q["multiSelect"]:
            items = picks + ([custom] if custom else [])
            if items:
                answers[q["question"]] = ", ".join(items)
        elif picks:
            answers[q["question"]] = picks[0]
            if custom:
                notes[q["question"]] = {"notes": custom}
        elif custom:
            answers[q["question"]] = custom
    return answers, notes


def elicit(sid, params):
    """Send elicitation/create; wait for the answer (or a withdrawal)."""
    rid = next_id[0]
    next_id[0] += 1
    ev = threading.Event()
    waiting[rid] = [ev, None]
    asking[sid] = rid
    send({"id": rid, "method": "elicitation/create", "params": {"sessionId": sid, **params}})
    ev.wait()
    asking.pop(sid, None)
    return waiting.pop(rid)[1]


def ask_user(sid, s, n, questions, msg):
    """AskUserQuestion. Returns the stop reason."""
    tid = f"toolu_{n}"
    meta = {"claudeCode": {"toolName": "AskUserQuestion"}}
    update(sid, s, {"_meta": meta, "toolCallId": tid, "sessionUpdate": "tool_call", "name": "AskUserQuestion",
                    "rawInput": {}, "status": "pending", "title": "Asking for your input", "kind": "other",
                    "content": []})
    update(sid, s, {"_meta": meta, "toolCallId": tid, "sessionUpdate": "tool_call_update",
                    "rawInput": {"questions": questions}, "title": "Asking for your input", "kind": "other",
                    "content": [{"type": "content", "content": {"type": "text", "text": q["question"]}}
                                for q in questions]})
    message = questions[0]["question"] if len(questions) == 1 else "Please answer the following questions."
    answer = elicit(sid, {"mode": "form", "toolCallId": tid, "message": message,
                          "requestedSchema": schema_of(questions)})
    if answer is WITHDRAWN:
        return "cancelled"
    if (answer or {}).get("action") == "accept":
        answers, notes = answers_of(questions, answer.get("content") or {})
        response = {"questions": questions, "answers": answers}
        if notes:
            response["annotations"] = notes
        update(sid, s, {"_meta": {"claudeCode": {"toolResponse": response, "toolName": "AskUserQuestion"}},
                        "toolCallId": tid, "sessionUpdate": "tool_call_update"})
        said = ", ".join(f'"{q}"="{a}"' + (f" notes: {notes[q]['notes']}" if q in notes else "")
                         for q, a in answers.items())
        text = f"The user answered: {said}."
        update(sid, s, {"_meta": meta, "toolCallId": tid, "sessionUpdate": "tool_call_update", "status": "completed",
                        "rawOutput": text, "content": [{"type": "content", "content": {"type": "text", "text": text}}]})
        msg("You answered: " + "; ".join(f"{q} {a}" + (f" ({notes[q]['notes']})" if q in notes else "")
                                         for q, a in answers.items()))
    elif (answer or {}).get("action") == "decline":
        text = "The user did not answer the questions."
        update(sid, s, {"_meta": meta, "toolCallId": tid, "sessionUpdate": "tool_call_update", "status": "completed",
                        "rawOutput": text, "content": [{"type": "content", "content": {"type": "text", "text": text}}]})
        msg("You didn't answer the question.")
    else:
        update(sid, s, {"_meta": meta, "toolCallId": tid, "sessionUpdate": "tool_call_update", "status": "failed",
                        "rawOutput": "Tool permission request failed: Error: Tool use aborted"})
        msg("I couldn't ask you.")
    return "end_turn"


def expand(v):
    """${VAR}s from our environment, as Claude Code expands them in its MCP
    config (M44, #128: Arugula passes Claude Code references)."""
    if isinstance(v, str):
        return re.sub(r"\$\{([A-Za-z_][A-Za-z0-9_]*)\}", lambda m: os.environ.get(m.group(1), m.group(0)), v)
    if isinstance(v, list):
        return [expand(x) for x in v]
    if isinstance(v, dict):
        return {k: expand(x) for k, x in v.items()}
    return v


def mcp_call(servers, tool, args):
    """A tool call over Streamable HTTP, as an MCP client: initialize (a
    2025-06-18 session), then tools/call; answers come as SSE."""
    srv = next((x for x in servers or [] if x.get("name") == "arugula"), None)
    if srv is None:
        return {"error": "no arugula server in this session"}
    srv = expand(srv)
    if srv.get("type") != "http":
        return mcp_call_stdio(srv, tool, args)
    base = {h["name"]: h["value"] for h in srv.get("headers", [])}
    base.update({"Content-Type": "application/json", "Accept": "application/json, text/event-stream"})

    def post(body, session=None):
        h = dict(base)
        if session:
            h.update({"Mcp-Session-Id": session, "MCP-Protocol-Version": "2025-06-18"})
        req = urllib.request.Request(srv["url"], data=json.dumps(body).encode(), headers=h, method="POST")
        try:
            r = urllib.request.urlopen(req, timeout=120)
        except urllib.error.HTTPError as e:
            return e.code, None, e.read().decode()
        text = r.read().decode()
        msgs = []
        if r.headers.get("Content-Type", "").startswith("text/event-stream"):
            for block in text.split("\n\n"):
                data = "".join(x[5:].lstrip() for x in block.split("\n") if x.startswith("data:"))
                if data:
                    msgs.append(json.loads(data))
        elif text:
            msgs.append(json.loads(text))
        return r.status, r.headers.get("Mcp-Session-Id"), msgs

    status, sid, msgs = post({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake-agent", "version": "1"}}})
    if status != 200:
        return {"error": f"HTTP {status}: {msgs}"}
    post({"jsonrpc": "2.0", "method": "notifications/initialized"}, sid)
    status, _, msgs = post({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                            "params": {"name": tool, "arguments": args}}, sid)
    if status != 200:
        return {"error": f"HTTP {status}: {msgs}"}
    for m in msgs:
        if m.get("id") == 2:
            return m.get("result") or m.get("error")
    return {"error": "no answer"}


def mcp_call_stdio(srv, tool, args):
    """The same over stdio: the server's command, newline-delimited."""
    env = dict(os.environ)
    env.update({e["name"]: e["value"] for e in srv.get("env", [])})
    p = subprocess.Popen([srv["command"], *srv.get("args", [])], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         env=env)

    def send(m):
        p.stdin.write((json.dumps(m) + "\n").encode())
        p.stdin.flush()

    def answer(i):
        for line in p.stdout:
            m = json.loads(line)
            if m.get("id") == i and "method" not in m:
                return m
        return {"error": "the server closed"}

    try:
        send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "fake-agent", "version": "1"}}})
        m = answer(1)
        if "result" not in m:
            return {"error": f"initialize: {m}"}
        send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        send({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": tool, "arguments": args}})
        m = answer(2)
        return m.get("result") or m.get("error")
    finally:
        p.kill()
        p.wait()


DEMO = sys.argv[sys.argv.index("--demo") + 1] if "--demo" in sys.argv else None


def transcript(sid, s, entry):
    """Append an entry to the session's transcript, where Claude Code keeps
    it: $CLAUDE_CONFIG_DIR/projects/<cwd with - for / and .>/<id>.jsonl."""
    cwd = s.get("cwd") or "/"
    root = os.environ.get("CLAUDE_CONFIG_DIR", os.path.expanduser("~/.claude"))
    d = os.path.join(root, "projects", re.sub(r"[/.]", "-", cwd))
    os.makedirs(d, exist_ok=True)
    s["entries"] = s.get("entries", 0) + 1
    base = {"uuid": f"{sid}-{s['entries']}", "parentUuid": None, "sessionId": sid, "cwd": cwd, "gitBranch": "main",
            "entrypoint": "sdk-ts", "version": "2.1.288", "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime()),
            "isSidechain": False}
    with open(os.path.join(d, f"{sid}.jsonl"), "a") as f:
        f.write(json.dumps({**base, **entry}) + "\n")


def demo_turn(mid, sid, s, n):
    """One turn of --demo's script. Returns the stop reason, or None when it
    answered the prompt itself (a failed turn)."""
    try:
        with open(DEMO) as f:
            script = json.load(f)
    except (OSError, ValueError):
        script = {}
    k = s.get("demo_turns", 0)
    s["demo_turns"] = k + 1
    turns = script.get("turns") or []
    steps = turns[k] if k < len(turns) else script.get("then") or [{"say": "Done."}]
    for i, st in enumerate(steps):
        if sid in cancelled:
            cancelled.discard(sid)
            return "cancelled"
        tid = f"tool{n}-{i}"
        if "title" in st:
            update(sid, s, {"sessionUpdate": "session_info_update", "title": st["title"]})
        elif "think" in st:
            update(sid, s, {"sessionUpdate": "agent_thought_chunk", "messageId": f"t{n}-{i}",
                            "content": {"type": "text", "text": st["think"]}})
        elif "say" in st:
            words = st["say"].split(" ")
            for j, w in enumerate(words):
                update(sid, s, {"sessionUpdate": "agent_message_chunk", "messageId": f"m{n}-{i}",
                                "content": {"type": "text", "text": w + (" " if j < len(words) - 1 else "")}})
                time.sleep(st.get("ms", 40) / 1000)
        elif "tool" in st:
            update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": st["tool"],
                            "kind": st.get("kind", "read"), "status": "in_progress"})
            time.sleep(st.get("ms", 300) / 1000)
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid,
                            "status": st.get("status", "completed")})
        elif "run" in st:
            cmd = st["run"]
            update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": cmd, "kind": "execute",
                            "status": "pending", "rawInput": {"command": cmd}})
            outcome = (ask(sid, tid, cmd) or {}).get("outcome", {})
            if outcome.get("outcome") == "cancelled":
                update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed"})
                return "cancelled"
            if outcome.get("outcome") == "selected" and outcome.get("optionId", "").startswith("allow"):
                update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed",
                                "rawOutput": st.get("output", "")})
            else:
                update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed",
                                "rawOutput": "User refused permission to run tool"})
        elif "question" in st:
            if ask_user(sid, s, f"{n}-{i}", [st["question"]], lambda t: None) == "cancelled":
                return "cancelled"
        elif "busy" in st:
            update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": st["busy"],
                            "kind": st.get("kind", "execute"), "status": "in_progress"})
            until = time.time() + st["secs"] if st.get("secs") is not None else None
            while until is None or time.time() < until:
                if sid in cancelled:
                    update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed"})
                    cancelled.discard(sid)
                    return "cancelled"
                time.sleep(0.2)
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed"})
        elif "usage" in st:
            tokens = st["usage"]
            transcript(sid, s, {"type": "assistant", "message": {
                "id": f"msg-{sid}-{n}-{i}", "role": "assistant", "model": st.get("model", "claude-opus-5-5"),
                "content": [{"type": "text", "text": "…"}],
                "usage": {"input_tokens": 3, "cache_read_input_tokens": max(tokens - 13, 0),
                          "cache_creation_input_tokens": 10, "output_tokens": 40}}})
        elif "compact" in st:
            transcript(sid, s, {"type": "system", "subtype": "compact_boundary", "content": "Conversation compacted",
                                "compactMetadata": {"trigger": st["compact"], "preTokens": st.get("pre"),
                                                    "postTokens": st.get("post")}})
        elif "mcp" in st:
            update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": f"mcp__arugula__{st['mcp']}",
                            "kind": "other", "status": "in_progress"})
            out = mcp_call(s.get("mcp"), st["mcp"], st.get("args", {}))
            failed = not isinstance(out, dict) or "error" in out or out.get("isError")
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid,
                            "status": "failed" if failed else "completed", "rawOutput": json.dumps(out)})
        elif "fail" in st:
            save(sid, s)
            send({"id": mid, "error": {"code": -32603, "message": st["fail"]}})
            return None
    return "end_turn"


def needs_auth(cwd=None):
    for p in ([os.path.join(cwd, "fake-needs-auth")] if cwd else []) + [os.path.join(DIR, "needs-auth")]:
        try:
            with open(p) as f:
                return json.load(f)
        except (OSError, ValueError):
            continue
    return []


def authed():
    try:
        with open(os.path.join(DIR, "authed")) as f:
            return set(f.read().split("\n")) - {""}
    except OSError:
        return set()


def mcp_init(sid, s):
    """Claude Code's system/init, forwarded as claude-agent-acp does when the
    session asked for it."""
    want = (((s or {}).get("meta") or {}).get("claudeCode") or {}).get("emitRawSDKMessages")
    if not want:
        return
    listed = needs_auth(s.get("cwd"))
    done, wanting = authed(), {n["name"] for n in listed}
    status = lambda name: "connected" if name in done or name not in wanting else "needs-auth"
    servers = [{"name": m["name"], "status": status(m["name"]), "source": "dynamic"} for m in (s.get("mcp") or [])]
    named = {m["name"] for m in servers}
    servers += [{"name": n["name"], "status": status(n["name"]), "source": n.get("source")}
                for n in listed if n["name"] not in named]
    send({"method": "_claude/sdkMessage", "params": {"sessionId": sid, "message": {
        "type": "system", "subtype": "init", "tools": ["Bash", "Read"] * 50, "mcp_servers": servers}}})


def mcp_oauth(sid, cwd, servers):
    """Each server the session was opened with that needs a sign-in: its
    link, then signed in once it's accepted."""
    if "url" not in (caps.get("elicitation") or {}):
        return
    done, wanting = authed(), {n["name"] for n in needs_auth(cwd)}
    for m in servers or []:
        name = m.get("name")
        if name not in wanting or name in done:
            continue
        eid = f"mcp-oauth-{name}-{int(time.time() * 1000)}"
        answer = elicit(sid, {"mode": "url", "message": f"Authenticate with MCP server {name}",
                              "url": f"https://example.com/oauth/{name}", "elicitationId": eid})
        if (answer or {}).get("action") == "accept":
            time.sleep(0.3)
            with open(os.path.join(DIR, "authed"), "a") as f:
                f.write(name + "\n")
            send({"method": "elicitation/complete", "params": {"elicitationId": eid}})


def prompt(mid, p):
    sid = p["sessionId"]
    s = load(sid)
    mcp_init(sid, s)
    blocks = p.get("prompt", [])
    with open(os.path.join(DIR, f"prompt-{sid}.json"), "w") as f:
        json.dump(blocks, f)
    text = "".join(c.get("text", "") for c in blocks)
    if sid in woken:
        # Folded into the cycle it woke for: its work goes on there, and
        # this prompt is never answered.
        send({"method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": f"Folded in: {text}"}}}})
        return
    update(sid, s, {"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": text}})
    n = len(s["updates"])
    if DEMO:
        stop = demo_turn(mid, sid, s, n)
        if stop is None:
            return
        s["cost"] = round(s.get("cost", 0) + 0.37, 4)
        # The window as claude-agent-acp reports a 1M model's (#444).
        update(sid, s, {"sessionUpdate": "usage_update", "used": 10, "size": 1000000,
                        "cost": {"amount": s["cost"], "currency": "USD"}})
        save(sid, s)
        send({"id": mid, "result": {"stopReason": stop, "usage": {"inputTokens": 1, "outputTokens": 2, "totalTokens": 3}}})
        return
    msg = lambda t: update(sid, s, {"sessionUpdate": "agent_message_chunk", "messageId": f"m{n}",
                                   "content": {"type": "text", "text": t}})
    stop = "end_turn"
    if text.startswith("look"):
        images = [c.get("mimeType") for c in blocks if c.get("type") == "image"]
        others = [c.get("text", "") for c in blocks[1:] if c.get("type") == "text"]
        msg(f"Saw {len(images)} image(s) {images}; text {others}")
    elif text.startswith("write "):
        # A file in its session's folder, without asking (an agent allowed
        # to edit), so a task has something to show (#400).
        parts = text.split(" ", 2)
        name, body = parts[1], parts[2] if len(parts) > 2 else ""
        with open(os.path.join(s.get("cwd") or ".", name), "w") as f:
            f.write(body + "\n")
        msg(f"Wrote {name}.")
    elif text.startswith("work "):
        a, b = text.split("\n")[0].split(" ")[1:3]
        cwd = s.get("cwd") or "."
        update(sid, s, {"sessionUpdate": "agent_thought_chunk", "messageId": f"t{n}",
                        "content": {"type": "text", "text": "pondering the edit"}})
        tid = f"tool{n}"
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": f"Edit {a}",
                        "kind": "edit", "status": "pending"})
        with open(os.path.join(cwd, a), "a") as f:
            f.write("edited\n")
        with open(os.path.join(cwd, b), "w") as f:
            f.write("new\n")
        subprocess.run(["git", "add", b], cwd=cwd, check=True)
        subprocess.run(["git", "commit", "-q", "-m", f"add {b}"], cwd=cwd, check=True)
        update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed"})
        msg("done")
    elif text.startswith("readout "):
        path = text[8:]
        tid = f"tool{n}"
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": f"Read {path}", "kind": "read",
                        "status": "pending", "rawInput": {"file_path": path}})
        answer = ask(sid, tid, f"Read {path}", "Read")
        outcome = (answer or {}).get("outcome", {})
        if outcome.get("outcome") == "selected" and outcome.get("optionId", "").startswith("allow"):
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed"})
            msg("Read it.")
        else:
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed",
                            "rawOutput": "User refused permission to run tool"})
            msg("Not allowed.")
    elif text.startswith("perm "):
        name = text[5:]
        tid = f"tool{n}"
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": name, "kind": "other",
                        "status": "pending", "rawInput": {}})
        answer = ask(sid, tid, name, name)
        outcome = (answer or {}).get("outcome", {})
        if outcome.get("outcome") == "selected" and outcome.get("optionId", "").startswith("allow"):
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed"})
            msg("Allowed.")
        else:
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed",
                            "rawOutput": "User refused permission to run tool"})
            msg("Not allowed.")
    elif text.startswith("run ") or text.startswith("plain "):
        plain = text.startswith("plain ")
        cmd = text.split(" ", 1)[1]
        tid = f"tool{n}"
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": "Terminal", "kind": "execute",
                        "status": "pending", "_meta": {"terminal_info": {"terminal_id": tid}}})
        update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "title": cmd,
                        "rawInput": {"command": cmd}})
        answer = ask(sid, tid, cmd)
        outcome = (answer or {}).get("outcome", {})
        if outcome.get("outcome") == "selected" and outcome.get("optionId", "").startswith("allow"):
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "in_progress"})
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid,
                            "_meta": {"terminal_output": {"terminal_id": tid,
                                                          "data": "".join(f"line {i}\n" for i in range(1, 41)) if plain else f"\x1b[32mran: {cmd}\x1b[0m\r\n"}}})
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed",
                            "_meta": {"terminal_exit": {"terminal_id": tid, "exit_code": 0}}})
            msg("Ran it.")
        elif outcome.get("outcome") == "cancelled":
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed"})
            stop = "cancelled"
        else:
            update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed",
                            "rawOutput": "User refused permission to run tool"})
            msg("Not allowed.")
    elif text.startswith("authenticate "):
        # Claude Code's sign-in stub for a server that needs one (Arugula #2414).
        tid = f"tool{n}"
        tool = f"mcp__{text[len('authenticate '):]}__authenticate"
        update(sid, s, {"_meta": {"claudeCode": {"toolName": tool}}, "sessionUpdate": "tool_call", "toolCallId": tid,
                        "title": tool, "kind": "other", "status": "pending"})
        update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "completed"})
        msg("It needs a sign-in.")
    elif text.startswith("read "):
        tid = f"tool{n}"
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tid, "title": f"Read {text[5:]}",
                        "kind": "read", "status": "pending"})
        update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tid, "status": "failed"})
        msg("Couldn't read it.")
    elif text == "slow" or text.startswith("slowly") or (
        text.startswith("Message from ") and (": slowly\n" in text or "quoted:\n```text\nslowly\n" in text)
    ):
        for i in range(50):
            if sid in cancelled:
                cancelled.discard(sid)
                stop = "cancelled"
                break
            msg(f"tick {i} ")
            time.sleep(0.2)
    elif text.startswith("remember "):
        s["memory"] = text[9:]
        msg("OK")
    elif text == "recall":
        msg(f"You said {s.get('memory', 'nothing')}.")
    elif text in QUESTIONS:
        if (caps.get("elicitation") or {}).get("form") is None:
            msg("I don't have access to an AskUserQuestion tool.")
        else:
            stop = ask_user(sid, s, n, QUESTIONS[text], msg)
    elif text == "form":
        answer = elicit(sid, {"mode": "form", "message": "Order details", "requestedSchema": {
            "type": "object", "properties": {
                "size": {"type": "string", "title": "Size", "enum": ["S", "M", "L"],
                         "enumNames": ["Small", "Medium", "Large"]},
                "qty": {"type": "integer", "title": "Quantity", "minimum": 1, "maximum": 9},
                "gift": {"type": "boolean", "title": "Gift wrap"}},
            "required": ["size"]}})
        if answer is WITHDRAWN:
            stop = "cancelled"
        else:
            msg(f"Order: {json.dumps(answer, sort_keys=True)}")
    elif text == "signin":
        eid = f"signin-{n}"
        answer = elicit(sid, {"mode": "url", "message": "Sign in to Fake", "url": "https://example.com/fake-signin",
                              "elicitationId": eid})
        if answer is WITHDRAWN:
            stop = "cancelled"
        elif (answer or {}).get("action") == "accept":
            time.sleep(0.5)
            send({"method": "elicitation/complete", "params": {"elicitationId": eid}})
            msg("Signed in.")
        else:
            msg("Not signed in.")
    elif text == "codex ask":
        answer = elicit(sid, {"mode": "form", "toolCallId": f"call_{n}", "message": "Codex needs your input to continue.",
                              "requestedSchema": {"type": "object", "properties": {
                                  "colour": {"title": "Which colour do you prefer, red or blue?", "description": "Colour",
                                             "_meta": {"codex": {"isOther": True, "isSecret": False}}, "type": "string",
                                             "oneOf": [{"const": "Red", "title": "Red", "description": "Choose red."},
                                                       {"const": "Blue", "title": "Blue", "description": "Choose blue."},
                                                       {"const": "None of the above", "title": "None of the above",
                                                        "description": "Provide a different answer in the note field."}]},
                                  "colour_note": {"type": "string", "title": "Additional answer or note",
                                                  "_meta": {"codex": {"questionId": "colour", "role": "user_note"}}}},
                                  "required": ["colour"]},
                              "_meta": {"codex": {"autoResolutionMs": None}}})
        if answer is WITHDRAWN:
            stop = "cancelled"
        else:
            msg(f"Codex got: {json.dumps(answer, sort_keys=True)}")
    elif text.startswith("mcp "):
        _, tool, *rest = text.split(" ", 2)
        args = json.loads(rest[0]) if rest else {}
        msg("MCP " + json.dumps(mcp_call(s.get("mcp"), tool, args)))
    elif text == "meta":
        msg("META " + json.dumps(s.get("meta"), sort_keys=True))
    elif text == "servers":
        msg("SERVERS " + json.dumps(expand(s.get("mcp")), sort_keys=True))
    elif text.startswith("retitle "):
        update(sid, s, {"sessionUpdate": "session_info_update", "title": text[len("retitle "):]})
    elif text.startswith("stream "):
        _, count, gap = text.split()
        for i in range(int(count)):
            msg(f"w{i} ")
            time.sleep(int(gap) / 1000)
    elif text == "model":
        msg(f"Model: {s.get('model', 'default')}")
    elif text == "mode":
        msg(f"Mode: {s.get('mode', 'default')}")
    elif text == "held":
        # As claude-agent-acp with a background subagent live: the turn's
        # report and its closing usage come, the answer to the prompt doesn't.
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": f"bg{n}", "title": "Monitor",
                        "kind": "other", "status": "in_progress"})
        msg("All done; the report is above.")
    elif text == "crash" or (
        text.startswith("Message from ") and (": crash\n" in text or "quoted:\n```text\ncrash\n" in text)
    ):
        msg("bye")
        os._exit(3)
    elif text.startswith("env "):
        name = text[4:]
        msg(f"ENV {name}={os.environ[name]}" if name in os.environ else f"ENV {name} unset")
    elif "no-credit" in text:
        save(sid, s)
        send({"id": mid, "error": {"code": -32603, "message": "Internal error: Credit balance is too low"}})
        return
    elif text == "expired" or "auth-expired" in text:
        msg("Failed to authenticate: OAuth session expired and could not be refreshed")
        save(sid, s)
        send({"id": mid, "error": {"code": -32000, "message": "Authentication required"}})
        return
    elif text.startswith("bg "):
        task = f"bg{n}"
        start_bg(sid, s, f"t{n}", task)
        msg("Waiting on the background task.")
    elif text == "notified":
        # #1455, as claude-agent-acp 0.85.0 did on 2026-11-25: two shells in
        # the background, one stopped, the other's output read. Its results
        # all came as a task notification's, never the prompt's own, and the
        # prompt was never answered: here until it's cancelled.
        first, second = start_bg(sid, s, f"t{n}a", f"bg{n}a"), start_bg(sid, s, f"t{n}b", f"bg{n}b")
        with open(first, "a") as f:
            f.write("\n[killed]\n")
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": f"s{n}", "title": "TaskStop", "kind": "other",
                        "status": "completed", "_meta": {"claudeCode": {"toolName": "TaskStop"}}})
        with open(second, "a") as f:
            f.write("done\n\n[exited with code 0]\n")
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": f"r{n}", "title": f"Read {second}",
                        "kind": "read", "status": "completed", "_meta": {"claudeCode": {"toolName": "Read"}}})
        msg("Both checks are done; the report is above.")
        notification(sid, s)
    elif text == "notified-busy":
        # ...and the same result while a tool call of the turn runs, quiet
        # for longer than the block's quiet period: the turn is busy.
        update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": f"q{n}", "title": "just test", "kind": "execute",
                        "status": "in_progress", "_meta": {"claudeCode": {"toolName": "Bash"}}})
        notification(sid, s)
        time.sleep(6)
        update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": f"q{n}", "status": "completed"})
        msg("The tests passed.")
    elif text.startswith("The finish step"):
        # A hosted session's finish step failed (M261): fix what it said,
        # if it's something this fake knows how to fix.
        if "FIXED is missing" in text:
            with open(os.path.join(s.get("cwd") or ".", "FIXED"), "w") as f:
                f.write("fixed\n")
            msg("Fixed it.")
        else:
            msg("I can't fix that.")
    else:
        msg("Hello! I am fake.")
    if stop != "cancelled" and text != "notified":
        s["cost"] = round(s.get("cost", 0) + 0.01, 4)
        update(sid, s, {"sessionUpdate": "usage_update", "used": 10, "size": 1000,
                        "cost": {"amount": s["cost"], "currency": "USD"}})
    save(sid, s)
    if text in ("held", "notified"):
        for _ in range(300 if text == "held" else 6000):
            if sid in cancelled:
                cancelled.discard(sid)
                stop = "cancelled"
                break
            time.sleep(0.1)
    send({"id": mid, "result": {"stopReason": stop, "usage": {"inputTokens": 1, "outputTokens": 2, "totalTokens": 3}}})
    if text.startswith("bg "):
        threading.Thread(target=background, args=(sid, s, n, float(text.split()[1]), task), daemon=True).start()
    if text in ("wake", "wake-open"):
        # As claude-agent-acp when a background task finishes after the turn:
        # output outside any prompt, closed by an autonomous-origin usage_update
        # ("wake-open" never closes).
        time.sleep(0.3)
        if text == "wake":
            woken.add(sid)
        send({"method": "session/update", "params": {"sessionId": sid, "update": {
            "sessionUpdate": "agent_message_chunk", "messageId": f"w{n}",
            "content": {"type": "text", "text": "The background task finished."}}}})
        if text == "wake":
            time.sleep(2)
            woken.discard(sid)
            send({"method": "session/update", "params": {"sessionId": sid, "update": {
                "sessionUpdate": "usage_update", "used": 12, "size": 1000,
                "cost": {"amount": s["cost"], "currency": "USD"},
                "_meta": {"_claude/origin": {"kind": "task-notification"}}}}})


def notification(sid, s):
    """A cycle's result as a task notification's, with its cost (#1455)."""
    s["cost"] = round(s.get("cost", 0) + 0.01, 4)
    update(sid, s, {"sessionUpdate": "usage_update", "used": 10, "size": 1000,
                    "cost": {"amount": s["cost"], "currency": "USD"},
                    "_meta": {"_claude/origin": {"kind": "task-notification", "producer": "session-task"}}})


def start_bg(sid, s, tc, task):
    """A shell command run in the background, as Claude Code reports one:
    its task id, then where its output goes. Its output file."""
    out = os.path.join(DIR, "tasks", f"{task}.output")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with open(out, "w") as f:
        f.write("started\n")
    meta = {"claudeCode": {"toolName": "Bash"}}
    update(sid, s, {"sessionUpdate": "tool_call", "toolCallId": tc, "title": "sleep", "kind": "execute",
                    "status": "pending", "rawInput": {"command": "sleep", "run_in_background": True}, "_meta": meta})
    update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tc, "_meta": {"claudeCode": {
        "toolName": "Bash", "toolResponse": {"backgroundTaskId": task, "stdout": "", "stderr": ""}}}})
    said = f"Command running in background with ID: {task}. Output is being written to: {out}. You will be notified when it completes."
    update(sid, s, {"sessionUpdate": "tool_call_update", "toolCallId": tc, "status": "completed", "_meta": meta,
                    "content": [{"type": "content", "content": {"type": "text", "text": said}}]})
    return out


def background(sid, s, n, secs, task):
    """A background task's end, as Claude Code writes it, then the agent
    waking for it."""
    time.sleep(secs)
    with open(os.path.join(DIR, "tasks", f"{task}.output"), "a") as f:
        f.write("done\n\n[exited with code 0]\n")
    time.sleep(0.3)
    send({"method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "agent_message_chunk", "messageId": f"w{n}",
        "content": {"type": "text", "text": "The background task finished."}}}})
    time.sleep(0.5)
    send({"method": "session/update", "params": {"sessionId": sid, "update": {
        "sessionUpdate": "usage_update", "used": 12, "size": 1000,
        "cost": {"amount": s["cost"] + 0.01, "currency": "USD"},
        "_meta": {"_claude/origin": {"kind": "task-notification"}}}}})


def handle(m):
    method, mid, p = m.get("method"), m.get("id"), m.get("params") or {}
    if method is None:
        if mid in waiting:
            waiting[mid][1] = m.get("result")
            waiting[mid][0].set()
        return
    try:
        with open(os.path.join(DIR, "unanswered")) as f:
            if method in f.read().split():
                log(f"not answering {method}")
                return
    except FileNotFoundError:
        pass
    if method == "initialize":
        caps.update(p.get("clientCapabilities") or {})
        agent_caps = {"mcpCapabilities": {"http": True}}
        if "--images" in sys.argv:
            agent_caps["promptCapabilities"] = {"image": True}
        session_caps = {"fork": {}} if "--no-resume" in sys.argv else {"resume": {}, "fork": {}}
        agent_caps.update({"loadSession": True, "sessionCapabilities": session_caps})
        send({"id": mid, "result": {"protocolVersion": 1, "agentCapabilities": agent_caps,
            "agentInfo": {"name": os.environ.get("FAKE_ACP_NAME", "fake-acp"), "version": "1"}, "authMethods": []}})
    elif method == "session/new":
        sid = f"fake-{os.getpid()}-{int(time.time() * 1000)}"
        save(sid, {"updates": [], "cwd": p.get("cwd"), "mcp": p.get("mcpServers"), "meta": p.get("_meta")})
        with open(os.path.join(DIR, f"mcp-{sid}.json"), "w") as f:
            json.dump(p.get("mcpServers"), f)
        send({"id": mid, "result": {"sessionId": sid, "modes": MODES_STATE}})
        threading.Thread(target=mcp_oauth, args=(sid, p.get("cwd"), p.get("mcpServers")), daemon=True).start()
    elif method in ("session/load", "session/resume"):
        s = load(p.get("sessionId", ""))
        if s is None:
            send({"id": mid, "error": {"code": -32002, "message": "no such session"}})
            return
        s["mcp"] = p.get("mcpServers")
        if "_meta" in p:
            s["meta"] = p["_meta"]
        save(p["sessionId"], s)
        holding(p["sessionId"])
        if method == "session/load":
            try:
                with open(os.path.join(DIR, "load-slowly")) as f:
                    n, ms = (int(x) for x in f.read().split())
            except FileNotFoundError:
                n, ms = 0, 0
            for i in range(n):
                send({"method": "session/update", "params": {"sessionId": p["sessionId"], "update": {
                    "sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": f"replaying {i}"}}}})
                time.sleep(ms / 1000)
            for u in s["updates"]:
                send({"method": "session/update", "params": {"sessionId": p["sessionId"], "update": u}})
        send({"id": mid, "result": {"configOptions": CONFIG_OPTIONS, "modes": MODES_STATE}})
        threading.Thread(target=mcp_oauth, args=(p["sessionId"], p.get("cwd"), p.get("mcpServers")), daemon=True).start()
    elif method == "session/fork":
        s = load(p.get("sessionId", ""))
        if s is None:
            send({"id": mid, "error": {"code": -32002, "message": "no such session"}})
            return
        sid = f"fork-{os.getpid()}-{int(time.time() * 1000)}"
        s = dict(s, forked_from=p["sessionId"], meta=p.get("_meta"))
        save(sid, s)
        send({"id": mid, "result": {"sessionId": sid}})
    elif method == "session/set_config_option":
        s = load(p.get("sessionId", ""))
        if s is not None and p.get("configId") == "model":
            s["model"] = p.get("value")
            save(p["sessionId"], s)
        # As claude-agent-acp answers: the options, on the one chosen.
        now = [dict(o, currentValue=s.get("model", o["currentValue"])) if s is not None and o["id"] == "model" else o
               for o in CONFIG_OPTIONS]
        send({"id": mid, "result": {"configOptions": now}})
    elif method == "session/set_mode":
        s = load(p.get("sessionId", ""))
        if s is None or p.get("modeId") not in MODES:
            send({"id": mid, "error": {"code": -32602, "message": "Invalid Mode"}})
            return
        s["mode"] = p["modeId"]
        save(p["sessionId"], s)
        send({"id": mid, "result": {}})
    elif method == "session/prompt":
        threading.Thread(target=prompt, args=(mid, p), daemon=True).start()
    elif method == "session/cancel":
        sid = p.get("sessionId")
        rid = asking.get(sid)
        if rid is not None and rid in waiting:
            # As claude-agent-acp does: withdraw our own open request; a late
            # answer to it is ignored.
            send({"method": "$/cancel_request", "params": {"requestId": rid}})
            waiting[rid][1] = WITHDRAWN
            waiting[rid][0].set()
        else:
            cancelled.add(sid)
    elif mid is not None:
        send({"id": mid, "error": {"code": -32601, "message": f"no {method}"}})


log("started", os.getpid())
for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        handle(json.loads(line))
    except Exception as e:  # noqa: BLE001
        log("error", e)
log("stdin closed; exiting")
