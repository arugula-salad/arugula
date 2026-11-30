// Emoji reactions (#104), the parts of a message that show and make them:
// the chips under it, the menu the toolbar and a long-press open (the quick
// set, then the picker for the rest), and the long-press itself. The
// quick set, tooltips and the optimistic update are in ./reactions.ts.

import { useEffect, useRef, useState } from "preact/hooks";
import { chat } from "../chat-store";
import type { ChatMessage, ChatRoom } from "../proto";
import { escapeTaken, pressedShut } from "../ui/menu";
import { EmojiPicker } from "./emoji-picker";
import { handled } from "./escape";
import { MachineIcon, ReactIcon } from "../ui/icons";
import { peopleOf, QUICK, tip } from "./reactions";

/** Whether `room` takes reactions on `m` (an archive's messages and a
 * read-only room's do not). */
export function mayReact(room: ChatRoom, m: ChatMessage): boolean {
  return room.writable && !m.imported && m.deleted === null;
}

/** Add `emoji` to a message, or take mine back if it's there. */
function toggle(room: ChatRoom, m: ChatMessage, emoji: string, setError: (e: string | null) => void) {
  const on = !m.reactions?.some((c) => c.emoji === emoji && c.mine);
  chat.react(room.id, m.seq, emoji, on).catch((e: Error) => setError(e.message));
}

/** The chips under a message: emoji and count, mine highlighted, the
 * tooltip saying who. Clicking one adds mine or takes it back; the last
 * button opens the menu for another. */
export function ReactionChips({
  room,
  m,
  open,
  setError,
}: {
  room: ChatRoom;
  m: ChatMessage;
  open: () => void;
  setError: (e: string | null) => void;
}) {
  const reactions = m.reactions ?? [];
  if (!reactions.length) return null;
  const may = mayReact(room, m);
  return (
    <div class="reactions" role="group" aria-label="Reactions">
      {reactions.map((c) => {
        const agents = c.agents ?? 0;
        const people = peopleOf(c);
        return (
          <button
            type="button"
            key={c.emoji}
            class={c.mine ? "reaction mine" : "reaction"}
            title={tip(c, chat.me)}
            aria-label={`${people ? `${people} ${people === 1 ? "person" : "people"}` : ""}${people && agents ? " and " : ""}${agents ? `${agents} ${agents === 1 ? "agent" : "agents"}` : ""} reacted with ${c.emoji}${c.mine ? ", including you" : ""}`}
            aria-pressed={c.mine}
            disabled={!may}
            data-reaction={c.emoji}
            onClick={() => toggle(room, m, c.emoji, setError)}
          >
            <span class="reaction-emoji">{c.emoji}</span>
            {people > 0 && <span class="reaction-count">{people}</span>}
            {agents > 0 && (
              <>
                {people > 0 && <span class="reaction-sep" aria-hidden="true" />}
                <span class="reaction-agents" data-reaction-agents={agents}>
                  <MachineIcon size="xs" />
                  {agents}
                </span>
              </>
            )}
          </button>
        );
      })}
      {may && (
        <button type="button" class="reaction add" title="Add a reaction" aria-label="Add a reaction" data-react-button onClick={open}>
          <ReactIcon />
        </button>
      )}
    </div>
  );
}

/** Closes a popover on Escape and on a press outside it, but not on `keep`:
 * the buttons that toggle it themselves, and the picker, which closes itself
 * (and takes its own Escape). */
export function useDismiss(root: { current: HTMLElement | null }, close: () => void, keep: string) {
  useEffect(() => {
    const away = (e: PointerEvent) => {
      const t = e.target as Element | null;
      if (!root.current?.contains(t) && !t?.closest(`${keep}, [data-emoji-picker]`)) close();
    };
    const key = (e: KeyboardEvent) => {
      // The picker's Escape shuts only the picker.
      if (e.key !== "Escape" || escapeTaken(e)) return;
      handled(e);
      close();
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", key);
    };
  }, [close]);
}

/** The quick set and "more…" for the picker, as buttons: each adds the
 * emoji (or takes mine back) and calls `close`. They sit in the toolbar's
 * menu, and at the top of the long-press menu (`ReactRow`). */
function ReactButtons({ room, m, close, setError, onMore }: { room: ChatRoom; m: ChatMessage; close: () => void; setError: (e: string | null) => void; onMore?: () => void }) {
  const [more, setMore] = useState(false);
  const moreButton = useRef<HTMLButtonElement>(null);
  const choose = (emoji: string) => {
    toggle(room, m, emoji, setError);
    close();
  };
  return (
    <>
      {QUICK.map((e) => {
        const mine = !!m.reactions?.some((c) => c.emoji === e && c.mine);
        return (
          <button type="button" role="menuitem" key={e} class={mine ? "mine" : ""} aria-pressed={mine} aria-label={`React with ${e}`} data-quick={e} onClick={() => choose(e)}>
            {e}
          </button>
        );
      })}
      <button
        type="button"
        role="menuitem"
        class="more"
        aria-label="More emoji"
        aria-expanded={more}
        data-react-more
        ref={moreButton}
        onClick={() => (onMore ? onMore() : pressedShut(moreButton.current) || setMore((v) => !v))}
      >
        …
      </button>
      {more && <EmojiPicker from={moreButton} pick={choose} close={() => setMore(false)} />}
    </>
  );
}

/** The quick set under the toolbar. Closes after one is chosen, on Escape
 * and on a press outside. */
export function ReactMenu({ room, m, close, setError }: { room: ChatRoom; m: ChatMessage; close: () => void; setError: (e: string | null) => void }) {
  const root = useRef<HTMLDivElement>(null);
  useDismiss(root, close, "[data-react-button]");
  return (
    <div class="react-menu" ref={root} role="menu" aria-label="React" data-react-menu>
      <ReactButtons room={room} m={m} close={close} setError={setError} />
    </div>
  );
}

