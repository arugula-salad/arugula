// A place's client to a machine control says is away (Arugula #1874): the
// Overview's and a board's terminals hold a client of their own
// (app/machine-client.ts), apart from Machines'. It waited out its slow
// tries (5 s, 10 s... up to ten minutes) where Machines' was dialed at
// once, so a shell that went away in a daemon's update or a relay drop
// stayed dead there until a refresh. Now it comes back the way Machines'
// does (shell/reach-again.ts): dialed once control's presence says the
// machine is up, and when the page is shown again. On the fixture page
// (place-redial-page.tsx); this spec plays control's shared relay socket.
import { expect, test } from "@playwright/test";
import { fixturePage } from "./fixture-page";

const OPEN = 1;
const CLOSE = 3;
const OPEN_WAKE = 5;

test("a place's client to a machine that's away is dialed when control says it's up, and when the page is shown again", async ({ page }) => {
  const dials: number[] = [];
  await page.routeWebSocket(/\/api\/relay\/m$/, (ws) => {
    ws.onMessage((m) => {
      if (typeof m === "string") return;
      const f = new Uint8Array(m);
      if (f[0] !== OPEN && f[0] !== OPEN_WAKE) return;
      dials.push(f[0]);
      const why = new TextEncoder().encode("that daemon isn't connected to the relay");
      const close = new Uint8Array(5 + why.length);
      close[0] = CLOSE;
      close.set(f.subarray(1, 5), 1);
      close.set(why, 5);
      ws.send(Buffer.from(close));
    });
  });
  await page.addInitScript(() => {
    Math.random = () => 0.5;
  });
  await page.clock.install();
  const body = await fixturePage("./place-redial-page.tsx");
  await page.route(/\/place$/, (r) => r.fulfill({ contentType: "text/html", body }));
  await page.goto("/place");

  // Dialed once, and away; its first slow try 5 s on, the next 10 s after.
  await expect(page.locator("[data-place]")).toHaveText("away: off");
  expect(dials.length).toBe(1);
  await page.clock.runFor(5500);
  await expect.poll(() => dials.length).toBe(2);

  // Control's presence says it's up: dialed once, now, not 10 s on.
  await page.evaluate(() => window.__fx.up());
  await page.clock.runFor(500);
  await expect.poll(() => dials.length, { timeout: 2000 }).toBe(3);
  await page.waitForTimeout(300);
  expect(dials.length).toBe(3);

  // The page shown again: dialed now, waking it (as opening it in Machines does).
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
  await page.clock.runFor(500);
  await expect.poll(() => dials.length, { timeout: 2000 }).toBe(4);
  expect(dials[3]).toBe(OPEN_WAKE);
});
