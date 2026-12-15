// A place's split tree on the page (Arugula #1589): the platform's
// operations (control-wire's layout::tree, its rules' settle), for a page
// whose platform keeps no layouts and the specs' fake. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { dockPlaces, insert, leaf, leaves, placeIn, push, remove, settle, splitOf, swap, treeOf, unshift, withWeights } from "../src/shared/place-tree.ts";

const row = (...ids) => ids.slice(1).reduce((n, id) => push(n, id), leaf(ids[0]));
const weights = (n) => (n.type === "split" ? n.children.map((c) => c.weight) : []);

test("pushed panes share the row evenly", () => {
  const n = row("lanes", "pan_1", "pan_2");
  assert.deepEqual(leaves(n), ["lanes", "pan_1", "pan_2"]);
  assert.deepEqual(weights(n), [333, 333, 334]);
});

test("insert splits a pane, a same-way sibling halves, and center swaps", () => {
  let n = insert(row("lanes", "pan_1"), "pan_2", "pan_1", "bottom");
  assert.equal(n.type, "split");
  assert.equal(n.children[1].node.dir, "column");
  n = insert(n, "pan_3", "lanes", "left");
  assert.deepEqual(leaves(n), ["pan_3", "lanes", "pan_1", "pan_2"]);
  assert.deepEqual(weights(n), [250, 250, 500]);
  assert.equal(insert(n, "x", "nope", "left"), null);
  assert.deepEqual(leaves(swap(row("a", "b", "c"), "a", "c")), ["c", "b", "a"]);
});

test("removing collapses a split of one and rescales", () => {
  const n = remove(insert(row("a", "b"), "c", "b", "bottom"), "b");
  assert.deepEqual(leaves(n), ["a", "c"]);
  assert.deepEqual(weights(n), [500, 500]);
  assert.equal(remove(leaf("a"), "a"), null);
});

test("a split is found by its children's first panes, and its weights set", () => {
  const n = insert(row("a", "b"), "c", "b", "bottom");
  assert.equal(splitOf(n, ["a", "b"]).length, 2);
  assert.equal(splitOf(n, ["b", "c"]).length, 2);
  assert.equal(splitOf(n, ["a", "c"]), null);
  assert.deepEqual(weights(withWeights(n, ["a", "b"], [300, 700])), [300, 700]);
  assert.equal(withWeights(n, ["x"], [1]), null);
  assert.deepEqual(leaves(unshift(n, "lanes")), ["lanes", "a", "b", "c"]);
});

test("settle: a record before the tree reads as its row, the Overview's defaults stack, closed ones go", () => {
  const tab = (panes, root) => ({ id: "home", title: "", opened_by: { account: "a", machine: null }, opened_at: 0, for_you: false, panes: panes.map((id) => ({ id })), root });
  const l = (place, panes, closed = []) => ({ place, rev: 1, tabs: [tab(panes)], closed_defaults: closed, default_sizes: {}, closed: [], changed: null });
  assert.deepEqual(leaves(settle(l("board:brd_1", ["pan_1", "pan_2"])).tabs[0].root), ["lanes", "pan_1", "pan_2"]);
  const o = settle(l("overview:prj_1", ["pan_1"])).tabs[0].root;
  assert.deepEqual(leaves(o), ["boards", "pan_1"]);
  assert.equal(settle(l("overview:prj_1", [], ["boards"])).tabs[0].root, undefined);
  // A record from when Running was a pane (before #1626): its leaf goes, Boards takes its room.
  const old = { type: "split", dir: "column", children: [{ weight: 600, node: { type: "pane", pane: "boards" } }, { weight: 400, node: { type: "pane", pane: "running" } }] };
  assert.deepEqual(leaves(settle({ ...l("overview:prj_1", []), tabs: [tab([], old)] }).tabs[0].root), ["boards"]);
  assert.deepEqual(leaves(treeOf(undefined, ["lanes"], ["pan_9"])), ["lanes", "pan_9"]);
});

test("a tab docked on a pane's edge keeps how its panes sit, and goes with its last pane (Arugula #1897)", () => {
  const you = { account: "", machine: null };
  const pane = (id) => ({ id, kind: "doc", ref: id, title: id, machine: null, state: null, opened_by: you, opened_at: 0, touched: false, in_place_of: null, size: null, offline: false });
  const tab = (id, root, ids) => ({ id, title: "", opened_by: you, opened_at: 0, for_you: false, panes: ids.map(pane), root });
  // The tab: a, then b over c, then d, side by side.
  const shape = { type: "split", dir: "row", children: [{ weight: 300, node: leaf("a") }, { weight: 400, node: insert(leaf("b"), "c", "b", "bottom") }, { weight: 300, node: leaf("d") }] };
  const l = { place: "board:brd_1", rev: 1, tabs: [tab("home", row("lanes", "t"), ["t"]), tab("tab_2", shape, ["a", "b", "c", "d"])], closed_defaults: [], default_sizes: {}, closed: [], changed: null };
  const places = dockPlaces(shape, "t", "bottom");
  assert.deepEqual(places[0], { pane: "a", target: "t", edge: "bottom" });
  for (const c of places) assert.ok(placeIn(l, c.pane, c.target, c.edge));
  assert.deepEqual(l.tabs.map((t) => t.id), ["home"]);
  const home = l.tabs[0].root;
  assert.deepEqual(leaves(home), ["lanes", "t", "a", "b", "c", "d"]);
  // Under t: the tab's row, its middle still b over c.
  const under = home.children[1].node.children[1].node;
  assert.equal(under.dir, "row");
  assert.deepEqual(under.children.map((c) => (c.node.type === "pane" ? c.node.pane : c.node.dir)), ["a", "column", "d"]);
  assert.ok(l.tabs[0].panes.filter((p) => p.id !== "t").every((p) => p.touched));
});
