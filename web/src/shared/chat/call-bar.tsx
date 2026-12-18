// A thread's call on the page (Arugula #1921): the 📞 in a room's head that
// starts or joins its call, and the call bar under it: who's in it and who's
// talking, mute, leave, "Transcribed", and on joining a banner saying so.
// A disconnect says why, with Rejoin, and so does a microphone that can't
// open (Arugula #2041); a browser holding the sound back gets
// a button to play it. Away from the call's room, the bar is a dock on the
// page (`CallDock`), so the call is never on without a way to leave it.
// Its readers not on it see it too (Arugula #2216): a 📞 and a count on
// the room's row (`CallLiveMark`), and under its head who's on it, with
// Join (`CallLive`).
// A transcribed call (Arugula #1922) shows its live transcript under the
// bar, and anyone in it can pause and resume it for everyone.
// A character's owner adds it to the call ("Add Chief", Arugula #2002);
// anyone on the call removes it from its face's menu, and holds "Hold to
// ask" to speak to it without its name. Anyone turns its voice off for
// themselves (Arugula #2066) and reads its lines instead.
// On the call from another device too, the newest one speaks: this one
// says so, with "Use this device" to take the microphone back (Arugula
// #2153).
// A phone that stopped your microphone (its screen locked, Arugula #2222)
// says so, with Resume; the others' bars say whose paused.
// A guided session on the call (Arugula #2241) shows under its line, with
// "Guided session…" in its actions to start one (./guided-pane).
// A character asked on says "Chief is joining…" until its talker is on,
// then why if it's slow, on which machine when it says (Arugula #2303),
// and while it reads its notes (Arugula #2285).
// The dock sits in a corner (Arugula #2385): dragged by its line, mouse or
// touch, it snaps to the nearest one, and its ⋯ moves it by key; each
// account's corner is kept in this browser. Top right at first, under
// the bar: every composer (a room's, the thread's beside it, the agent
// panel's) is at the foot of its column.
// The call itself is ./call's.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { ChatRoomCall, Inbox } from "../proto.gen";
import { usePlatformApi } from "../platform-api";
import { Avatar } from "../kit/avatar";
import { Button } from "../kit/button";
import { control } from "../controls";
import { openMicSettings } from "../desktop";
import { useBinding } from "../keys";
import { useSubscribe } from "../ui/hooks";
import { ChevronIcon, MicIcon, MoreIcon, PhoneIcon, PhoneOffIcon } from "../ui/icons";
import { openMenu } from "../ui/menu";
import "./threads.css";
import {
  addCallCharacter,
  currentCall,
  joinCall,
  leaveCall,
  rejoinCall,
  removeCallCharacter,
  seeCallBanner,
  setAsking,
  setCallMuted,
  setCallVoices,
  setTranscriptPaused,
  startCallAudio,
  subscribeCall,
  type CallPerson,
  type CallState,
} from "./call";
import { type CallCharacterRow, JOIN_SLOW_MS, addControl, joiningWords, onCall, onCallWho, othersPausedWords, waitingCard } from "./call-people.ts";
import { CallGuided, GuidedStartButton } from "./guided-pane";

/** Rooms whose bar is on screen now: the dock shows only for a call whose
 * room isn't. */
const shown = new Map<string, number>();
const shownListeners = new Set<() => void>();
const showing = (room: string, by: number) => {
  shown.set(room, (shown.get(room) ?? 0) + by);
  if (!shown.get(room)) shown.delete(room);
  for (const fn of shownListeners) fn();
};

const useCall = () => {
  useSubscribe(subscribeCall);
  return currentCall();
};

/** Whether this page is in `room`'s call (joining, on or just dropped): a
 * host draws `CallBar` under its head only then. */
export function useInCall(room: string | undefined): boolean {
  const call = useCall();
  return !!room && call?.room === room;
}

/** The room head's 📞: starts or joins `room`'s call; `now` is who control
 * says is in it now (Arugula #2016), people and characters, counted and
 * named (its title) before you join. In it, says so. Chat's binds `p` (`chat.call`); a head
 * elsewhere (an issue's, a board's, the agent panel's) has no key of its
 * own (`keyed`), and its look is its head's (`class`). */
