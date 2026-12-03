// The ways an end-to-end channel tries (shell/e2e/routes.ts): the desktop
// app's own machine through the app first (Arugula #1861), then direct
// URLs, then control's relay. Run with `node --experimental-strip-types`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { e2eRoutes, wentDirect } from "../src/shell/e2e/routes.ts";
import { APP_URL } from "../src/shell/e2e/app-socket.ts";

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
