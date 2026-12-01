// A board's Steps view (Arugula #1614): the sequence chart of #763 and #786,
// brought back in the new brand. Each phase (the board's group) is a band;
// each linked row is a line, its title on the left and a bar in its step's
// column; a link is an elbow arrow from the bar that comes first into the
// bar that waits; the longest open chain's bars are ringed and its arrows
// thick. Rows nothing links to sit under their band, one a line, with no
// bar. A bar is filled when the row is ready or worked on, outlined
// when it waits on an open row. Hovering a line draws only its links and
// fades the rest; a click opens it as a tile's body does. The arrows are
// pictures: each line says what it waits on in words, to a screen reader
// and as its tooltip, not on the line (#1734). Done rows show
// in their place, a green check and struck through (not while hovered), unless the viewer hides them; a pane
// narrower than NARROW starts them hidden. On a phone the board keeps
// #1579's list (the Mobile board's).

import type { ComponentChildren } from "preact";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { BoardRow, BoardView } from "../proto";
import { Toggle } from "../kit/field";
import { SectionHead } from "../ui/section-head";
import { Mark } from "../kit/state-mark";
import { pointerLabel, rowGlyph } from "./text";
import { STEPS_DONE, STEPS_LINKS, type Folds } from "./folds";
import { NARROW, linksOf, stepChart, type StepLine, type StepLink } from "./steps";

interface Box {
  l: number;
  r: number;
  t: number;
  b: number;
  cy: number;
}

/** How far inside its edge an elbow leaves its bar, its corner, and the bend round two bars in one column. */
const IN = 10;
const TURN = 6;
const BEND = 22;

/** The arrow from bar `a` into bar `b`: down (or up) out of `a`, a rounded turn, and a run into `b`'s near side, so the head lies on the line. Two bars in one column are joined round their right side. */
export function pathBetween(a: Box, b: Box): string {
  const dir = b.l >= a.r ? 1 : b.r <= a.l ? -1 : 0;
  if (!dir) {
    const x = Math.max(a.r, b.r);
    return `M${a.r} ${a.cy}C${x + BEND} ${a.cy} ${x + BEND} ${b.cy} ${b.r} ${b.cy}`;
  }
  const mid = (a.l + a.r) / 2;
  const sx = dir > 0 ? Math.max(mid, a.r - IN) : Math.min(mid, a.l + IN);
  const down = b.cy > a.cy;
  const sy = down ? a.b : a.t;
  const ex = dir > 0 ? b.l : b.r;
  const r = Math.min(TURN, Math.abs(b.cy - sy) / 2, Math.abs(ex - sx) / 2);
  return `M${sx} ${sy}V${down ? b.cy - r : b.cy + r}Q${sx} ${b.cy} ${sx + dir * r} ${b.cy}H${ex}`;
}

/** An arrow's colour, by what it is: the chain's in the accent, a stacked PR's in review blue, one out of a done row in done green, the rest dim. */
const INK = { chain: "var(--accent)", after: "var(--review)", met: "var(--done)", n: "var(--ink-dim)" } as const;
const inkOf = (l: StepLink): keyof typeof INK => (l.chain ? "chain" : l.kind === "after" ? "after" : l.met ? "met" : "n");

/** A bar's look: done, waiting on an open row (outlined), or its lane's fill; a row that asks someone is amber. */
const barOf = (l: StepLine) => (l.done ? "done" : l.row.ask || l.row.status === "needs_input" ? "ask" : l.waiting ? "wait" : l.row.lane);