/** The picker for a message's reactions, from the long-press menu's "more…":
 * that menu has shut by now, so it hangs from the message. */
export function ReactPicker({ room, m, from, close, setError }: { room: ChatRoom; m: ChatMessage; from: { current: HTMLElement | null }; close: () => void; setError: (e: string | null) => void }) {
  return (
    <EmojiPicker
      from={from}
      pick={(emoji) => {
        toggle(room, m, emoji, setError);
        close();
      }}
      close={close}
    />
  );
}

/** The same row, at the top of the message menu a long-press opens (its
 * `head`): the menu's items follow it. */
export function ReactRow({ room, m, close, setError, more }: { room: ChatRoom; m: ChatMessage; close: () => void; setError: (e: string | null) => void; more: () => void }) {
  return (
    <div class="react-menu react-row" role="group" aria-label="React" data-react-menu>
      <ReactButtons room={room} m={m} close={close} setError={setError} onMore={more} />
    </div>
  );
}

/** How long a finger rests before it is a long-press, and how far it may
 * drift before it isn't. */
const HOLD_MS = 450;
/** How long after the finger lifts its mouse events can still come. */
const LIFT_MS = 800;

/** The finger that opened the sheet lifts over it: the browser's mouse
 * events and click for that touch (Chrome sends them; Safari may) would
 * choose the row under it and shut the sheet (Arugula #1631). Swallow them,
 * from now until a moment after it lifts, or the next touch. */
function swallowLift(finger: number) {
  const kinds = ["mousedown", "mouseup", "click"] as const;
  let timer = 0;
  const eat = (e: Event) => {
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  const done = () => {
    window.clearTimeout(timer);
    for (const k of kinds) window.removeEventListener(k, eat, true);
    window.removeEventListener("pointerup", lifted, true);
    window.removeEventListener("pointercancel", lifted, true);
    window.removeEventListener("pointerdown", next, true);
  };
  const lifted = (e: PointerEvent) => {
    if (e.pointerId !== finger) return;
    window.clearTimeout(timer);
    timer = window.setTimeout(done, LIFT_MS);
  };
  // A new touch is a tap of its own (outside, on a row): it goes through.
  const next = (e: PointerEvent) => e.pointerId !== finger && done();
  for (const k of kinds) window.addEventListener(k, eat, true);
  window.addEventListener("pointerup", lifted, true);
  window.addEventListener("pointercancel", lifted, true);
  window.addEventListener("pointerdown", next, true);
  // A lift never heard (the page lost the touch): not for ever.
  timer = window.setTimeout(done, 5000);
}
const DRIFT_PX = 10;

/** Handlers that call `open` when a touch rests on the element: the menu a
 * phone has no hover toolbar for. Android's own long-press menu is the
 * `contextmenu` event, which opens it too; iOS has neither, hence the timer.
 *
 * Only a finger that stays still (Arugula #1549): its moving past the drift,
 * a second finger or the browser taking the touch for a scroll ends the
 * press. The finger's own moves, not the list's `scroll`: at the end of a
 * list a drag scrolls nothing and still isn't a press. They're heard on the
 * window for as long as the finger is down, and the press is kept across
 * renders (a list that redraws as it scrolls would drop it otherwise). */
export function useLongPress(open: () => void) {
  const opener = useRef(open);
  opener.current = open;
  const [press] = useState(() => {
    let timer = 0;
    let finger = -1;
    let from = { x: 0, y: 0 };
    /** This touch went somewhere: Android's `contextmenu` after it isn't a press either. */
    let moved = false;
    const far = (x: number, y: number) => Math.hypot(x - from.x, y - from.y) > DRIFT_PX;
    const onPointer = (e: PointerEvent) => {
      if (e.pointerId === finger && far(e.clientX, e.clientY)) cancel();
    };
    const onTouch = (e: TouchEvent) => {
      if (e.touches.length > 1 || Array.from(e.touches).some((t) => far(t.clientX, t.clientY))) cancel();
    };
    const onEnd = (e: PointerEvent) => {
      if (e.pointerId === finger) stop();
    };
    const listen = (on: boolean) => {
      const fn = on ? window.addEventListener : window.removeEventListener;
      fn("pointermove", onPointer as EventListener, true);
      fn("touchmove", onTouch as EventListener, { capture: true, passive: true } as never);
      fn("pointerup", onEnd as EventListener, true);
      fn("pointercancel", cancel, true);
    };
    const stop = () => {
      window.clearTimeout(timer);
      if (finger !== -1) listen(false);
      timer = 0;
      finger = -1;
    };
    const cancel = () => {
      if (finger !== -1) moved = true;
      stop();
    };
    return {
      stop,
      handlers: {
        onPointerDown(e: PointerEvent) {
          if (e.pointerType !== "touch") return;
          // A second finger: a pinch, not a press.
          if (finger !== -1) return cancel();
          moved = false;
          if ((e.target as Element).closest("a, button, textarea, input, pre")) return;
          from = { x: e.clientX, y: e.clientY };
          finger = e.pointerId;
          listen(true);
          timer = window.setTimeout(() => {
            const held = finger;
            stop();
            swallowLift(held);
            opener.current();
          }, HOLD_MS);
        },
        onContextMenu(e: MouseEvent) {
          if (!matchMedia("(pointer: coarse)").matches || (e.target as Element).closest("a, textarea, input")) return;
          e.preventDefault();
          const went = moved;
          const held = finger;
          stop();
          if (went) return;
          swallowLift(held);
          opener.current();
        },
      },
    };
  });
  useEffect(() => press.stop, []);
  return press.handlers;
}
