// A place's split tree (Arugula #1589), as the platform keeps it
// (arugula_control_wire::layout::tree and the platform's rules): the same
// operations here, for a page whose platform keeps no layouts yet (404) and
// for the specs' fake platform. Leaves are pane ids (`pan_…`) or a default
// pane's name; weights are thousandths of their split.
import type { LayoutChild, LayoutDir, LayoutEdge, LayoutNode, PlaceLayout } from "./proto";

export const WHOLE = 1000;

export const leaf = (pane: string): LayoutNode => ({ type: "pane", pane });

/** Its panes, in reading order. */
export function leaves(n: LayoutNode): string[] {
  return n.type === "pane" ? [n.pane] : n.children.flatMap((c) => leaves(c.node));
}

export const contains = (n: LayoutNode, id: string) => leaves(n).includes(id);

/** Scales weights to sum to WHOLE, each at least 1; a 0 counts as an even share. */
export function rescale(children: LayoutChild[]): LayoutChild[] {
  if (!children.length) return children;
  const even = Math.floor(WHOLE / children.length);
  const ws = children.map((c) => c.weight || even);
  const sum = ws.reduce((a, b) => a + b, 0);
  let left = WHOLE;
  return children.map((c, i) => {
    const last = i === children.length - 1;
    const w = last ? left : Math.max(1, Math.floor((ws[i]! * WHOLE) / sum));
    const weight = Math.max(1, Math.min(w, left - (children.length - 1 - i)));
    left -= weight;
    return { weight, node: c.node };
  });
}

/** No same-direction child splits, no split of one, weights summing to WHOLE. */
export function normalise(n: LayoutNode): LayoutNode {
  if (n.type === "pane") return n;
  const flat: LayoutChild[] = [];
  for (const c of n.children) {
    const node = normalise(c.node);
    if (node.type === "split" && node.dir === n.dir) {
      const sum = node.children.reduce((a, i) => a + Math.max(1, i.weight), 0);
      for (const i of node.children) flat.push({ weight: Math.max(1, Math.floor((Math.max(1, c.weight) * Math.max(1, i.weight)) / sum)), node: i.node });
    } else flat.push({ weight: c.weight, node });
  }
  if (flat.length === 1) return flat[0]!.node;
  return { type: "split", dir: n.dir, children: rescale(flat) };
}

/** Only the panes `keep` keeps (the first of one there twice); null when nothing's left. */
export function retain(n: LayoutNode, keep: (id: string) => boolean): LayoutNode | null {
  const seen = new Set<string>();
  const walk = (n: LayoutNode): LayoutNode | null => {
    if (n.type === "pane") {
      if (!keep(n.pane) || seen.has(n.pane)) return null;
      seen.add(n.pane);
      return n;
    }
    const children = n.children.flatMap((c) => {
      const node = walk(c.node);
      return node ? [{ weight: c.weight, node }] : [];
    });
    return children.length === 0 ? null : children.length === 1 ? children[0]!.node : { type: "split", dir: n.dir, children };
  };
  const out = walk(n);
  return out && normalise(out);
}

export const remove = (n: LayoutNode, id: string) => retain(n, (p) => p !== id);

const dirOf = (e: LayoutEdge): LayoutDir | null => (e === "left" || e === "right" ? "row" : e === "top" || e === "bottom" ? "column" : null);

/** Swaps panes `a` and `b`; null if either isn't there. */
export function swap(n: LayoutNode, a: string, b: string): LayoutNode | null {
  if (a === b || !contains(n, a) || !contains(n, b)) return null;
  const walk = (n: LayoutNode): LayoutNode =>
    n.type === "pane" ? leaf(n.pane === a ? b : n.pane === b ? a : n.pane) : { ...n, children: n.children.map((c) => ({ weight: c.weight, node: walk(c.node) })) };
  return walk(n);
}

