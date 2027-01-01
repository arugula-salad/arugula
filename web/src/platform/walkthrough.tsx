// First run v2's walkthrough (Arugula #2453): once the first conversation
// has moved into the Overview's panel (#2451) and the full app is around
// it, a short walk over the real app, one card an area: "here, and what
// it's for". Skippable, and once an account: Skip or Done keeps the pref
// `firstrun.v2.walked` (shared/seen). Only with First run v2's switch on
// (#2448, shared/first-run); off, it reads nothing and draws nothing.
//
// It's the one tour in the app, and only behind the switch: hints come from
// facts and never from a tour (aru-127), and the first run v2 call (Doc
// pdc_76b0e970557689bf9ffb842b8a093bf5, "The ideal first run: our talk")
// asked for this one exception. It points and never covers: no dimming, and
// the app stays usable under the card, in the kit's overlay and buttons.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { Button } from "../shared/kit/button";
import { Surface } from "../shared/kit/surface";
import { firstRunV2 } from "../shared/first-run";
import { pref, seenReady, setPref, subscribeSeen } from "../shared/seen";
import { usePhone, useSubscribe } from "../shared/ui/hooks";
import { useRoute } from "./router";

/** The account's pref that says the walkthrough was finished or skipped. */
export const WALKED = "firstrun.v2.walked";

interface Step {
  key: string;
  title: string;
  body: string;
  /** What it points at; none: the card alone (the phone). */
  at?: string;
}

/** The areas, in order. The words assume no team (#2206). */
export const STEPS: Step[] = [
  { key: "overview", title: "Overview", body: "Where a project stands: its boards, what needs you and your work, on one page.", at: "[data-rail] [data-open-overview]" },
  { key: "chief", title: "Your chief of staff", body: "It stays here beside everything. Ask it to set something up, keep work moving, or tell you what happened.", at: "[data-overview] [data-kit=panel]" },
  { key: "your-work", title: "Your work and panes", body: "Your Claude Code and Codex conversations on this machine. Open one and it runs in a pane you can watch and answer from anywhere.", at: "[data-overview] [data-ov-your-work]:not([hidden])" },
  { key: "boards", title: "Boards", body: "A board holds a piece of work as tickets, in phases. Agents move each ticket along as they work on it.", at: "[data-rail] [data-open-boards]" },
  { key: "machines", title: "Machines", body: "Your computers and what runs on them: every terminal and agent, to look in on or take over.", at: "[data-rail] [data-open-machines]" },
  { key: "phone", title: "On your phone", body: "Sign in at app.arugula.io on your phone to see your work and answer your agents when you're away from this computer." },
];

/** #2451's pref: the first conversation has moved into the panel
 * (`HANDED` in shared/first-run-move.ts, PR #3728). The full app can draw
 * before the move (the personal project not listed yet), so the walk waits
 * for it. */
const HANDED = "firstrun.v2.handed";

/** How long the full app settles (the move's view transition, the Overview's
 * first load) before the walk begins. */
const SETTLE_MS = 800;

// Kept across the page's frames (Shell, MachinesShell): going to Machines
// mid-walk picks up where it was.
let walk: { steps: Step[]; at: number } | null = null;

/** The walk's card, over the full app, while First run v2's switch is on. */
export function Walkthrough() {
  return firstRunV2() ? <WalkthroughOn /> : null;
}

function WalkthroughOn() {
  useSubscribe(subscribeSeen);
  const phone = usePhone();
  const r = useRoute();
  const [tries, redraw] = useState(0);
  const done = !seenReady() || pref(WALKED) != null || pref(HANDED) == null;
  // It begins on the Overview, once the full app is there around its panel.
  const begins = !walk && !done && !phone && r.page === "project";
  useEffect(() => {
    if (!begins) return;
    const t = setTimeout(() => {
      // Not there yet (still loading): look again.
      if (walk || pref(WALKED) != null || pref(HANDED) == null || !document.querySelector("[data-overview]") || !document.querySelector("[data-rail]")) return redraw((n) => n + 1);
      // The steps whose area is there now: Your work lists something only
      // on a machine with conversations.
      walk = { steps: STEPS.filter((s) => !s.at || document.querySelector(s.at)), at: 0 };
      redraw((n) => n + 1);
    }, SETTLE_MS);
    return () => clearTimeout(t);
  }, [begins, tries]);
  if (done || phone || !walk) return null;
  const w = walk;
  const end = () => {
    walk = null;
    setPref(WALKED, Date.now());
  };
  const step = w.steps[w.at]!;
  const last = w.at === w.steps.length - 1;
  return (
    <WalkCard
      step={step}
      n={w.at + 1}
      of={w.steps.length}
      last={last}
      skip={end}
      next={() => {
        if (last) return end();
        w.at++;
        redraw((n) => n + 1);
      }}
    />
  );
}

