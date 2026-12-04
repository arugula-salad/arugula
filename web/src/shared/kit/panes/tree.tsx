// A place's panes as a split tree (Arugula #1589), as Machines' panes sit:
// rows and columns, any depth, from the tab's `root` (the platform keeps
// it; ../../place-tree.ts). Every pane works the same way on a board, the
// Overview and Machines:
//
// - its title row drags it: to any edge of another pane (a split), onto
//   its middle (a swap), or onto the tab strip (a tab of its own), and a
//   tab dragged onto its edge joins it there (./place-drag.ts, as
//   Machines). A default pane (the board, Boards, Running) has no title
//   row, so it drags by its grip;
// - every divider drags, across or down, and the split is kept;
// - its controls (+ beside it, ⤢, ×, and the place's own) are always shown:
//   a pane is added by the layout, beside one, never by the place's header.
//
// A leaf with no item (a default standing behind a pane in its place) isn't
// drawn; dividers still name their split by the tree's own first panes.

import type { ComponentChildren } from "preact";
import type { State } from "../state-mark";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import type { LayoutChild, LayoutEdge, LayoutNode } from "../../proto";
import { leaves } from "../../place-tree";
import { usePhone, useSubscribe } from "../../ui/hooks";
import { CloseIcon, ExpandIcon, IconButton, PanesIcon, PlusIcon, TabsIcon } from "../../ui/icons";
import { dragLine } from "./drag-line";
import { len } from "./geometry";
import { PaneHead } from "./pane-head";
import { DragLabel } from "./ghost";
import { placeDrag, placeDropAllowed, startPlaceDrag, type PlaceDragged, type PlaceTarget } from "./place-drag";
import "../kit.css";

export interface PaneItem {
  id: string;
  title: string;
  icon?: ComponentChildren;
  /** After the title: who opened it, what it stands in place of. */
  meta?: ComponentChildren;
  /** Its state, with its word. */
  state?: { state: State; word?: string };
  /** A default pane of the place: no title row of its own. */
  default?: boolean;
  /** An agent opened it while you were busy: its dot, until you look. */
  dot?: boolean;
  /** It just arrived: it slides in (not when it has a dot). */
  arriving?: boolean;
  /** Its source is offline: its last state, dim. */
  dim?: boolean;
  /** Its share of the place's width, in thousandths. */
  size?: number;
  /** Its controls; each one missing isn't shown. */
  move?: () => void;
  max?: () => void;
  close?: () => void;
  /** More controls before those (↺, Open). */
  extra?: ComponentChildren;
  /** Over its body, under its title row: what it asks you (a prompt's question, a plain `claude`'s ask). */
  above?: ComponentChildren;
  body: ComponentChildren;
  data?: Record<string, string | undefined>;
}

export interface TreeProps {
  label: string;
  root: LayoutNode;
  /** What each leaf draws, by its id; a leaf without one isn't drawn. */
  items: Record<string, PaneItem>;
  focused: string | null;
  /** The pane filling the place, if one is maximised. */
  max: string | null;
  /** The fewest pixels a pane gets across or down. */
  min: number;
  onFocus: (id: string) => void;
  /** A divider let go: the split (each child's first pane) and its weights. */
  onWeights: (firsts: string[], weights: number[]) => void;
  /** Add a pane beside this one (its ⊞, as Machines' Split): the place's + Pane, there. */
  onSplit?: (id: string) => void;
  /** A pane dropped on another, or on the tab strip. */
  onDrop: (what: PlaceDragged, target: Exclude<PlaceTarget, null>) => void;
}

/** Whether any leaf under `n` has an item. */
const shows = (n: LayoutNode, items: Record<string, PaneItem>): boolean => leaves(n).some((id) => !!items[id]);

export function TreePanes(props: TreeProps) {
  const { label, root, items, max } = props;
  useSubscribe(placeDrag.subscribe);
  const maxed = max ? items[max] : undefined;
  const opened = leaves(root).some((id) => items[id] && !items[id]!.default);
  return (
    <div class={opened ? "k-tree is-beside" : "k-tree"} role="group" aria-label={label} data-kit="tree-panes" data-dragging={placeDrag.current ? "" : undefined}>
      {maxed ? <Frame p={maxed} {...props} compact={false} /> : <TreeNode n={root} {...props} compact={opened} />}
    </div>
  );
}

function TreeNode(props: TreeProps & { n: LayoutNode; compact: boolean }) {
  const { n, items } = props;
  if (n.type === "pane") {
    const p = items[n.pane];
    return p ? <Frame p={p} {...props} /> : null;
  }
  return <Split {...props} dir={n.dir} children_={n.children} />;
}