/** Pane `id` beside `target` at `edge` (center swaps); null if `target` isn't there. */
export function insert(n: LayoutNode, id: string, target: string, edge: LayoutEdge): LayoutNode | null {
  const dir = dirOf(edge);
  if (!dir) return swap(n, id, target);
  if (id === target || !contains(n, target)) return null;
  const after = edge === "right" || edge === "bottom";
  let done = false;
  const walk = (n: LayoutNode): LayoutNode => {
    if (done) return n;
    if (n.type === "pane") {
      if (n.pane !== target) return n;
      done = true;
      const half = WHOLE / 2;
      const pair = after ? [n, leaf(id)] : [leaf(id), n];
      return { type: "split", dir, children: [{ weight: half, node: pair[0]! }, { weight: WHOLE - half, node: pair[1]! }] };
    }
    const i = n.dir === dir ? n.children.findIndex((c) => c.node.type === "pane" && c.node.pane === target) : -1;
    if (i >= 0) {
      done = true;
      const children = n.children.slice();
      const half = Math.floor(children[i]!.weight / 2);
      children[i] = { ...children[i]!, weight: children[i]!.weight - half };
      children.splice(after ? i + 1 : i, 0, { weight: Math.max(1, half), node: leaf(id) });
      return { ...n, children };
    }
    return { ...n, children: n.children.map((c) => ({ weight: c.weight, node: walk(c.node) })) };
  };
  return normalise(walk(n));
}

/** Pane `id` on the right of the whole tree (`row`) or under it (`column`), taking 1/(n+1). */
export function push(n: LayoutNode, id: string, dir: LayoutDir = "row"): LayoutNode {
  const kids: LayoutChild[] = n.type === "split" && n.dir === dir ? n.children.slice() : [{ weight: 0, node: n }];
  const count = kids.length + 1;
  const share = Math.floor(WHOLE / count);
  const scaled = kids.map((c) => ({ weight: c.weight ? Math.floor((c.weight * (count - 1)) / count) : share, node: c.node }));
  return normalise({ type: "split", dir, children: [...scaled, { weight: share, node: leaf(id) }] });
}

/** Pane `id` on the left of the whole tree: where a default the tree lacks is drawn. */
export function unshift(n: LayoutNode, id: string): LayoutNode {
  const out = push(n, id, "row");
  if (out.type !== "split") return out;
  return { ...out, children: [out.children[out.children.length - 1]!, ...out.children.slice(0, -1)] };
}

/** The split whose children start with `firsts` (each child's first pane). */
export function splitOf(n: LayoutNode, firsts: string[]): LayoutChild[] | null {
  if (n.type === "pane") return null;
  if (n.children.length === firsts.length && n.children.every((c, i) => leaves(c.node)[0] === firsts[i])) return n.children;
  for (const c of n.children) {
    const got = splitOf(c.node, firsts);
    if (got) return got;
  }
  return null;
}

/** The tree with the split `firsts` names given `weights`; null if there's no such split. */
export function withWeights(n: LayoutNode, firsts: string[], weights: number[]): LayoutNode | null {
  let done = false;
  const walk = (n: LayoutNode): LayoutNode => {
    if (n.type === "pane" || done) return n;
    if (n.children.length === firsts.length && n.children.every((c, i) => leaves(c.node)[0] === firsts[i])) {
      done = true;
      return { ...n, children: rescale(n.children.map((c, i) => ({ weight: weights[i] ?? c.weight, node: c.node }))) };
    }
    return { ...n, children: n.children.map((c) => ({ weight: c.weight, node: walk(c.node) })) };
  };
  const out = walk(n);
  return done ? out : null;
}

/** A board's default is the board itself; an Overview's, Boards (Running is its footer, #1626). */
export function defaultsOf(place: string): string[] {
  return place.startsWith("board:") ? ["lanes"] : place.startsWith("overview:") ? ["boards"] : [];
}

/** `root` with each open default it lacks: under the one before it, over the one after, else on the left. */
export function withDefaults(root: LayoutNode | null, open: string[]): LayoutNode | null {
  for (const [i, d] of open.entries()) {
    if (!root) {
      root = leaf(d);
      continue;
    }
    if (contains(root, d)) continue;
    const r = root;
    const before = open.slice(0, i).reverse().find((b) => contains(r, b));
    const after = open.slice(i + 1).find((a) => contains(r, a));
    root = before ? insert(root, d, before, "bottom")! : after ? insert(root, d, after, "top")! : unshift(root, d);
  }
  return root;
}

/** Each tab's tree in step with its panes, the home tab's with the place's open defaults: as the platform settles it. */
export function settle(l: PlaceLayout): PlaceLayout {
  const defaults = defaultsOf(l.place).filter((d) => !l.closed_defaults.includes(d));
  return {
    ...l,
    tabs: l.tabs.map((t) => {
      const home = t.id === "home";
      const ids = t.panes.map((p) => p.id);
      const keep = (p: string) => ids.includes(p) || (home && defaults.includes(p));
      let root = t.root ? retain(t.root, keep) : null;
      if (home) root = withDefaults(root, defaults);
      for (const id of ids) root = !root ? leaf(id) : contains(root, id) ? root : push(root, id);
      return { ...t, root: root ?? undefined };
    }),
  };
}