/** Where the card sits beside its area (px from the window's top left), or
 * null: the window's corner. */
type Place = { top: number; left: number } | null;

const GAP = 12;

// Its few styles are here, not in a stylesheet: the kit's overlay and
// buttons do the rest, and the area it points at is ringed in the focus
// colour, inline, while it does.
const BOX = { position: "fixed", zIndex: 60, width: "min(320px, calc(100vw - 24px))" } as const;
const CORNER = { right: "24px", bottom: "24px" };
const TEXT = { margin: "0 0 8px" };

/** Mark the area the card points at (`data-walk-here`) and ring it, or stop. */
function ring(el: HTMLElement | null, on: boolean) {
  if (!el) return;
  el.toggleAttribute("data-walk-here", on);
  for (const [k, v] of [["outline", "2px solid var(--focus)"], ["outline-offset", "2px"]]) {
    if (on) el.style.setProperty(k!, v!);
    else el.style.removeProperty(k!);
  }
}

/** Beside `a`, on the side with room for the card: right, left, below,
 * above, else over its top corner; kept in the window. */
export function place(a: DOMRect, card: { width: number; height: number }, win: { width: number; height: number }): { top: number; left: number } {
  const clampTop = (t: number) => Math.max(GAP, Math.min(t, win.height - card.height - GAP));
  const clampLeft = (l: number) => Math.max(GAP, Math.min(l, win.width - card.width - GAP));
  if (a.right + GAP + card.width + GAP <= win.width) return { top: clampTop(a.top), left: a.right + GAP };
  if (a.left - GAP - card.width >= GAP) return { top: clampTop(a.top), left: a.left - GAP - card.width };
  if (a.bottom + GAP + card.height + GAP <= win.height) return { top: a.bottom + GAP, left: clampLeft(a.left) };
  if (a.top - GAP - card.height >= GAP) return { top: a.top - GAP - card.height, left: clampLeft(a.left) };
  return { top: clampTop(a.top + GAP), left: clampLeft(a.left + GAP) };
}

function WalkCard({ step, n, of, last, skip, next }: { step: Step; n: number; of: number; last: boolean; skip: () => void; next: () => void }) {
  const ref = useRef<HTMLElement>(null);
  const [at, setAt] = useState<Place>(null);
  // Follow the area as the page moves (it loads, the window resizes), and
  // mark it (`data-walk-here`) while the card points at it.
  useLayoutEffect(() => {
    let target: HTMLElement | null = null;
    const follow = () => {
      const el = step.at ? document.querySelector<HTMLElement>(step.at) : null;
      if (el !== target) {
        ring(target, false);
        ring(el, true);
        target = el;
      }
      const card = ref.current?.getBoundingClientRect();
      const next = el && card ? place(el.getBoundingClientRect(), card, { width: innerWidth, height: innerHeight }) : null;
      setAt((was) => (was?.top === next?.top && was?.left === next?.left ? was : next));
    };
    follow();
    const t = setInterval(follow, 250);
    addEventListener("resize", follow);
    return () => {
      clearInterval(t);
      removeEventListener("resize", follow);
      ring(target, false);
    };
  }, [step.key]);
  return (
    <aside ref={ref} class="walkthrough" role="region" aria-label={`Walkthrough: ${step.title}`} data-walkthrough={step.key} data-walk-pointed={at ? "" : undefined} style={{ ...BOX, ...(at ? { top: `${at.top}px`, left: `${at.left}px` } : CORNER) }}>
      <Surface kind="overlay">
        <p class="m-meta dim" style={TEXT} data-walk-count>
          {n} of {of}
        </p>
        <p style={TEXT}>
          <strong>{step.title}</strong>
        </p>
        <p class="dim" style={TEXT}>
          {step.body}
        </p>
        <div class="k-row-actions">
          {!last && (
            <Button data-walk-skip onClick={skip}>
              Skip
            </Button>
          )}
          <Button kind="primary" data-walk-next onClick={next}>
            {last ? "Done" : "Next"}
          </Button>
        </div>
      </Surface>
    </aside>
  );
}
