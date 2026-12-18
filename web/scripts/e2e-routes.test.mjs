// The ways an end-to-end channel tries (shell/e2e/routes.ts): the desktop
// app's own machine through the app first (Arugula #1861), then direct
// URLs, then control's relay. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { e2eRoutes, wentDirect } from "../src/shell/e2e/routes.ts";
import { APP_URL, frameBytes } from "../src/shell/e2e/app-socket.ts";

const target = { direct: ["https://box.tail.ts.net/"], relay: "wss://control.example/api/relay/c/m1", mux: "wss://control.example/api/relay/m" };

test("the app's own machine goes through the app first", () => {
  const routes = e2eRoutes(target, true);
  assert.deepEqual(
    routes.map((r) => r.url),
    [APP_URL, "wss://box.tail.ts.net/e2e", target.relay, target.relay],
  );
  assert.equal(routes[0].app, true);
  // It names no address: the app dials only its own daemon.
  assert.ok(!routes[0].url.includes("127.0.0.1"));
  assert.ok(routes.slice(1).every((r) => !r.app));
});

test("any other machine, or outside the app, goes as before", () => {
  assert.deepEqual(
    e2eRoutes(target, false).map((r) => r.url),
    ["wss://box.tail.ts.net/e2e", target.relay, target.relay],
  );
  assert.deepEqual(e2eRoutes({ direct: [], relay: target.relay }, false).map((r) => r.url), [target.relay]);
});

test("the app's way and direct URLs count as direct, the relay doesn't", () => {
  assert.ok(wentDirect(APP_URL, target.direct));
  assert.ok(wentDirect("wss://box.tail.ts.net/e2e", target.direct));
  assert.ok(!wentDirect(target.relay, target.direct));
});

test("a frame from the app is bytes however Tauri carried it (#2400)", () => {
  const bytes = (b) => [...new Uint8Array(frameBytes(b))];
  // Its IPC protocol: an ArrayBuffer.
  assert.deepEqual(bytes(Uint8Array.of(1, 2, 255).buffer), [1, 2, 255]);
  // postMessage, where the page's CSP keeps the protocol out: a small one
  // as an ArrayBuffer, a larger one as numbers.
  assert.deepEqual(bytes([1, 2, 255]), [1, 2, 255]);
  // A view: only its own bytes.
  assert.deepEqual(bytes(new Uint8Array(Uint8Array.of(9, 1, 2, 9).buffer, 1, 2)), [1, 2]);
  assert.throws(() => frameBytes({ end: true }), /isn't bytes/);
  assert.throws(() => frameBytes("AQI="), /isn't bytes/);
});
