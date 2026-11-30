// A win (shared/kit/win.ts, Joy #1679): it blooms and shimmers over what
// won and takes its marks off after 1.2s; it holds while you type and plays
// 2s after the last key; one of a kind every 10s; and nothing with Motion
// off or the system's reduced motion. Run with `node --experimental-strip-types`.
import { beforeEach, mock, test } from "node:test";
import assert from "node:assert/strict";

class Element {
  constructor(typing = false) {
    this.typing = typing;
    this.isConnected = true;
    this.animations = 0;
  }
  closest() {
    return this.typing ? this : null;
  }
  getBoundingClientRect() {
    return { left: 1, top: 2, width: 30, height: 10 };
  }
  animate() {
    this.animations++;
  }
}
class Mark {
  constructor() {
    this.style = {};
    this.className = "";
  }
  setAttribute() {}
  remove() {
    marks.splice(marks.indexOf(this), 1);
  }
}
const marks = [];
let keydown;
const reduce = { matches: false, change: null, addEventListener: (_, fn) => (reduce.change = fn) };
Object.assign(globalThis, {
  Element,
  HTMLTextAreaElement: class extends Element {},
  HTMLSelectElement: class extends Element {},
  HTMLInputElement: class extends Element {},
  window: { addEventListener: (type, fn) => type === "keydown" && (keydown = fn) },
  matchMedia: () => reduce,
  getComputedStyle: () => ({ borderRadius: "6px" }),
  document: { documentElement: { dataset: {} }, createElement: () => new Mark(), body: { append: (m) => marks.push(m) } },
});

mock.timers.enable({ apis: ["setTimeout", "Date"], now: 100_000 });
const { win, setMotion, resetWins } = await import("../src/shared/kit/win.ts");

const key = () => keydown({ target: new Element(true) });

beforeEach(() => {
  resetWins();
  reduce.matches = false;
  setMotion(true);
  mock.timers.tick(20_000);
});

test("a win blooms and shimmers over what won, settles it, and takes its marks off", () => {
  const el = new Element();
  win(el, "done");
  assert.deepEqual(
    marks.map((m) => m.className),
    ["k-bloom", "k-shimmer"],
  );
  assert.equal(marks[0].style.width, "30px");
  assert.equal(el.animations, 1);
  mock.timers.tick(1200);
  assert.equal(marks.length, 0);
});

test("one win of a kind every 10 seconds; another kind still plays", () => {
  const a = new Element();
  win(a, "done");
  win(a, "done");
  win(new Element(), "needs");
  assert.equal(marks.length, 4);
  mock.timers.tick(9_000);
  win(a, "done");
  assert.equal(a.animations, 1);
  mock.timers.tick(1_000);
  win(a, "done");
  assert.equal(a.animations, 2);
  mock.timers.tick(1200);
});

test("while you type it holds, and plays 2 seconds after the last key", () => {
  const el = new Element();
  key();
  win(el, "board");
  assert.equal(marks.length, 0);
  mock.timers.tick(1500);
  key();
  mock.timers.tick(1500);
  assert.equal(el.animations, 0, "a key resets the 2 seconds");
  mock.timers.tick(500);
  assert.equal(el.animations, 1);
  assert.equal(marks.length, 2);
  mock.timers.tick(1200);
  assert.equal(marks.length, 0);
});

test("a key outside a field holds nothing", () => {
  keydown({ target: new Element(false) });
  const el = new Element();
  win(el, "finished");
  assert.equal(el.animations, 1);
  mock.timers.tick(1200);
});

test("Motion off, or the system's reduced motion, does nothing", () => {
  const el = new Element();
  setMotion(false);
  assert.equal(document.documentElement.dataset.motion, "off");
  win(el, "done");
  setMotion(true);
  reduce.matches = true;
  reduce.change();
  assert.equal(document.documentElement.dataset.motion, "off");
  win(el, "needs");
  assert.equal(el.animations + marks.length, 0);
  reduce.matches = false;
  reduce.change();
  assert.equal(document.documentElement.dataset.motion, "on");
});

test("turned off while a win is held, it doesn't play", () => {
  const el = new Element();
  key();
  win(el, "done");
  setMotion(false);
  mock.timers.tick(2000);
  assert.equal(el.animations + marks.length, 0);
});
