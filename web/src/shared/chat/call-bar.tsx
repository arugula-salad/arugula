// A thread's call on the page (Arugula #1921): the 📞 in a room's head that
// starts or joins its call, and the call bar under it: who's in it and who's
// talking, mute, leave, "Transcribed", and on joining a banner saying so.
// A disconnect says why, with Rejoin; a browser holding the sound back gets
// a button to play it. Away from the call's room, the bar is a dock on the
// page (`CallDock`), so the call is never on without a way to leave it.
// A transcribed call (Arugula #1922) shows its live transcript under the
// bar, and anyone in it can pause and resume it for everyone.
// The call itself is ./call's.

import { useEffect } from "preact/hooks";
import { Avatar } from "../kit/avatar";
import { Button } from "../kit/button";
import { control } from "../controls";
import { useBinding } from "../keys";
import { useSubscribe } from "../ui/hooks";
import { MicIcon, PhoneIcon, PhoneOffIcon } from "../ui/icons";
import "./threads.css";
import { currentCall, joinCall, leaveCall, rejoinCall, seeCallBanner, setCallMuted, setTranscriptPaused, startCallAudio, subscribeCall, type CallPerson, type CallState } from "./call";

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

/** The room head's 📞: starts or joins `room`'s call; `on` is how many
 * people control says are in it now. In it, says so. Chat's binds `p`
 * (`chat.call`); a head elsewhere (an issue's, a board's, the agent
 * panel's) has no key of its own (`keyed`), and its look is its head's
 * (`class`). */
export function CallButton({ room, on, keyed = true, class: cls = "bar-btn sq" }: { room: string; on: number; keyed?: boolean; class?: string }) {
  const call = useCall();
  const here = call?.room === room && call.phase !== "ended";
  useBinding(keyed ? { ...control("chat.call"), run: () => void joinCall(room) } : null, [room, keyed]);
  const label = here ? "In the call" : on ? `Join the call (${on} in it)` : "Start a call";
  return (
    <button
      type="button"
      class={`chat-call-start ${cls}${here ? " on" : ""}`}
      title={keyed ? `${label} (p)` : label}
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

/** The call bar on the page while the call's room isn't on screen. */
export function CallDock({ open }: { open?: (room: string) => void }) {
  const call = useCall();
  useSubscribe((fn) => {
    shownListeners.add(fn);
    return () => void shownListeners.delete(fn);
  });
  if (!call || shown.has(call.room)) return null;
  return (
    <div class="chat-call-dock" data-call-dock={call.room}>
      <CallStrip call={call} open={open} />
    </div>
  );
}

const PHASE: Record<CallState["phase"], string> = {
  joining: "Joining the call…",
  on: "On the call",
  reconnecting: "Reconnecting…",
  ended: "Disconnected",
};

function CallStrip({ call, open }: { call: CallState; open?: (room: string) => void }) {
  const on = call.phase === "on" || call.phase === "reconnecting";
  useBinding(on ? { ...control("chat.call-mute"), run: () => void setCallMuted(!call.muted) } : null, [on, call.muted]);
  useBinding(call.phase !== "ended" ? { ...control("chat.call-leave"), run: () => void leaveCall() } : null, [call.phase]);
  const talking = call.people.filter((p) => p.speaking);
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
      <div class="chat-call-line">
        <span class="chat-call-state" aria-live="polite">
          <PhoneIcon size="sm" />
          {open ? (
            <button type="button" class="chat-call-room" data-call-open onClick={() => open(call.room)}>
              {PHASE[call.phase]}
            </button>
          ) : (
            PHASE[call.phase]
          )}
          {call.transcriber?.pausedBy ? (
            <span class="chat-call-transcribed m-meta" title="Nothing said now is written into the thread" data-call-paused={call.transcriber.pausedBy}>
              ⏸ Transcript paused by {call.transcriber.pausedBy}
            </span>
          ) : (
            call.transcribed && (
              <span class="chat-call-transcribed m-meta" title="What's said on this call is written into the thread" data-call-transcribed>
                ● Transcribed
              </span>
            )
          )}
        </span>
        <ul class="chat-call-people" aria-label="In the call" data-call-people={call.people.length}>
          {call.people.map((p) => (
            <CallFace key={p.account} p={p} />
          ))}
        </ul>
        <span class="chat-call-talking m-meta" aria-live="polite" data-call-talking={talking.map((p) => p.account).join(" ")}>
          {talking.length ? `${talking.map((p) => (p.me ? "You" : p.name)).join(", ")} talking` : ""}
        </span>
        <span class="chat-call-actions">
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
          <Button
            keys="u"
            aria-pressed={call.muted}
            disabled={!on}
            title={call.noMic ? "No microphone: you're listening. Click to try again." : call.muted ? "Unmute" : "Mute"}
            data-call-mute={call.muted ? "muted" : "on"}
            onClick={() => void setCallMuted(!call.muted)}
          >
            <MicIcon off={call.muted} />
            {call.muted ? "Unmute" : "Mute"}
          </Button>
          <Button kind="danger" data-call-leave onClick={() => void leaveCall()}>
            <PhoneOffIcon />
            Leave
          </Button>
        </span>
      </div>
      {on && call.transcriber && <CallTranscript call={call} />}
    </div>
  );
}

/** The call's live transcript (Arugula #1922): what the transcriber heard
 * since you joined, newest at the bottom and kept in view (drawn newest
 * first, reversed); the thread has it all, in batches. Its few rules are
 * inline: the CSS budget is at its ceiling. */
const LINES_STYLE = { display: "flex", flexDirection: "column-reverse", maxHeight: "7.5em", overflowY: "auto", margin: "4px 0 0", padding: 0, listStyle: "none" } as const;
function CallTranscript({ call }: { call: CallState }) {
  return (
    <details class="chat-call-transcript" open data-call-transcript={call.lines.length}>
      <summary class="m-meta">Live transcript</summary>
      {call.lines.length ? (
        <ol class="chat-call-lines" style={LINES_STYLE} aria-live="polite">
          {[...call.lines].reverse().map((l) => (
            <li key={l.id} data-call-line={l.me ? "me" : l.name}>
              <strong>{l.me ? "You" : l.name}:</strong> {l.text}
            </li>
          ))}
        </ol>
      ) : (
        <p class="chat-call-lines m-meta">{call.transcriber?.pausedBy ? "Paused." : "Lines show here as people talk."}</p>
      )}
    </details>
  );
}

function CallFace({ p }: { p: CallPerson }) {
  const words = [p.me ? "you" : "", p.joins > 1 ? `${p.joins} devices` : "", p.speaking ? "talking" : "", p.muted ? "muted" : ""].filter(Boolean).join(", ");
  return (
    <li
      class={p.speaking ? "chat-call-person is-speaking" : "chat-call-person"}
      title={words ? `${p.name} (${words})` : p.name}
      data-call-person={p.account}
      data-speaking={p.speaking}
      data-muted={p.muted}
      data-joins={p.joins}
    >
      <Avatar name={p.name} id={p.account} agent={p.agent} />
      {p.muted && <MicIcon off size="xs" />}
    </li>
  );
}
