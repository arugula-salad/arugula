// A win (Joy, #1679): what won blooms, a shimmer of the joy colors runs
// once along its edge, and it settles back into place, all in about a
// second. No particles and no words: the change itself (the tile in Done,
// the count, the empty list) says what happened, and nothing waits to be
// dismissed or takes focus.
// At most one win of a kind every 10 seconds, so a burst of merges blooms
// once. While you type (a key in a terminal, the composer or any field, in
// the last 2 seconds) a win waits and plays when you pause; nothing says so.
// Motion off (Look's switch) or the system's reduced motion puts
// data-motion="off" on the root: every animation and transition stops
// (style.css), and a win does nothing. While you type, the root has
// data-typing, and the working motion (kit.css) pauses.

import { typingIn } from "../keys.ts";

/** A win's kinds, each rate-limited on its own. */
export type WinKind = "done" | "board" | "finished" | "needs";

const GAP_MS = 10_000;
const HOLD_MS = 2000;
/** The bloom and the shimmer take themselves off after this. */
const LIFE_MS = 1200;

const reduce = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
let wanted = true;

/** Look's Motion switch, with the system's reduced motion over it, as the
 * root's data-motion. */
export function setMotion(on: boolean) {
  wanted = on;
  if (typeof document === "undefined") return;
  document.documentElement.dataset.motion = on && !reduce?.matches ? "on" : "off";
}
reduce?.addEventListener("change", () => setMotion(wanted));

export const motionOff = () => typeof document === "undefined" || document.documentElement.dataset.motion === "off";

const last = new Map<WinKind, number>();
/** Wins held while you type, the latest of each kind. */
const held = new Map<WinKind, Element[]>();
let lastKey = -Infinity;
let timer: ReturnType<typeof setTimeout> | undefined;
let typing: ReturnType<typeof setTimeout> | undefined;

if (typeof window !== "undefined")
  window.addEventListener(
    "keydown",
    (e) => {
      if (!(e.target instanceof Element && typingIn(e.target))) return;
      lastKey = Date.now();
      const root = document.documentElement;
      root.dataset.typing = "";
      clearTimeout(typing);
      typing = setTimeout(() => delete root.dataset.typing, HOLD_MS);
    },
    true,
  );

type Won = Element | null | undefined;

/** Plays a win on what won (one thing, or a few at once: a board's title
 * and bar), or holds it while you type. */
export function win(won: Won | readonly Won[], kind: WinKind) {
  const els = (Array.isArray(won) ? won : [won]).filter((e): e is Element => !!e);
  if (!els.length || motionOff()) return;
  const now = Date.now();
  if (now - (last.get(kind) ?? -Infinity) < GAP_MS) return;
  last.set(kind, now);
  if (now - lastKey < HOLD_MS) {
    held.set(kind, els);
    hold();
  } else els.forEach(play);
}

/** Plays what's held once 2 seconds pass with no key. */
function hold() {
  clearTimeout(timer);
  timer = setTimeout(
    () => {
      if (Date.now() - lastKey < HOLD_MS) return hold();
      const els = [...held.values()].flat();
      held.clear();
      if (!motionOff()) els.forEach(play);
    },
    lastKey + HOLD_MS - Date.now(),
  );
}

function play(el: Element) {
  if (!el.isConnected) return;
  const r = el.getBoundingClientRect();
  const radius = getComputedStyle(el).borderRadius;
  const marks = ["k-bloom", "k-shimmer"].map((cls) => {
    const m = document.createElement("div");
    m.className = cls;
    m.setAttribute("aria-hidden", "true");
    Object.assign(m.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px`, borderRadius: radius });
    document.body.append(m);
    return m;
  });
  const [sx, sy] = bloom(el, r);
  el.animate?.([{ transform: `scale(${sx}, ${sy})` }, { transform: "none" }], { duration: 600, easing: "cubic-bezier(0.2, 0.8, 0.3, 1)" });
  setTimeout(() => marks.forEach((m) => m.remove()), LIFE_MS);
}

/** How far what won blooms each way: 3%, or less where it would pass the
 * edge of the box it scrolls in (or the window), so a row as wide as its
 * column grows only in height and the column never scrolls sideways
 * (Arugula #2375). */
function bloom(el: Element, r: DOMRect): [number, number] {
  let box = el.parentElement;
  while (box && box !== document.documentElement && getComputedStyle(box).overflow === "visible") box = box.parentElement;
  const b = box && box !== document.documentElement ? box.getBoundingClientRect() : null;
  const left = b ? b.left + box!.clientLeft : 0;
  const top = b ? b.top + box!.clientTop : 0;
  const right = left + (b ? box!.clientWidth : document.documentElement.clientWidth);
  const bottom = top + (b ? box!.clientHeight : document.documentElement.clientHeight);
  // A pixel kept back: the scroll width rounds a part pixel up.
  const fit = (room: number, size: number) => (size > 0 ? Math.min(1.03, Math.max(1, 1 + (2 * (room - 1)) / size)) : 1);
  return [fit(Math.min(r.left - left, right - r.right), r.width), fit(Math.min(r.top - top, bottom - r.bottom), r.height)];
}

/** Forgets the limits and what's held (the specs'). */
export function resetWins() {
  last.clear();
  held.clear();
  clearTimeout(timer);
  lastKey = -Infinity;
}
