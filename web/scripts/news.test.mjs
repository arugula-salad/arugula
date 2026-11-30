// News (shared/kit/news.ts, Joy #1690): a count bumps only when it goes up,
// never on its first read; a play puts its attribute on for a moment, from
// the start again if it's playing; and nothing plays with Motion off. Run
// with `node --experimental-strip-types`.
import { mock, test } from "node:test";
import assert from "node:assert/strict";

class El {
  constructor() {
    this.attrs = new Map();
    this.offsetWidth = 1;
  }
  setAttribute(k, v) {
    this.attrs.set(k, v);
  }
  removeAttribute(k) {
    this.attrs.delete(k);
  }
  hasAttribute(k) {
    return this.attrs.has(k);
  }
}
globalThis.document = { documentElement: { dataset: { motion: "on" } } };
mock.timers.enable({ apis: ["setTimeout"] });
const { play, wentUp } = await import("../src/shared/kit/news.ts");

test("a count only bumps when it goes up, and never on its first read", () => {
  assert.equal(wentUp(undefined, 3), false);
  assert.equal(wentUp(3, 3), false);
  assert.equal(wentUp(3, 2), false);
  assert.equal(wentUp(0, 1), true);
  assert.equal(wentUp(2, 5), true);
});

test("a play puts its attribute on for a moment, and again from the start", () => {
  const el = new El();
  play(el, "bump");
  assert.ok(el.hasAttribute("data-bump"));
  mock.timers.tick(400);
  play(el, "bump");
  mock.timers.tick(400);
  assert.ok(el.hasAttribute("data-bump"), "the second play's moment, not the first's");
  mock.timers.tick(200);
  assert.ok(!el.hasAttribute("data-bump"));
});

test("with Motion off nothing plays", () => {
  document.documentElement.dataset.motion = "off";
  const el = new El();
  play(el, "nudge");
  assert.ok(!el.hasAttribute("data-nudge"));
  document.documentElement.dataset.motion = "on";
});