export function CallButton({ room, now, keyed = true, class: cls = "bar-btn sq" }: { room: string; now: ChatRoomCall; keyed?: boolean; class?: string }) {
  const call = useCall();
  const on = now.people.length + (now.characters?.length ?? 0);
  const here = call?.room === room && call.phase !== "ended";
  useBinding(keyed ? { ...control("chat.call"), run: () => void joinCall(room) } : null, [room, keyed]);
  const label = here ? "In the call" : on ? `Join the call (${on} in it)` : "Start a call";
  const names = here ? [] : (now.names ?? []).filter(Boolean);
  const title = `${label}${names.length ? `: ${names.join(", ")}` : ""}${keyed ? " (p)" : ""}`;
  return (
    <button
      type="button"
      class={`chat-call-start ${cls}${here ? " on" : ""}`}
      title={title}
      aria-label={label}
      aria-pressed={here}
      aria-keyshortcuts={keyed ? "p" : undefined}
      data-call-start={room}
      data-call-on={on}
      onClick={() => void joinCall(room)}
    >
      <PhoneIcon size="md" />
      {!here && on > 0 && <span class="chat-call-count">{on}</span>}
    </button>
  );
}

/** How many are on a room's call now, as control says (Arugula #2016). */
export const callOn = (now: ChatRoomCall | undefined): number => onCallWho(now).on;

/** A room's call on its row in a list (Arugula #2216): a 📞 and how many
 * are on it, while anyone is; its title says who. */
export function CallLiveMark({ now }: { now: ChatRoomCall | undefined }) {
  const { on, who } = onCallWho(now);
  if (!on) return null;
  return (
    <span class="chat-call-live" title={`On a call: ${who}`} aria-label={`On a call: ${who}`} data-call-live={on}>
      <PhoneIcon size="xs" />
      {on}
    </span>
  );
}

/** Under a room's head while others are on its call and you aren't
 * (Arugula #2216): who's on it, their faces, and Join. In it, the host's
 * `CallBar` shows instead. `keyed`: the head's 📞 binds `p`, so Join shows
 * it. */
export function CallLive({ room, now, keyed = false }: { room: string; now: ChatRoomCall | undefined; keyed?: boolean }) {
  const call = useCall();
  const { on, who } = onCallWho(now);
  if (!now || !on || call?.room === room) return null;
  const names = now.names ?? [];
  const faces = [
    ...now.people.map((id, i) => ({ id, name: names[i] || "Someone", agent: false })),
    ...(now.characters ?? []).map((id, i) => ({ id, name: names[now.people.length + i] || "A character", agent: true })),
  ].slice(0, 5);
  return (
    <div class="chat-call chat-call-live-bar" data-call-live-bar={room}>
      <div class="chat-call-line">
        <span class="chat-call-state">
          <PhoneIcon size="sm" /> On a call
        </span>
        <ul class="chat-call-people" aria-hidden="true">
          {faces.map((f) => (
            <li key={f.id} class="chat-call-person" title={f.name}>
              <Avatar name={f.name} id={f.id} agent={f.agent} />
            </li>
          ))}
        </ul>
        <span class="chat-call-talking" data-call-live-who>
          {who}
        </span>
        <span class="chat-call-actions">
          <Button kind="primary" keys={keyed ? "p" : undefined} data-call-join={room} onClick={() => void joinCall(room)}>
            Join
          </Button>
        </span>
      </div>
    </div>
  );
}

/** The call bar, under `room`'s head, while you're in its call. */
export function CallBar({ room }: { room: string }) {
  const call = useCall();
  useEffect(() => {
    showing(room, 1);
    return () => showing(room, -1);
  }, [room]);
  if (!call || call.room !== room) return null;
  return <CallStrip call={call} />;
}

/** A corner of the page the dock sits in (Arugula #2385). */
export type Corner = "top-left" | "top-right" | "bottom-left" | "bottom-right";
const CORNERS: [Corner, string][] = [
  ["top-left", "Top left"],
  ["top-right", "Top right"],
  ["bottom-left", "Bottom left"],
  ["bottom-right", "Bottom right"],
];
const FIRST_CORNER: Corner = "top-right";
/** How far a press moves before it's a drag, not a click. */
const DRAG_PX = 5;

const cornerKey = (me: string) => (me ? `arugula.call.dock:${me}` : "arugula.call.dock");