/** The tree a tab is drawn from: its own, or (a record from before the tree) its defaults then panes in a row. */
export function treeOf(root: LayoutNode | undefined, defaults: string[], panes: string[]): LayoutNode | null {
  const keep = (p: string) => defaults.includes(p) || panes.includes(p);
  let r = root ? retain(root, keep) : null;
  r = withDefaults(r, defaults);
  for (const id of panes) r = !r ? leaf(id) : contains(r, id) ? r : push(r, id);
  return r;
}

/** New pane `id` in tab `tab`'s tree, as the platform puts it: beside `beside` at `edge` (right), else an agent's under its own newest untouched pane, else on the right. Mutates `l`; the pane is in the tab's panes already. */
export function arrangeNew(l: PlaceLayout, tab: string, id: string, o: { agent: boolean; beside?: string | null; edge?: LayoutEdge | null }) {
  const t = l.tabs.find((x) => x.id === tab);
  if (!t) return;
  const defaults = tab === "home" ? defaultsOf(l.place).filter((d) => !l.closed_defaults.includes(d)) : [];
  const others = t.panes.filter((p) => p.id !== id);
  let root = treeOf(t.root, defaults, others.map((p) => p.id));
  const own = o.agent ? others.filter((p) => p.opened_by.machine && !p.touched).sort((a, b) => b.opened_at - a.opened_at)[0]?.id : undefined;
  if (!root) root = leaf(id);
  else if (o.beside && contains(root, o.beside)) root = insert(root, id, o.beside, o.edge && o.edge !== "center" ? o.edge : "right")!;
  else if (own && contains(root, own)) root = insert(root, id, own, "bottom")!;
  else root = push(root, id);
  t.root = root;
}

/** The `place`s that put a tab's panes (its tree, `root`) at `edge` of
 * `target`, keeping how they sit, as Machines' docking a tab does: the
 * first pane goes there, then each split's other children after their
 * sibling, outermost first, so each `place` splits a lone pane. Its splits
 * come out even. */
export function dockPlaces(root: LayoutNode, target: string, edge: Exclude<LayoutEdge, "center">): { pane: string; target: string; edge: LayoutEdge }[] {
  const out = [{ pane: leaves(root)[0]!, target, edge }];
  const open = (n: LayoutNode) => {
    if (n.type === "pane") return;
    const after: LayoutEdge = n.dir === "row" ? "right" : "bottom";
    const firsts = n.children.map((c) => leaves(c.node)[0]!);
    for (let i = 1; i < firsts.length; i++) out.push({ pane: firsts[i]!, target: firsts[i - 1]!, edge: after });
    for (const c of n.children) open(c.node);
  };
  open(root);
  return out;
}

/** `pane` at `edge` of `target` (any tab; center swaps within one), as the platform's `place` does. Mutates `l`; false if either isn't there. */
export function placeIn(l: PlaceLayout, pane: string, target: string, edge: LayoutEdge): boolean {
  const s = settle(l);
  l.tabs = s.tabs;
  const at = (id: string) => l.tabs.find((t) => t.root && contains(t.root, id));
  const from = at(pane);
  const to = at(target);
  if (!from || !to || pane === target) return false;
  if (from === to) {
    const r = edge === "center" ? swap(to.root!, pane, target) : insert(remove(to.root!, pane)!, pane, target, edge);
    if (!r) return false;
    to.root = r;
  } else {
    const p = from.panes.find((x) => x.id === pane);
    if (!p) return false;
    from.panes = from.panes.filter((x) => x !== p);
    from.root = remove(from.root!, pane) ?? undefined;
    if (to.id !== "home") p.in_place_of = null;
    to.panes.push(p);
    to.root = insert(to.root!, pane, target, edge === "center" ? "right" : edge)!;
    l.tabs = l.tabs.filter((t) => t.id === "home" || t.panes.length > 0);
  }
  const p = l.tabs.flatMap((t) => t.panes).find((x) => x.id === pane);
  if (p) p.touched = true;
  return true;
}