function Split(props: TreeProps & { dir: "row" | "column"; children_: LayoutChild[]; compact: boolean }) {
  const { dir, children_: children, items, min, onWeights } = props;
  const ref = useRef<HTMLDivElement>(null);
  /** Weights while a divider is held, before the platform has them. */
  const [held, setHeld] = useState<number[] | null>(null);
  const firsts = children.map((c) => leaves(c.node)[0]!);
  const kept = children.map((c) => c.weight);
  useLayoutEffect(() => setHeld(null), [kept.join()]);
  const weights = held ?? kept;
  const visible = children.map((c) => shows(c.node, items));
  const grab = (i: number, e: PointerEvent) => {
    const el = ref.current;
    if (!el) return;
    const sizes = [...el.children].filter((c) => (c as HTMLElement).dataset.treeChild !== undefined).map((c) => (dir === "row" ? c.getBoundingClientRect().width : c.getBoundingClientRect().height));
    const idx = visible.flatMap((v, j) => (v ? [j] : []));
    const a = idx.indexOf(i);
    const b = a + 1;
    if (a < 0 || b >= idx.length) return;
    const start = sizes.slice();
    const total = start.reduce((x, y) => x + y, 0) || 1;
    let now = weights.slice();
    dragLine(e, dir, {
      move: (d) => {
        const pair = start[a]! + start[b]!;
        const left = Math.max(min, Math.min(pair - min, start[a]! + d));
        const next = start.slice();
        next[a] = left;
        next[b] = pair - left;
        now = weights.slice();
        idx.forEach((j, k) => (now[j] = Math.max(1, Math.round((next[k]! / total) * 1000))));
        setHeld(now);
      },
      done: () => {
        if (now.some((w, j) => w !== weights[j])) onWeights(firsts, now);
      },
    });
  };
  const out: ComponentChildren[] = [];
  children.forEach((c, i) => {
    if (!visible[i]) return;
    if (out.length) {
      const before = visible.slice(0, i).lastIndexOf(true);
      out.push(
        <div
          key={`d${i}`}
          class="k-tree-divider"
          role="separator"
          aria-orientation={dir === "row" ? "vertical" : "horizontal"}
          data-tree-divider={firsts[before]}
          onPointerDown={(e) => grab(before, e)}
        />,
      );
    }
    out.push(
      <div key={firsts[i]} class="k-tree-child" style={{ flex: `${weights[i]} 1 0`, [dir === "row" ? "minWidth" : "minHeight"]: len(min) }} data-tree-child={firsts[i]}>
        <TreeNode {...props} n={c.node} />
      </div>,
    );
  });
  return (
    <div ref={ref} class={`k-tree-split is-${dir}`} data-tree-dir={dir}>
      {out}
    </div>
  );
}

const half: Record<LayoutEdge, string> = { left: "is-left", right: "is-right", top: "is-top", bottom: "is-bottom", center: "is-center" };

function Frame({ p, focused, compact, onFocus, onDrop, onSplit }: TreeProps & { p: PaneItem; compact: boolean }) {
  const d = placeDrag.current;
  const over = d?.target?.kind === "pane" && d.target.pane === p.id && placeDropAllowed(d.what, d.target) ? d.target.edge : null;
  const isFocused = focused === p.id;
  // No hover on a phone (Arugula #1550): a default pane keeps no grip row
  // (nothing drags under a finger; Reset puts it back), and an opened
  // pane's controls show once it's the focused one.
  const phone = usePhone();
  const small = !!p.default && compact;
  const cls = ["k-pane", "k-tree-pane", p.default && "is-default", isFocused && "is-focused", small && "is-compact", p.dim && "is-dim", d?.what.kind === "pane" && d.what.pane === p.id && "is-dragged"].filter(Boolean).join(" ");
  const drag = (e: PointerEvent) => startPlaceDrag(e, { kind: "pane", pane: p.id }, p.title, { drop: (t) => onDrop({ kind: "pane", pane: p.id }, t), click: () => onFocus(p.id) });
  const controls = (
    <span class="k-pane-controls">
      {p.extra}
      {onSplit && (
        <IconButton label={`Add a pane beside ${p.title}`} class="bar-btn sq" data-pane-split onClick={() => onSplit(p.id)}>
          <PlusIcon size="sm" />
        </IconButton>
      )}
      {p.move && (
        <IconButton label={`Move ${p.title} to its own tab`} class="bar-btn sq" data-pane-move onClick={p.move}>
          <TabsIcon size="sm" />
        </IconButton>
      )}
      {p.max && (
        <IconButton label={`Maximise ${p.title}`} class="bar-btn sq" data-pane-max onClick={p.max}>
          <ExpandIcon size="sm" />
        </IconButton>
      )}
      {p.close && (
        <IconButton label={`Close ${p.title}`} class="bar-btn sq" data-pane-close onClick={p.close}>
          <CloseIcon size="sm" />
        </IconButton>
      )}
    </span>
  );
  return (
    <section class={cls} aria-label={p.title} data-pane-id={p.id} data-place-pane={p.id} data-pane-focused={isFocused ? "" : undefined} data-pane-compact={small ? "" : undefined} data-arrive={p.arriving && !p.dot ? "" : undefined} onPointerDown={() => onFocus(p.id)} {...p.data}>
      {p.default && phone ? null : p.default ? (
        <div class="k-pane-head k-tree-grip-head">
          <span class="k-tree-grip" title={`Drag ${p.title} to move it`} data-pane-grip onPointerDown={drag}>
            <PanesIcon size="sm" />
          </span>
          {controls}
        </div>
      ) : (
        <PaneHead icon={p.icon} title={p.title} meta={p.meta} dot={p.dot} state={p.state} actions={phone && !isFocused ? p.extra && <span class="k-pane-controls">{p.extra}</span> : controls} tip={`${p.title}: drag to move`} onPointerDown={drag} data-pane-drag />
      )}
      {p.above && <div class="k-pane-above">{p.above}</div>}
      <div class="k-pane-body">{p.body}</div>
      {over && <div class={`k-drop k-tree-drop ${half[over]}`} data-drop-edge={over} />}
    </section>
  );
}

/** The label that follows the pointer while a pane or tab is dragged. */
export function PlaceDragGhost() {
  useSubscribe(placeDrag.subscribe);
  return <DragLabel at={placeDrag.current} />;
}