function keptCorner(key: string): Corner {
  try {
    const v = localStorage.getItem(key);
    return CORNERS.some(([c]) => c === v) ? (v as Corner) : FIRST_CORNER;
  } catch {
    return FIRST_CORNER;
  }
}

function keepCorner(key: string, c: Corner) {
  try {
    localStorage.setItem(key, c);
  } catch {
    // private window: it lasts for this page only
  }
}

/** The foot of the page's bars (the top with chat's search, a phone's
 * views): where a top corner starts. */
const underBars = () => Math.round(Math.max(0, ...[...document.querySelectorAll("[data-top], .platform-bar")].map((b) => b.getBoundingClientRect()).filter((r) => r.height > 0 && r.top < innerHeight / 2).map((r) => r.bottom)));

/** The corner nearest the dock's middle, dropped at `box`. */
const nearest = (box: DOMRect): Corner => {
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  return `${y < innerHeight / 2 ? "top" : "bottom"}-${x < innerWidth / 2 ? "left" : "right"}`;
};

/** The call bar on the page while the call's room isn't on screen. */
export function CallDock({ open }: { open?: (room: string) => void }) {
  const call = useCall();
  const api = usePlatformApi();
  useSubscribe((fn) => {
    shownListeners.add(fn);
    return () => void shownListeners.delete(fn);
  });
  const me = api.inbox?.me() ?? call?.people.find((p) => p.me)?.account ?? "";
  const key = cornerKey(me);
  const [corner, setCorner] = useState<Corner>(() => keptCorner(key));
  useEffect(() => setCorner(keptCorner(key)), [key]);
  const [top, setTop] = useState(0);
  const [at, setAt] = useState<{ x: number; y: number } | null>(null);
  const dragged = useRef(false);
  const docked = !!call && !shown.has(call.room);
  useLayoutEffect(() => {
    if (!docked) return;
    const measure = () => setTop(underBars());
    measure();
    addEventListener("resize", measure);
    return () => removeEventListener("resize", measure);
  }, [docked]);
  if (!call || !docked) return null;
  const move = (c: Corner) => {
    setCorner(c);
    keepCorner(key, c);
  };
  const [v, h] = corner.split("-");
  const style = at
    ? { left: `${at.x}px`, top: `${at.y}px` }
    : { [v]: v === "top" ? `calc(${top}px + var(--gap))` : "var(--gap)", [h]: "var(--gap)", maxHeight: `calc(100dvh - ${top}px - 2 * var(--gap))`, overflowY: "auto" };
  return (
    <div
      class="chat-call-dock"
      data-call-dock={call.room}
      data-call-dock-corner={corner}
      data-call-dock-dragging={at ? "" : undefined}
      style={style}
      // Pressed on its line (not a control in it, but "On the call"), the
      // dock follows the pointer; let go, it snaps to the nearest corner.
      onPointerDown={(e) => {
        const t = e.target as Element;
        if (e.button !== 0 || !t.closest(".chat-call-dock > .chat-call > .chat-call-line") || t.closest("button:not([data-call-open]), a, input")) return;
        // The page's, not the dock's: a mouse soon leaves it, and capturing
        // it would take "On the call"'s click.
        const el = e.currentTarget;
        const box = el.getBoundingClientRect();
        const [x, y, dx, dy, id] = [e.clientX, e.clientY, e.clientX - box.left, e.clientY - box.top, e.pointerId];
        let moved = false;
        const follow = (m: PointerEvent) => {
          if (m.pointerId !== id || (!moved && Math.hypot(m.clientX - x, m.clientY - y) < DRAG_PX)) return;
          moved = true;
          setAt({ x: m.clientX - dx, y: m.clientY - dy });
        };
        const end = (u: PointerEvent) => {
          if (u.pointerId !== id) return;
          removeEventListener("pointermove", follow);
          removeEventListener("pointerup", end);
          removeEventListener("pointercancel", end);
          if (moved && u.type === "pointerup") {
            dragged.current = true;
            move(nearest(el.getBoundingClientRect()));
          }
          setAt(null);
        };
        addEventListener("pointermove", follow);
        addEventListener("pointerup", end);
        addEventListener("pointercancel", end);
      }}
      // A drag that ends on "On the call" doesn't open the room too.
      onClickCapture={(e) => {
        if (!dragged.current) return;
        dragged.current = false;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      <CallStrip call={call} open={open} corner={{ at: corner, move }} />
    </div>
  );
}

/** The dock's ⋯ (Arugula #2385): moves it to another corner, by key. */
function DockMenu({ corner }: { corner: { at: Corner; move: (c: Corner) => void } }) {
  return (
    <Button
      aria-haspopup="menu"
      aria-label="Move the call"
      title="Move the call to another corner"
      data-call-dock-menu
      onClick={(e) => {
        const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
        openMenu(
          { clientX: at.right, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() },
          [
            { header: "Move the call" },
            ...CORNERS.map(([c, label]) => ({ label, current: c === corner.at, run: () => corner.move(c), attrs: { "data-call-dock-to": c } })),
          ],
          { from: e.currentTarget as HTMLElement, end: true, label: "Move the call" },
        );
      }}
    >
      <MoreIcon />
    </Button>
  );
}

const PHASE: Record<CallState["phase"], string> = {
  joining: "Joining the call…",
  on: "On the call",
  reconnecting: "Reconnecting…",
  ended: "Disconnected",
};

function CallStrip({ call, open, corner }: { call: CallState; open?: (room: string) => void; corner?: { at: Corner; move: (c: Corner) => void } }) {
  const on = call.phase === "on" || call.phase === "reconnecting";
  useBinding(on ? { ...control("chat.call-mute"), run: () => void setCallMuted(!call.muted) } : null, [on, call.muted]);
  useBinding(call.phase !== "ended" ? { ...control("chat.call-leave"), run: () => void leaveCall() } : null, [call.phase]);
  const talking = call.people.filter((p) => p.speaking);
  const othersPaused = othersPausedWords(call.people);
  const character = onCall(call.characters);
  const [failed, setFailed] = useState("");
  const act = (run: () => Promise<void>) => {
    setFailed("");
    run().catch((e: Error) => setFailed(e.message));
  };
  if (call.phase === "ended")
    return (
      <div class="chat-call is-ended" role="alert" data-call={call.room} data-call-phase="ended">
        <span class="chat-call-state">
          <PhoneOffIcon size="md" />
          <strong>Disconnected.</strong> <span data-call-ended>{call.ended}</span>
        </span>
        <span class="chat-call-actions">
          <Button kind="primary" data-call-rejoin onClick={() => void rejoinCall()}>
            Rejoin
          </Button>
          <Button data-call-dismiss onClick={() => void leaveCall()}>
            Close
          </Button>
        </span>
      </div>
    );
  return (
    <div class="chat-call" role="region" aria-label="Call" data-call={call.room} data-call-phase={call.phase}>
      {on && !call.bannerSeen && call.transcribed && (
        <p class="chat-call-banner" role="status" data-call-banner>
          <span>This call is transcribed: what everyone says is written into this thread.</span>
          <Button data-call-banner-ok onClick={seeCallBanner}>
            OK
          </Button>
        </p>
      )}
      {call.blocked && (
        <p class="chat-call-banner" role="alert" data-call-blocked>
          <span>Your browser is holding back the call's sound.</span>
          <Button kind="primary" data-call-play onClick={() => void startCallAudio()}>
            Hear the call
          </Button>
        </p>
      )}
      {/* Docked, the line is the grip: a touch on it drags, not scrolls. */}
      <div class="chat-call-line" style={corner ? { touchAction: "none" } : undefined}>
        <span class="chat-call-state" aria-live="polite">
          <PhoneIcon size="sm" />
          {open ? (
            <button type="button" class="chat-call-room" data-call-open onClick={() => open(call.room)}>
              {PHASE[call.phase]}
            </button>
          ) : (
            PHASE[call.phase]
          )}
          {on && <CharacterJoining call={call} />}
          {call.transcriber?.pausedBy ? (
            <span class="chat-call-transcribed m-meta" title="Nothing said now is written into the thread" data-call-paused={call.transcriber.pausedBy}>
              ⏸ Transcript paused by {call.transcriber.pausedBy}
            </span>
          ) : null}
          {call.transcriber?.pausedBy && character ? (
            <span class="chat-call-transcribed m-meta" data-call-unheard={character.key}>
              {character.name} can't hear you while paused
            </span>
          ) : null}
          {call.transcriber?.pausedBy ? null : (
            call.transcribed && (
              <span class="chat-call-transcribed m-meta" title="What's said on this call is written into the thread" data-call-transcribed>
                ● Transcribed
              </span>
            )
          )}
        </span>
        <ul class="chat-call-people" aria-label="In the call" data-call-people={call.people.length}>
          {call.people.map((p) => (
            <CallFace key={p.account} p={p} remove={p.agent && on ? () => act(() => removeCallCharacter(p.account)) : undefined} />
          ))}
        </ul>
        <span class="chat-call-talking m-meta" aria-live="polite" data-call-talking={talking.map((p) => p.account).join(" ")}>
          {talking.length ? `${talking.map((p) => (p.me ? "You" : p.name)).join(", ")} talking` : ""}
        </span>
        <span class="chat-call-actions">
          {corner && <DockMenu corner={corner} />}
          {on && <GuidedStartButton room={call.room} act={act} />}
          {on && <AddCharacter call={call} act={act} />}
          {on && character && call.transcriber && !call.transcriber.pausedBy && (
            <Button
              kind={call.asking ? "primary" : "plain"}
              aria-pressed={call.asking}
              title={`While you hold it, what you say is for ${character.name}`}
              data-call-ask={call.asking ? "held" : "up"}
              onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), void setAsking(true))}
              onPointerUp={() => void setAsking(false)}
              onPointerLeave={() => call.asking && void setAsking(false)}
              onKeyDown={(e) => (e.key === " " || e.key === "Enter") && !e.repeat && (e.preventDefault(), void setAsking(true))}
              onKeyUp={(e) => (e.key === " " || e.key === "Enter") && (e.preventDefault(), void setAsking(false))}
              onBlur={() => call.asking && void setAsking(false)}
            >
              {/* Held, it's lit and says so (Arugula #2054); the pointer's
                  capture keeps it held as its label changes width. */}
              {call.asking ? "Listening…" : `Hold to ask ${character.name}`}
            </Button>
          )}
          {on && character && (
            <Button
              aria-pressed={!call.voices}
              title={call.voices ? `Stop hearing ${character.name}, for you only: its replies still show as text` : `Hear ${character.name} again`}
              data-call-voices={call.voices ? "on" : "off"}
              onClick={() => setCallVoices(!call.voices)}
            >
              {`${character.name}'s voice: ${call.voices ? "On" : "Off"}`}
            </Button>
          )}
          {on && call.transcriber && (
            <Button
              aria-pressed={!!call.transcriber.pausedBy}
              title={call.transcriber.pausedBy ? "Write what's said into the thread again" : "Stop writing what's said into the thread, for everyone"}
              data-call-pause={call.transcriber.pausedBy ? "paused" : "on"}
              onClick={() => void setTranscriptPaused(!call.transcriber?.pausedBy)}
            >
              {call.transcriber.pausedBy ? "Resume transcript" : "Pause transcript"}
            </Button>
          )}
          {!(on && call.elsewhere) && (
            <Button
              keys="u"
              aria-pressed={call.muted}
              disabled={!on}
              title={call.noMic ? `${call.noMic} You're listening.` : call.muted ? "Unmute" : "Mute"}
              data-call-mute={call.muted ? "muted" : "on"}
              onClick={() => void setCallMuted(!call.muted)}
            >
              <MicIcon off={call.muted} />
              {call.muted ? "Unmute" : "Mute"}
            </Button>
          )}
          <Button kind="danger" data-call-leave onClick={() => void leaveCall()}>
            <PhoneOffIcon />
            Leave
          </Button>
        </span>
      </div>
      {on && call.elsewhere && (
        <p class="chat-call-banner" role="status" data-call-elsewhere>
          <span>{(call.people.find((p) => p.me)?.joins ?? 1) > 1 ? "You're on the call on another device" : "Your other device left the call"}: your microphone is off here. You can still hear the call.</span>
          <Button kind="primary" data-call-use-here onClick={() => void setCallMuted(false)}>
            <MicIcon />
            Use this device
          </Button>
        </p>
      )}
      {on && call.micPaused && (
        <p class="chat-call-banner" role="alert" data-call-mic-paused>
          <span>{call.micPaused} The others see you muted; you can still hear the call.</span>
          <Button kind="primary" data-call-resume onClick={() => void setCallMuted(false)}>
            <MicIcon />
            Resume mic
          </Button>
        </p>
      )}
      {on && othersPaused && (
        <p class="chat-call-banner" role="status" data-call-others-paused>
          <span>{othersPaused}</span>
        </p>
      )}
      {on && call.noMic && (
        <p class="chat-call-banner" role="alert" data-call-no-mic>
          <span>{call.noMic} You can still hear the call.</span>
          {call.micSettings && (
            <Button data-call-mic-settings onClick={() => void openMicSettings()}>
              Open Microphone Settings
            </Button>
          )}
        </p>
      )}
      {on && call.textOnly && (
        <p class="chat-call-banner" role="status" data-call-text-only>
          <span>{call.textOnly}</span>
        </p>
      )}
      {on && <CallCard call={call} />}
      <CallGuided room={call.room} docked={!!open} on={on} note={character && call.transcriber && !call.transcriber.pausedBy ? call.noting : null} />
      {failed && (
        <p class="chat-call-banner" role="alert" data-call-character-failed>
          <span>{failed}</span>
          <Button onClick={() => setFailed("")}>OK</Button>
        </p>
      )}
      {on && call.transcriber && <CallTranscript call={call} />}
    </div>
  );
}

