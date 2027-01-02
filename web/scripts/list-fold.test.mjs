// The work sections' list (One layout, Arugula #2467): one fold for the
// window, folded for a zoom or the window's width, opened by the strip or
// Esc; and its rows, the ones that want you first. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { foldList, listFolded, onListFold, openList } from "../src/shared/kit/list-fold.ts";
import { needsFirst } from "../src/shared/kit/siblings.ts";

test("the list shows until something folds it, and the strip's open (or Esc's) opens it whatever folded it", () => {
  openList();
  assert.equal(listFolded(), null);
  foldList();
  assert.equal(listFolded(), "zoom");
  openList();
  assert.equal(listFolded(), null);
  foldList("width");
  assert.equal(listFolded(), "width");
  openList();
  assert.equal(listFolded(), null);
});

test("a zoom's fold outlasts the width's: widening the window leaves the list folded", () => {
  openList();
  foldList("width");
  foldList("zoom");
  openList("width");
  assert.equal(listFolded(), "zoom");
  foldList("width");
  assert.equal(listFolded(), "zoom", "a narrower window doesn't take over the zoom's fold");
  openList("zoom");
  assert.equal(listFolded(), null);
});

test("a reason opens only its own fold", () => {
  openList();
  foldList("zoom");
  openList("width");
  assert.equal(listFolded(), "zoom");
  openList();
});

test("whoever listens hears each change once, and not a fold that changes nothing", () => {
  openList();
  let n = 0;
  const off = onListFold(() => n++);
  foldList();
  foldList();
  openList();
  openList();
  off();
  foldList();
  assert.equal(n, 2);
  openList();
});

test("the rows that want you go first, each part in its own order", () => {
  const rows = [{ key: "a" }, { key: "b", need: true }, { key: "c" }, { key: "d", need: true }];
  assert.deepEqual(
    needsFirst(rows).map((r) => r.key),
    ["b", "d", "a", "c"],
  );
  assert.deepEqual(needsFirst([]), []);
});

test("grouped rows keep their groups in the order they came, each with its needs first", async () => {
  const { inGroups } = await import("../src/shared/kit/siblings.ts");
  const rows = [
    { key: "a", group: "Arugula" },
    { key: "b", group: "Site", need: true },
    { key: "c", group: "Arugula", need: true },
    { key: "d", group: "Site" },
  ];
  assert.deepEqual(
    inGroups(rows).map((g) => [g.group, g.rows.map((r) => r.key)]),
    [
      ["Arugula", ["c", "a"]],
      ["Site", ["b", "d"]],
    ],
  );
});
