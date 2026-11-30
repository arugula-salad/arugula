// A machine whose dial times out (Arugula #1657): control's relay takes the
// open and never answers. The page used to dial it again every 5 s or so
// after each timeout, forever, a token and a relay open each time, and a
// hidden tab's slowed timers started that over about every minute. Now the
// waits double from 250 ms up to about five minutes, so the first ten
// minutes see at most a dozen dials; going back online, the page being
// shown again or control's presence saying it's up dials it now and starts
// from 250 ms again, and a hidden tab's late timers don't. On the fixture
// page (redial-backoff-page.tsx); this spec plays control's shared relay
// socket. A link to the page's own daemon isn't through control: it's
// dialed at most 5 s apart, so a daemon back from a restart (an update)
// is reached at once.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const OPEN = 1;
const OPEN_WAKE = 5;

test("a machine whose dial times out is dialed less and less often, and at once when the page comes back", async ({ page }) => {
  let dials = 0;
  // Control's shared socket takes every open and never answers it.
  await page.routeWebSocket(/\/api\/relay\/m$/, (ws) => {
    ws.onMessage((m) => {
      if (typeof m === "string") return;
      const f = new Uint8Array(m);
      if (f[0] === OPEN || f[0] === OPEN_WAKE) dials++;
    });
  });
  // The machine's own relay socket (tried when the shared one times out)
  // opens and never answers either.
  await page.routeWebSocket(/\/api\/relay\/c\//, () => {});
  await page.addInitScript(() => {
    Math.random = () => 0.5;
    // The page's visibility, as the spec says it is.
    let shown: DocumentVisibilityState = "visible";
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => shown });
    Object.defineProperty(document, "hidden", { configurable: true, get: () => shown !== "visible" });
    (window as unknown as { __show(v: DocumentVisibilityState): void }).__show = (v) => {
      shown = v;
      document.dispatchEvent(new Event("visibilitychange"));
    };
  });
  await page.clock.install();
  const body = await fixturePage("./redial-backoff-page.tsx");
  await page.route(/\/slow$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/slow");
  await expect.poll(() => dials).toBe(1);

  // A second at a time, so each dial's sockets get to open between.
  const run = async (s: number) => {
    for (let i = 0; i < s; i++) await page.clock.runFor(1000);
  };
  const show = (v: DocumentVisibilityState) => page.evaluate((v) => (window as unknown as { __show(v: DocumentVisibilityState): void }).__show(v), v);
  // Dialed within a couple of seconds, and, once that dial times out, again
  // 250 ms later: the backoff started over.
  const dialedAfresh = async () => {
    const n = dials;
    await run(2);
    await expect.poll(() => dials).toBe(n + 1);
    await run(12);
    await expect.poll(() => dials).toBe(n + 2);
  };

  // Ten minutes: at most about a dozen dials (each times out in about
  // 11 s, then waits 250 ms, 500 ms ... 2 min, 4 min), and still trying.
  // Hidden for part of it, its timers late by a minute once: that isn't a
  // wake, so no dial before the next one due.
  await run(380);
  const before = dials;
  await show("hidden");
  await page.clock.fastForward(60_000);
  await run(5);
  await page.waitForTimeout(300);
  expect(dials).toBe(before);
  await run(155);
  const n = dials;
  expect(n).toBeLessThanOrEqual(12);
  expect(n).toBeGreaterThanOrEqual(8);

  // Back on a network: dialed now, from the shortest wait again.
  await page.evaluate(() => window.dispatchEvent(new Event("online")));
  await dialedAfresh();

  // Waits grown long again, then the page is shown: dialed now, afresh.
  await run(330);
  await show("visible");
  await dialedAfresh();

  // And control's presence saying it's up does the same.
  await run(330);
  await page.evaluate(() => (window as unknown as { __fx: { up(id: string): void } }).__fx.up("m_slow"));
  await dialedAfresh();
});

test("the page's own daemon, down for minutes, is dialed at most 5 s apart and reached as soon as it's back", async ({ page }) => {
  let dials = 0;
  let up = false;
  // The page's own daemon's socket: closed at once while it's down; open
  // once it's back.
  await page.routeWebSocket(/\/ws(\?|$)/, (ws) => {
    dials++;
    if (!up) ws.close();
  });
  await page.addInitScript(() => {
    Math.random = () => 0.5;
  });
  await page.clock.install();
  const body = await fixturePage("./redial-backoff-page.tsx");
  await page.route(/\/own-daemon(\?|$)/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/own-daemon?own");
  await expect.poll(() => dials).toBe(1);

  // Down for two minutes, as for an update: tried again and again, never
  // more than 5 s apart.
  for (let i = 0; i < 120; i++) await page.clock.runFor(1000);
  await page.waitForTimeout(300);
  expect(dials).toBeGreaterThanOrEqual(24);

  // Back: reached within about 5 s.
  up = true;
  const n = dials;
  for (let i = 0; i < 6; i++) await page.clock.runFor(1000);
  await expect.poll(() => dials).toBeGreaterThan(n);
});