/** No Inbox, where the page reads none. */
const noInbox = (): Inbox | null => null;

/** The card waiting on you, raised since you joined the call (Arugula
 * #2331): its one line, with Approve for an approval card and Open to go
 * to it, so the call's chief of staff isn't left waiting while you look
 * for it in chat. Nothing on a page that reads no Inbox. */
function CallCard({ call }: { call: CallState }) {
  const api = usePlatformApi();
  // The whole Inbox: a team channel's call is in no one project.
  const read = (api.inbox?.useAll ?? noInbox)();
  const [busy, setBusy] = useState("");
  const [failed, setFailed] = useState("");
  const inbox = api.inbox;
  const card = read && inbox ? waitingCard(read.items ?? [], inbox.me(), call.since) : null;
  if (!card || !inbox) return null;
  const { item, more } = card;
  const s = item.subject;
  const approve = item.kind === "approval" && item.answer?.via === "card" && (item.answer.options ?? []).includes("Approve");
  const openBoard = api.nav.openBoard;
  const open =
    item.kind === "board_ask" && s.project && s.board && openBoard
      ? () => openBoard(s.project!, s.board!)
      : s.room
        ? () => api.nav.openRoom(s.room!, s.seq)
        : null;
  const answer = (choice: string) => {
    setBusy(choice);
    setFailed("");
    inbox.answer(item.id, choice).then(
      () => setBusy(""),
      (e: Error) => (setBusy(""), setFailed(e.message)),
    );
  };
  return (
    <p class="chat-call-banner" role="status" data-call-card={item.id} data-call-card-kind={item.kind}>
      <span>
        Waiting on you: {item.title}
        {more > 0 && ` (+${more} more)`}
        {failed && <span role="alert" data-call-card-failed> Couldn't answer it: {failed}</span>}
      </span>
      {approve && (
        <Button kind="primary" disabled={!!busy} data-call-card-approve onClick={() => answer("Approve")}>
          {busy === "Approve" ? "Approving…" : "Approve"}
        </Button>
      )}
      {open && (
        <Button data-call-card-open onClick={open}>
          Open
        </Button>
      )}
    </p>
  );
}

/** The character asked onto the call, from the click (`adding`) until its
 * talker is on with its notes (Arugula #2285): "joining…", and why once
 * it's slow. Nothing for one that's on, or none asked. */
function CharacterJoining({ call }: { call: CallState }) {
  const row = call.adding ? (call.characters.find((c) => c.key === call.adding) ?? null) : onCall(call.characters);
  const joined = !!row && call.people.some((p) => p.agent && p.account === row.key);
  const waiting = !!row && !joined;
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    setSlow(false);
    if (!waiting) return;
    const t = setTimeout(() => setSlow(true), JOIN_SLOW_MS);
    return () => clearTimeout(t);
  }, [waiting, row?.key]);
  const words = row && joiningWords(row.name, { joined, reading: call.reading, worker: !!call.transcriber, slow, joining: row.joining });
  if (!row || !words) return null;
  return (
    <span class="chat-call-joining m-meta" data-call-joining={row.key} data-call-joining-stage={joined ? "reading" : slow && !call.transcriber ? (row.joining?.stage ?? "machine") : "joining"}>
      {words}
    </span>
  );
}

