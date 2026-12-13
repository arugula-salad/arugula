// The thread beside a room is as wide as its reader drags it (Arugula
// #2172): a handle on the edge between them, kept per account in this
// browser (so per device in the desktop app), and a double-click puts
// the width back. The room keeps a usable column whatever the width
// kept: a narrower window narrows a widened thread, down to its default,
// not the room.

import { useEffect, useRef, useState } from "preact/hooks";
import type { RefObject } from "preact";

/** The thread's width when nothing is kept (threads.css's own). */
export const THREAD_W = 400;
export const THREAD_MIN = 320;
export const THREAD_MAX = 760;
/** The room column's least: its head folds to ⋯ by then, but a message
 * still reads as a line (rooms.tsx's ROOM_FOLD ends at 270). */
export const ROOM_MIN = 400;

const keyOf = (me: string) =>
  me ? `chat.threadWidth:${me}` : "chat.threadWidth";

function kept(key: string): number | null {
  try {
    const n = Number(localStorage.getItem(key));
    return n > 0 ? n : null;
  } catch {
    return null;
  }
}

function keep(key: string, px: number | null) {
  try {
    if (px === null) localStorage.removeItem(key);
    else localStorage.setItem(key, String(px));
  } catch {
    // private window: it lasts for this page only
  }
}

/** The room's column and the thread's width (its CSS width, inside its
 * border) together: what they share. The room is the thread's sibling
 * before it, in Chat's grid and in a pane's row. */
function shared(el: HTMLElement): number {
  const room = el.previousElementSibling as HTMLElement | null;
  const own =
    parseFloat(getComputedStyle(el).width) || el.getBoundingClientRect().width;
  return (room?.getBoundingClientRect().width ?? 0) + own;
}

/** The room's least narrows a widened thread, never one at its default
 * or under: a narrow window keeps the thread at 400, as before it had a
 * handle, and the room's head folds as it did (Arugula #2265). */
function clamp(px: number, room: number): number {
  const most =
    room > 0
      ? Math.max(THREAD_W, Math.min(THREAD_MAX, room - ROOM_MIN))
      : THREAD_MAX;
  return Math.round(Math.max(THREAD_MIN, Math.min(most, px)));
}

/** The thread panel's width and its handle, for the panel
 * `self`; `on` is false where it isn't beside a room (in place, a phone). */
export function useThreadWidth(
  self: RefObject<HTMLElement | null>,
  me: string,
  on: boolean,
) {
  const key = keyOf(me);
  const [want, setWant] = useState<number | null>(() => kept(key));
  const [room, setRoom] = useState(0);
  // Over the room instead (threads.css' narrow `.chat-main`): its own width, no handle.
  const [over, setOver] = useState(false);
  useEffect(() => setWant(kept(key)), [key]);
  // The window, the rooms' column or the room's slot changed: what's left
  // for the thread may too.
  useEffect(() => {
    const el = self.current;
    if (!on || !el) return;
    const seen = new ResizeObserver(() => {
      setOver(getComputedStyle(el).position === "absolute");
      setRoom(shared(el));
    });
    for (const box of [el.closest(".chat-body"), el.parentElement])
      if (box) seen.observe(box);
    return () => seen.disconnect();
  }, [on]);
  const drag = useRef(false);
  const width = clamp(want ?? THREAD_W, room);
  if (!on || over) return { style: undefined, handle: null };

  const set = (px: number) => {
    const v = clamp(px, self.current ? shared(self.current) : 0);
    setWant(v);
    keep(key, v);
    return v;
  };
  const down = (e: PointerEvent) => {
    const el = self.current;
    if (!el || e.button !== 0) return;
    e.preventDefault();
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    handle.classList.add("dragging");
    const x0 = e.clientX;
    const w0 = width;
    const total = shared(el);
    let to = w0;
    drag.current = false;
    // Drawn straight onto the panel while it moves, kept once it's let go.
    const move = (m: PointerEvent) => {
      drag.current = true;
      to = clamp(w0 - (m.clientX - x0), total);
      el.style.width = `${to}px`;
    };
    const up = () => {
      handle.classList.remove("dragging");
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      if (drag.current) set(to);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  };
  const handle = (
    <div
      class="list-handle chat-thread-handle"
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize the thread"
      aria-valuemin={THREAD_MIN}
      aria-valuemax={THREAD_MAX}
      aria-valuenow={width}
      tabIndex={0}
      title="Drag to resize. Double-click to reset."
      data-thread-handle
      onPointerDown={down}
      onDblClick={() => {
        setWant(null);
        keep(key, null);
      }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
        e.preventDefault();
        e.stopPropagation();
        set(width + (e.key === "ArrowLeft" ? 24 : -24));
      }}
    />
  );
  return {
    style: { width: `${width}px` },
    handle,
  };
}
