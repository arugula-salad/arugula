// The default keys (Arugula #1534): the controls (src/shared/controls.ts)
// may not clash, so a PR that adds a clashing default fails here. One verb
// per letter: two controls on one plain key do the same thing. One key per
// verb: Answer is the same key wherever it applies. Two in one place never
// share a chord, and a `g` place never shadows a plain `g`. Run with
// `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";

globalThis.window = new EventTarget();
const { CONTROLS } = await import("../src/shared/controls.ts");

const all = Object.entries(CONTROLS);
/** `*+key:escape` is Escape with any modifiers: it takes plain Escape too. */
const norm = (chord) => chord.replace(/^\*\+/, "");
const plain = (chord) => !/\b(Ctrl|Meta|Alt)\+/.test(chord);

/** Every pair of controls that share a chord on an OS. */
function shared() {
  const out = [];
  for (const os of ["mac", "other"]) {
    const by = new Map();
    for (const [id, c] of all)
      for (const k of new Set(c.keys[os].map(norm))) {
        for (const other of by.get(k) ?? []) out.push({ os, key: k, a: other, b: id });
        by.set(k, [...(by.get(k) ?? []), id]);
      }
  }
  return out;
}

test("a plain key means one verb, wherever it's bound", () => {
  const bad = shared()
    .filter(({ key, a, b }) => plain(key) && (!CONTROLS[a].verb || CONTROLS[a].verb !== CONTROLS[b].verb))
    .map(({ os, key, a, b }) => `${os} ${key}: ${a} and ${b}`);
  assert.deepEqual(bad, []);
});

test("two controls in one place never share a chord", () => {
  const bad = shared()
    .filter(({ a, b }) => CONTROLS[a].where === CONTROLS[b].where)
    .map(({ os, key, a, b }) => `${os} ${key}: ${a} and ${b} (${CONTROLS[a].where})`);
  assert.deepEqual(bad, []);
});

test("one verb has one key: its first chord is the same everywhere", () => {
  const first = new Map();
  const bad = [];
  for (const [id, c] of all) {
    if (!c.verb || !c.keys.mac.length) continue;
    const k = norm(c.keys.mac[0]);
    const was = first.get(c.verb);
    if (was && was.k !== k) bad.push(`${c.verb}: ${was.id} is ${was.k}, ${id} is ${k}`);
    else first.set(c.verb, { id, k });
  }
  assert.deepEqual(bad, []);
});

test("a sequence's first key is never a key of its own", () => {
  for (const os of ["mac", "other"]) {
    const chords = all.flatMap(([id, c]) => c.keys[os].map((k) => ({ id, k: norm(k) })));
    const firsts = new Set(chords.filter((x) => x.k.includes(" ")).map((x) => x.k.split(" ")[0]));
    assert.deepEqual(chords.filter((x) => firsts.has(x.k)).map((x) => `${os} ${x.k}: ${x.id}`), []);
  }
});

test("the core is Aaron's: j k ↵ esc l a / s ?, ⌘K and the seven g places", () => {
  const core = all.filter(([, c]) => c.core).map(([id]) => id).sort();
  assert.deepEqual(core, ["back", "go.agents", "go.boards", "go.chat", "go.docs", "go.inbox", "go.machines", "go.overview", "goto", "keys", "panel-focus", "panel-staff"]);
  // The core's page keys: each page binds them to the same verbs.
  const verbOf = (k) => new Set(all.filter(([, c]) => c.keys.mac.map(norm).includes(k)).map(([, c]) => c.verb));
  assert.deepEqual([...verbOf("key:j")], ["next"]);
  assert.deepEqual([...verbOf("key:k")], ["prev"]);
  assert.deepEqual([...verbOf("Enter")], ["open"]);
  assert.deepEqual([...verbOf("key:a")], ["answer"]);
  assert.deepEqual([...verbOf("key:/")], ["find"]);
  assert.deepEqual([...verbOf("key:s")], ["staff"]);
});

test("Look, light/dark and depth have no key by default", () => {
  for (const id of ["look", "look.theme", "look.depth"]) assert.deepEqual(CONTROLS[id].keys, { mac: [], other: [] }, id);
});

test("`s` is the chief of staff's alone: no board, Doc or workspace key takes it (the agent column's strip, Arugula #2466)", () => {
  for (const os of ["mac", "other"]) {
    const on = all.filter(([, c]) => c.keys[os].map(norm).some((k) => k === "key:s" || k.startsWith("key:s ")));
    assert.deepEqual(on.map(([id]) => id).sort(), ["chat.staff", "panel-staff"], os);
    assert.ok(on.every(([, c]) => c.verb === "staff"), os);
  }
});

test("the zoom ladder's keys (One layout, P7, Arugula #2468): ↵ in, esc out, [ ] along, n the next need, f full screen", () => {
  const first = (id) => norm(CONTROLS[id].keys.mac[0]);
  assert.equal(first("list.open"), "Enter");
  assert.equal(first("work.agent"), "Enter");
  assert.equal(first("work.prev"), "key:[");
  assert.equal(first("work.next"), "key:]");
  assert.equal(first("work.need"), "key:n");
  assert.equal(first("work.out"), "key:escape");
  assert.equal(first("panel-floor"), "key:f");
  // `[` `]` no longer step the panel's width, and `n` is the next need's alone.
  for (const os of ["mac", "other"]) {
    const on = (k) => all.filter(([, c]) => c.keys[os].map(norm).includes(k)).map(([id]) => id).sort();
    assert.deepEqual(on("key:["), ["work.prev"], os);
    assert.deepEqual(on("key:]"), ["work.next"], os);
    assert.deepEqual(on("key:n"), ["work.need"], os);
  }
  // The list's j k are the same verbs as every other j k.
  assert.equal(CONTROLS["list.next"].verb, "next");
  assert.equal(CONTROLS["list.prev"].verb, "prev");
});