export function StepsChart({ view, rows, folds, setFold, open, opened }: { view: BoardView; rows: BoardRow[]; folds: Folds; setFold: (key: string, on: boolean) => void; open: (row: string) => void; opened: string | null }) {
  const root = useRef<HTMLDivElement>(null);
  const uid = useId();
  const [width, setWidth] = useState(0);
  const [hover, setHover] = useState<string | null>(null);
  const [paths, setPaths] = useState<{ link: StepLink; d: string }[]>([]);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const was = useRef("");
  const narrow = width > 0 && width < NARROW;
  const showDone = folds[STEPS_DONE] ?? !narrow;
  const allLinks = folds[STEPS_LINKS] ?? true;
  const chart = stepChart(view, { done: showDone, rows });
  const held = hover ?? (opened && chart.phases.some((p) => p.lines.some((l) => l.row.id === opened)) ? opened : null);
  const drawn = held ? linksOf(held, chart.links) : chart.links.filter((l) => !l.met && (allLinks || l.chain));
  const near = new Set(held ? [held, ...drawn.flatMap((l) => [l.from, l.to])] : []);
  const drawnNow = useRef(drawn);
  drawnNow.current = drawn;

  // Measure the bars the arrows join, after every layout and on a resize, so an arrow is never where a bar was.
  const measure = () => {
    const el = root.current;
    if (!el) return;
    const base = el.getBoundingClientRect();
    const box = (id: string): Box | null => {
      const r = el.querySelector(`[data-steps-bar="${id}"]`)?.getBoundingClientRect();
      return r ? { l: r.left - base.left, r: r.right - base.left, t: r.top - base.top, b: r.bottom - base.top, cy: (r.top + r.bottom) / 2 - base.top } : null;
    };
    const next = drawnNow.current.flatMap((link) => {
      const [a, b] = [box(link.from), box(link.to)];
      return a && b ? [{ link, d: pathBetween(a, b) }] : [];
    });
    const sz = { w: el.scrollWidth, h: el.scrollHeight };
    const sig = JSON.stringify([next.map((p) => p.d + p.link.kind), sz]);
    if (sig === was.current) return;
    was.current = sig;
    setPaths(next);
    setSize(sz);
  };
  useLayoutEffect(measure);
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    const watch = new ResizeObserver(() => (setWidth(el.clientWidth), measure()));
    watch.observe(el);
    void document.fonts?.ready.then(measure);
    return () => watch.disconnect();
  }, []);

  // Every line's label is one grid (#1734): a fixed glyph column, then #N, then the title. A loose
  // line has no bar, so its label takes the line.
  const lab = (r: BoardRow, done: boolean, rest?: ComponentChildren) => (
    <span class="steps-lab">
      <span class="steps-dot">{done ? <Mark state="done" /> : <span aria-hidden="true">{rowGlyph(r)}</span>}</span>
      <span class="m-id">{pointerLabel(r.pointer, r.live)}</span>{" "}
      <span class="k-row-title">{r.live?.title ?? r.note}</span>
      {rest}
    </span>
  );

  const line = (l: StepLine) => {
    return (
      <li key={l.row.id}>
        <button
          type="button"
          class="k-row-line steps-line"
          data-board-steps-row={l.row.id}
          data-step={l.col}
          data-lane={l.row.lane}
          data-steps-chain={l.chain ? "" : undefined}
          data-steps-near={near.has(l.row.id) ? "" : undefined}
          data-steps-done={l.done ? "" : undefined}
          title={l.waits.join(" · ") || undefined}
          aria-current={opened === l.row.id ? "true" : undefined}
          onPointerEnter={(e) => e.pointerType === "mouse" && setHover(l.row.id)}
          onPointerLeave={(e) => e.pointerType === "mouse" && setHover(null)}
          onFocus={() => setHover(l.row.id)}
          onBlur={() => setHover(null)}
          onClick={() => open(l.row.id)}
        >
          {lab(
            l.row,
            l.done,
            <>
              {" "}
              <span class="steps-sr" data-board-steps-waits>
                {l.waits.join(" · ")}
              </span>{" "}
              <span class="steps-sr">{[l.chain && "on the longest chain", l.done ? "done" : `step ${l.col}`].filter(Boolean).join(", ")}</span>
            </>,
          )}
          <span class="steps-trk" aria-hidden="true">
            <span class="steps-bar" data-steps-bar={l.row.id} data-bar={barOf(l)} style={{ "--c": String(l.col) }} />
          </span>
        </button>
      </li>
    );
  };

  return (
    <div class="steps-chart" ref={root} data-board-steps-chart data-narrow={narrow ? "" : undefined} data-steps-held={held ? "" : undefined} style={{ "--n": String(chart.cols) }}>
      <div class="steps-tools">
        {chart.chain.length > 1 && (
          <p class="m-meta" data-board-chain>
            Longest chain: {chart.chain.join(" → ")}
          </p>
        )}
        <span data-board-steps-done>
          <Toggle label="Done" on={showDone} onChange={(on) => setFold(STEPS_DONE, on)} />
        </span>
        <span data-board-steps-arrows>
          <Toggle label="All arrows" on={allLinks} onChange={(on) => setFold(STEPS_LINKS, on)} />
        </span>
      </div>
      {chart.links.length > 0 && (
        <div class="steps-head" aria-hidden="true">
          <span />
          <span class="steps-cols">
            {Array.from({ length: chart.cols }, (_, i) => (
              <span key={i}>{narrow ? i + 1 : `Step ${i + 1}${i === 0 && !showDone ? " · ready" : ""}`}</span>
            ))}
          </span>
        </div>
      )}
      {!chart.phases.length && <p class="m-meta">No open rows.</p>}
      {chart.phases.map((p) => (
        <section key={p.key} data-board-steps-phase={p.key} aria-label={p.group?.title ?? "No group"}>
          <SectionHead title={p.group?.title ?? "No group"} count={`${p.open} open${p.done ? ` · ${p.done} done` : ""}`} />
          {p.lines.length > 0 && <ul class="board-rows steps-lines">{p.lines.map(line)}</ul>}
          {p.loose.length > 0 && (
            <div data-board-steps-loose={p.key}>
              <p class="m-meta">Nothing links to these · {p.loose.length}</p>
              <ul class="board-rows steps-lines">
                {p.loose.map((r) => (
                  <li key={r.id}>
                    <button type="button" class="k-row-line steps-line" style={{ "--lw": "100%" }} data-board-steps-row={r.id} data-lane={r.lane} aria-current={opened === r.id ? "true" : undefined} onClick={() => open(r.id)}>
                      {lab(r, false)}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </section>
      ))}
      <svg width={size.w} height={size.h} aria-hidden="true" data-board-steps-links style={{ position: "absolute", inset: "0 auto auto 0", pointerEvents: "none", overflow: "visible" }}>
        <defs>
          {Object.entries(INK).map(([k, ink]) => (
            <marker key={k} id={`${uid}-${k}`} viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto">
              <path d="M0 0L8 4L0 8z" style={{ fill: ink }} />
            </marker>
          ))}
        </defs>
        {paths.map(({ link, d }) => {
          const k = inkOf(link);
          return (
            <path
              key={`${link.from}>${link.to}`}
              d={d}
              fill="none"
              stroke-width={link.chain ? 2.25 : 1.25}
              stroke-dasharray={link.kind === "after" && !link.chain ? "5 3" : undefined}
              style={{ stroke: INK[k] }}
              data-steps-link={link.kind}
              data-steps-from={link.from}
              data-steps-to={link.to}
              data-steps-link-chain={link.chain ? "" : undefined}
              data-steps-link-met={link.met ? "" : undefined}
              marker-end={`url(#${uid}-${k})`}
            />
          );
        })}
      </svg>
    </div>
  );
}