/** How many of the newest lines the panel shows; the thread has them all. */
const LINES_SHOWN = 4;

/** The call's live transcript (Arugula #1922): the newest lines the
 * transcriber heard since you joined, oldest first, each on the bar's own
 * line; the thread has it all, in batches. */
function CallTranscript({ call }: { call: CallState }) {
  const lines = call.lines.slice(-LINES_SHOWN);
  return (
    <details open data-call-transcript={call.lines.length}>
      <summary class="m-meta">Live transcript</summary>
      <div role="log" aria-live="polite">
        {lines.length ? (
          lines.map((l) => (
            <p key={l.id} class="chat-call-line" data-call-line={l.me ? "me" : l.name}>
              <strong>{l.me ? "You" : l.name}:</strong> {l.text}
            </p>
          ))
        ) : (
          <p class="chat-call-line m-meta">{call.transcriber?.pausedBy ? "Paused." : "Lines show here as people talk."}</p>
        )}
      </div>
    </details>
  );
}

/** "Add Chief" (Arugula #2002): your character that isn't on the call,
 * or a menu of them when you have several. One that can't join now shows
 * why, dim (a board's lead on an older machine, Arugula #2145), and
 * pressing it says so in the bar (Arugula #2083), as control's refusal
 * does. */
function AddCharacter({ call, act }: { call: CallState; act: (run: () => Promise<void>) => void }) {
  const add = addControl(call.characters);
  if (!add) return null;
  const run = (c: CallCharacterRow) => act(() => (c.cant ? Promise.reject(new Error(`${c.name} can't join the call: ${c.cant}`)) : addCallCharacter(c.key)));
  if (!add.menu) {
    const c = add.rows[0];
    return (
      <Button title={c.cant ?? `${c.name} joins the call, and answers when it's addressed`} data-call-add={c.key} data-call-cant={c.cant ? "" : undefined} onClick={() => run(c)}>
        {add.label}
        {c.cant && <span class="m-meta"> · {c.cant}</span>}
      </Button>
    );
  }
  return (
    <Button
      aria-haspopup="menu"
      data-call-add="menu"
      onClick={(e) => {
        const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
        openMenu(
          { clientX: at.left, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() },
          add.rows.map((c) => ({ label: c.name, hint: c.cant, detail: c.cant, faded: !!c.cant, run: () => run(c), attrs: { "data-call-add-item": c.key } })),
          { from: e.currentTarget as HTMLElement, label: "Add a character" },
        );
      }}
    >
      {add.label}
      <ChevronIcon />
    </Button>
  );
}

function CallFace({ p, remove }: { p: CallPerson; remove?: () => void }) {
  const words = [p.me ? "you" : "", p.joins > 1 ? `${p.joins} devices` : "", p.speaking ? "talking" : "", p.paused ? "mic paused by their phone" : p.muted ? "muted" : ""].filter(Boolean).join(", ");
  if (remove)
    return (
      <li class={p.speaking ? "chat-call-person is-speaking" : "chat-call-person"} data-call-person={p.account} data-speaking={p.speaking} data-muted={p.muted} data-joins={p.joins}>
        <button
          type="button"
          class="chat-call-room"
          title={words ? `${p.name} (${words})` : p.name}
          aria-haspopup="menu"
          data-call-character={p.account}
          onClick={(e) => {
            const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
            openMenu(
              { clientX: at.left, clientY: at.bottom + 4, preventDefault: () => e.preventDefault() },
              [{ header: p.name, name: true }, { label: `Remove ${p.name} from the call`, run: remove, attrs: { "data-call-remove": p.account } }],
              { from: e.currentTarget as HTMLElement, label: p.name },
            );
          }}
        >
          <Avatar name={p.name} id={p.account} agent />
        </button>
      </li>
    );
  return (
    <li
      class={p.speaking ? "chat-call-person is-speaking" : "chat-call-person"}
      title={words ? `${p.name} (${words})` : p.name}
      data-call-person={p.account}
      data-speaking={p.speaking}
      data-muted={p.muted}
      data-paused={p.paused}
      data-joins={p.joins}
    >
      <Avatar name={p.name} id={p.account} agent={p.agent} />
      {p.muted && <MicIcon off size="xs" />}
    </li>
  );
}
